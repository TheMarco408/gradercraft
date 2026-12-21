//! Who a request comes from: the owner (the person at this computer, with
//! the owner cookie), a signed-in account, or nobody yet. The guard works it
//! out once per request and hands it to the routes as a [`Caller`] extension.

use crate::AppState;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use gradercraft_core::access::{RequestFacts, is_owner};
use gradercraft_core::accounts::{
    self, cookie_value, open_session, session_cookie_value, unix_now,
};
use gradercraft_core::course_service;
use gradercraft_core::owner::owner_cookie_name;
use gradercraft_core::registry::RegisteredCourse;
use std::net::IpAddr;

/// Someone signed in with a valid session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    /// Lower case.
    pub email: String,
    /// A server admin: an instructor in every course, who may add courses
    /// and invite people.
    pub admin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// The person at the server's own computer, not signed in, whose
    /// browser holds the owner cookie: the owner.
    Owner,
    User(SignedIn),
    /// Nobody known: only sign-in pages and the web app's files.
    Nobody,
}

impl Who {
    /// May add, remove and delete courses and invite people.
    pub fn is_admin(&self) -> bool {
        match self {
            Who::Owner => true,
            Who::User(user) => user.admin,
            Who::Nobody => false,
        }
    }
}

/// What the guard found out about a request.
#[derive(Debug, Clone)]
pub struct Caller {
    /// With `signed_in` filled in from the session.
    pub facts: RequestFacts,
    pub who: Who,
    /// A session cookie was sent but is no longer valid: the response
    /// removes it.
    pub stale_cookie: bool,
}

/// Work out who sent a request.
pub async fn identify(state: &AppState, mut facts: RequestFacts, headers: &HeaderMap) -> Caller {
    let mut stale_cookie = false;
    let mut user = None;
    let settings = &state.inner.settings;
    let cookie = session_cookie_value(
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok()),
    );
    if settings.auth_enabled
        && let Some(value) = cookie
    {
        user = signed_in(state, value).await;
        stale_cookie = user.is_none();
    }
    facts.signed_in = user.is_some();
    facts.owner_cookie = has_owner_cookie(state, facts.host.as_deref(), headers);
    let who = match user {
        Some(user) => Who::User(user),
        None if is_owner(&facts) => Who::Owner,
        None => Who::Nobody,
    };
    Caller {
        facts,
        who,
        stale_cookie,
    }
}

/// Whether the request carries an owner cookie for this run, signed with
/// this server's key, that has not expired. The cookie's name holds the port
/// of `host`, the address the browser reached (see
/// `gradercraft_core::owner::owner_cookie_name`). Whether the request also
/// comes from this computer is checked apart (`access::is_owner`).
fn has_owner_cookie(state: &AppState, host: Option<&str>, headers: &HeaderMap) -> bool {
    let cookies = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok());
    cookie_value(&owner_cookie_name(host), cookies).is_some_and(|value| {
        state
            .inner
            .owner_run
            .is_valid(&state.inner.settings.session_key, value, unix_now())
    })
}

/// The account a session cookie stands for, if the cookie is genuine and
/// current: signed with this server's key, not expired, from the account's
/// current session generation, and for an address sign-in still allows.
async fn signed_in(state: &AppState, value: &str) -> Option<SignedIn> {
    let settings = &state.inner.settings;
    let session = open_session(&settings.session_key, value, unix_now())?;
    if !settings.allows(&session.email) {
        return None;
    }
    let lookup = {
        let state = state.clone();
        let email = session.email.clone();
        tokio::task::spawn_blocking(move || state.inner.registry.session_generation(&email)).await
    };
    match lookup {
        Ok(Ok(Some(generation))) if generation == session.generation => Some(SignedIn {
            admin: settings.admins.contains(&session.email),
            email: session.email,
        }),
        _ => None,
    }
}

/// The address failures are counted against: the connection's own, or,
/// when the connection comes from this computer (a proxy in front of
/// GraderCraft), the client that proxy reports (the last `X-Forwarded-For`
/// entry, which it added). From anywhere else the header is the caller's
/// own words, and trusting it would give each try a fresh count.
pub fn client_address(facts: &RequestFacts, headers: &HeaderMap) -> String {
    let from_this_computer = facts.peer.is_some_and(|ip| ip.is_loopback());
    if !from_this_computer {
        return facts
            .peer
            .map_or_else(|| "unknown".to_string(), |ip| ip.to_canonical().to_string());
    }
    let forwarded = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|v| v.trim().parse::<IpAddr>().ok())
        .next_back();
    forwarded
        .or(facts.peer)
        .map_or_else(|| "unknown".to_string(), |ip| ip.to_canonical().to_string())
}

/// The role a signed-in person has in a registered course, reading the
/// course without upgrading it; `None` when they have none or the course
/// cannot be read.
pub fn course_role(item: &RegisteredCourse, user: &SignedIn, owner: &str) -> Option<String> {
    let course = gradercraft_core::course::Course::open_with(&item.path, false).ok()?;
    if course.info().ok()?.id != item.id {
        return None;
    }
    course_service::signed_in_viewer(&course, &user.email, owner, user.admin)
        .ok()
        .flatten()
        .map(|viewer| viewer.role)
}

/// Add the header that removes a stale session cookie.
pub fn clear_stale(mut response: Response, caller: &Caller, secure: bool) -> Response {
    if caller.stale_cookie
        && let Ok(value) = accounts::cleared_session_cookie(secure).parse()
    {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

/// A refusal for someone who is not admin.
pub fn not_admin(message: &str) -> Response {
    crate::server_routes::detail(StatusCode::FORBIDDEN, message)
}
