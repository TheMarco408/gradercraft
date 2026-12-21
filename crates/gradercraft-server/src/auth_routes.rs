//! Signing in with a local account.
//!
//! - `GET /auth/me`: who this is (the contract's `AuthStatus`).
//! - `POST /auth/login {email, password, next?}`: password sign-in.
//! - `POST /auth/invite {token, password}`: set a password with an invite
//!   link, and sign in.
//! - `POST /auth/logout`: sign out (ends every session of the account; for
//!   the owner, every owner cookie of this run).
//! - `POST /api/invites {email}`: an admin makes an invite link.
//! - `GET /auth/login` and `GET /auth/invite`: the web app's pages for them.
//! - `GET /auth/owner?code=...`: the one-time link that gives the owner's
//!   browser the owner cookie (see `gradercraft_core::owner`).
//!
//! The rules are `gradercraft_core::accounts`; this module only speaks HTTP.
//! Every POST here passes the guard's check against requests started by
//! other sites. Nothing secret (a password, token or cookie) is logged or put
//! in a message.

use crate::course_routes::CourseCaller;
use crate::server_routes::detail;
use crate::session::{Caller, Who, client_address, not_admin};
use crate::workspace_routes::validation;
use crate::{AppState, web};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{RawQuery, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::access::is_local;
use gradercraft_core::accounts::{
    Account, AccountError, cleared_session_cookie, safe_next, seal_session, session_cookie,
    unix_now,
};
use gradercraft_core::owner::{cleared_owner_cookie, owner_cookie, owner_cookie_name};
use gradercraft_core::settings::AuthUser;
use serde::{Deserialize, Serialize};

/// The server's sign-in routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/me", get(me))
        .route("/auth/logout", post(logout))
        .route("/auth/login", get(web::index).post(login))
        .route("/auth/invite", get(web::index).post(accept_invite))
        .route("/api/invites", post(create_invite))
        .route("/auth/owner", get(owner_link))
}

/// The routes a course serves too, under `/courses/{id}/`.
pub fn course_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/me", get(me))
        .route("/auth/logout", post(logout))
}

const SIGN_IN_OFF: &str = "Sign-in is off on this server.";
const WRONG_PASSWORD: &str = "That email and password don't match an account on this server.";
const NOT_SAVED: &str = "Sign-in could not be saved. Try again.";

/// The contract's `AuthStatus`.
#[derive(Serialize)]
pub struct AuthStatus {
    pub enabled: bool,
    pub user: Option<AuthUser>,
    pub admin: bool,
    pub role: Option<String>,
}

/// A local account as the contract's `AuthUser`: the email is its id and,
/// until people can give a name, its name too.
fn auth_user(email: &str) -> AuthUser {
    AuthUser {
        id: email.to_string(),
        email: email.to_string(),
        name: email.to_string(),
    }
}

/// Who this is: on the server, an admin is an instructor; in a course, the
/// course's role decides.
async fn me(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    course: Option<Extension<CourseCaller>>,
) -> Json<AuthStatus> {
    if !state.inner.settings.auth_enabled {
        return Json(AuthStatus {
            enabled: false,
            user: None,
            admin: false,
            role: None,
        });
    }
    let course_role = course.map(|Extension(c)| c.viewer.role);
    Json(match caller.who {
        Who::Owner => AuthStatus {
            enabled: true,
            user: None,
            admin: true,
            role: Some("instructor".into()),
        },
        Who::User(user) => AuthStatus {
            enabled: true,
            user: Some(auth_user(&user.email)),
            admin: user.admin,
            role: course_role.or_else(|| user.admin.then(|| "instructor".into())),
        },
        Who::Nobody => AuthStatus {
            enabled: true,
            user: None,
            admin: false,
            role: None,
        },
    })
}

/// `GET /auth/owner?code=...`: the one-time link. A good code, from this
/// computer, sets the owner cookie; a used, expired or wrong one sets
/// nothing. Either way the browser goes on to `/`, so the code leaves the
/// address bar and is not kept in the history as the page's address, and the
/// page there says how to get in when the cookie is missing. The code is
/// never logged nor put in the answer.
async fn owner_link(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    RawQuery(query): RawQuery,
) -> Response {
    let code = query
        .as_deref()
        .and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("code=")));
    let key = &state.inner.settings.session_key;
    // The code is checked last, so a request from elsewhere never uses it up.
    let cookie = code
        .filter(|_| is_local(&caller.facts))
        .filter(|code| state.inner.owner_links.redeem(key, code))
        .and_then(|_| state.owner_cookie_value());
    let name = owner_cookie_name(caller.facts.host.as_deref());
    let mut response = (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, "/".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            // The next page must not tell anyone where it was opened from.
            (header::REFERRER_POLICY, "no-referrer".to_string()),
        ],
    )
        .into_response();
    if let Some(value) = cookie
        && let Ok(value) = owner_cookie(&name, &value).parse()
    {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

/// Sign out: every session of the account ends, and the cookie goes. For
/// the owner, every owner cookie of this run ends (the run id is replaced),
/// in this browser and any other, and this browser's is removed; a new link
/// from the app or from where the server was started gets back in. A
/// restart ends them too, as it ends every owner cookie.
async fn logout(State(state): State<AppState>, Extension(caller): Extension<Caller>) -> Response {
    let secure = state.inner.settings.secure_cookie;
    let owner_name = owner_cookie_name(caller.facts.host.as_deref());
    match caller.who {
        Who::User(user) => {
            let ended =
                tokio::task::spawn_blocking(move || state.inner.registry.end_sessions(&user.email))
                    .await;
            if !matches!(ended, Ok(Ok(()))) {
                return detail(StatusCode::SERVICE_UNAVAILABLE, NOT_SAVED);
            }
        }
        Who::Owner => {
            if !state.inner.owner_run.revoke() {
                return detail(StatusCode::SERVICE_UNAVAILABLE, NOT_SAVED);
            }
        }
        Who::Nobody => {}
    }
    let mut response = (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, cleared_session_cookie(secure))],
    )
        .into_response();
    if let Ok(value) = cleared_owner_cookie(&owner_name).parse() {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

/// The contract's `SignedIn`: who signed in, and where to go now.
#[derive(Serialize)]
struct SignedIn {
    user: AuthUser,
    next: String,
}

/// `200 SignedIn` with the session cookie.
fn signed_in(state: &AppState, account: &Account, next: Option<&str>) -> Response {
    let settings = &state.inner.settings;
    let Some(value) = seal_session(&settings.session_key, account, unix_now()) else {
        return detail(StatusCode::SERVICE_UNAVAILABLE, NOT_SAVED);
    };
    (
        [
            (
                header::SET_COOKIE,
                session_cookie(&value, settings.secure_cookie),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Json(SignedIn {
            user: auth_user(&account.email),
            next: safe_next(next),
        }),
    )
        .into_response()
}

/// A JSON body of type `T`, or the 422 the web app reads. Serde's own
/// message is not echoed: it could quote a password.
fn parse<T: serde::de::DeserializeOwned>(body: &[u8], fields: &[&str]) -> Result<T, Response> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Err(validation(vec![serde_json::json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })]));
    };
    for field in fields {
        if !value.get(field).is_some_and(serde_json::Value::is_string) {
            return Err(validation(vec![serde_json::json!({
                "type": "string_type", "loc": ["body", field], "msg": "Input should be a valid string",
            })]));
        }
    }
    serde_json::from_value(value).map_err(|_| {
        validation(vec![serde_json::json!({
            "type": "value_error", "loc": ["body"], "msg": "Input is not valid",
        })])
    })
}

#[derive(Deserialize)]
struct PasswordSignIn {
    email: String,
    password: String,
    #[serde(default)]
    next: Option<String>,
}

/// `POST /auth/login`. An unknown address and a wrong password get the same
/// answer after the same work; repeated failures are slowed down
/// (`accounts::Throttle`).
async fn login(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !state.inner.settings.auth_enabled {
        return detail(StatusCode::NOT_FOUND, SIGN_IN_OFF);
    }
    let request: PasswordSignIn = match parse(&body, &["email", "password"]) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let client = client_address(&caller.facts, &headers);
    let now = unix_now();
    if let Some(wait) = state.inner.throttle.wait(&request.email, &client, now) {
        let minutes = wait.div_ceil(60);
        let unit = if minutes == 1 { "minute" } else { "minutes" };
        let mut response = detail(
            StatusCode::TOO_MANY_REQUESTS,
            &format!("Too many sign-in attempts. Try again in {minutes} {unit}."),
        );
        if let Ok(value) = wait.to_string().parse() {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        return response;
    }
    // Counted before the check (and given back when right), so tries sent
    // at once cannot all pass the wait above while the first is checked.
    state.inner.throttle.failed(&request.email, &client, now);
    let Ok(_permit) = state.inner.password_checks.acquire().await else {
        return detail(StatusCode::SERVICE_UNAVAILABLE, NOT_SAVED);
    };
    let checked = {
        let state = state.clone();
        let (email, password) = (request.email.clone(), request.password);
        tokio::task::spawn_blocking(move || {
            state
                .inner
                .registry
                .check_password(&state.inner.settings, &email, &password)
        })
        .await
    };
    match checked {
        Ok(Ok(Some(account))) => {
            state.inner.throttle.succeeded(&account.email, &client);
            signed_in(&state, &account, request.next.as_deref())
        }
        Ok(Ok(None)) => detail(StatusCode::UNAUTHORIZED, WRONG_PASSWORD),
        _ => detail(StatusCode::SERVICE_UNAVAILABLE, NOT_SAVED),
    }
}

#[derive(Deserialize)]
struct AcceptInvite {
    token: String,
    password: String,
}

/// `POST /auth/invite`: set a password with an invite, then signed in.
async fn accept_invite(State(state): State<AppState>, body: Bytes) -> Response {
    if !state.inner.settings.auth_enabled {
        return detail(StatusCode::NOT_FOUND, SIGN_IN_OFF);
    }
    let request: AcceptInvite = match parse(&body, &["token", "password"]) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let Ok(_permit) = state.inner.password_checks.acquire().await else {
        return detail(StatusCode::SERVICE_UNAVAILABLE, NOT_SAVED);
    };
    let accepted = {
        let state = state.clone();
        tokio::task::spawn_blocking(move || {
            state.inner.registry.accept_invite(
                &state.inner.settings,
                &request.token,
                &request.password,
                unix_now(),
            )
        })
        .await
    };
    match accepted {
        Ok(Ok(account)) => signed_in(&state, &account, None),
        Ok(Err(e @ AccountError::InviteInvalid)) => detail(StatusCode::GONE, &e.to_string()),
        Ok(Err(e @ AccountError::Refused(_))) => {
            detail(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string())
        }
        _ => detail(StatusCode::SERVICE_UNAVAILABLE, NOT_SAVED),
    }
}

#[derive(Deserialize)]
struct InviteRequest {
    email: String,
}

/// The contract's `Invite`. `path` holds the token after `#`, so the
/// browser never sends it to a server, nor in a `Referer`; the web app puts
/// `address` in front of it, or without one the address it is open at.
#[derive(Serialize)]
struct Invite {
    email: String,
    path: String,
    expires_at: String,
    address: Option<String>,
}

/// `POST /api/invites`: admins only.
async fn create_invite(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    body: Bytes,
) -> Response {
    if !caller.who.is_admin() {
        return not_admin("Only admins can invite people.");
    }
    if !state.inner.settings.auth_enabled {
        return detail(
            StatusCode::CONFLICT,
            "Turn sign-in on before inviting people.",
        );
    }
    let request: InviteRequest = match parse(&body, &["email"]) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let by = match &caller.who {
        Who::User(user) => user.email.clone(),
        _ => state.inner.owner.clone(),
    };
    let made = {
        let state = state.clone();
        tokio::task::spawn_blocking(move || {
            state.inner.registry.create_invite(
                &state.inner.settings,
                &request.email,
                &by,
                unix_now(),
            )
        })
        .await
    };
    match made {
        Ok(Ok(invite)) => (
            StatusCode::CREATED,
            [(header::CACHE_CONTROL, "no-store")],
            Json(Invite {
                path: format!("/auth/invite#{}", invite.token),
                expires_at: invite.expires_iso(),
                address: state.inner.settings.public_address.clone(),
                email: invite.email,
            }),
        )
            .into_response(),
        Ok(Err(e @ AccountError::Refused(_))) => {
            detail(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string())
        }
        _ => detail(
            StatusCode::SERVICE_UNAVAILABLE,
            "The invite could not be saved. Try again.",
        ),
    }
}
