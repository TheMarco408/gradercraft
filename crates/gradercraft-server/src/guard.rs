//! The guard in front of every route.
//!
//! - A request started by another website is refused, so a page elsewhere
//!   cannot use the person's local server, nor sign them in or out (CSRF).
//! - The person at this computer whose browser holds the owner cookie is the
//!   owner and may use everything (see `gradercraft_core::owner`).
//! - Someone at this computer without it is nobody: they may reach the
//!   sign-in pages under `/auth/` (among them the one-time link that gives
//!   the cookie), the web app's own files, `GET /api/server`, which the
//!   desktop app uses to find a running server, and `GET /api/server/proof`,
//!   with which that server proves it holds the key before the app sends it a
//!   code. Any other page sends them to
//!   the sign-in page, which tells them how to get in; the API answers 401.
//! - With sign-in off, nobody from elsewhere gets in: "Remote access is
//!   disabled".
//! - With sign-in on, someone with a valid session gets in (each route and
//!   each course then decides what they may see); anyone else may reach the
//!   sign-in pages under `/auth/` and the web app's own files, gets 401 from
//!   the API and is sent to the sign-in page for any other page.

use crate::server_routes::detail;
use crate::session::{self, Who};
use crate::{AppState, request_facts, web};
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use gradercraft_core::access::{is_local, is_untrusted_browser_request};
use std::net::SocketAddr;

/// What the API says to someone who is not signed in.
pub const SIGN_IN_FIRST: &str = "Sign in to use this server.";

/// What the API says to someone at this computer without the owner cookie.
/// The sign-in page says the same.
pub const OPEN_FROM_THE_APP: &str =
    "Open GraderCraft from its app, or use the link shown where you started it.";

pub async fn guard(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut request: Request,
    next: Next,
) -> Response {
    let facts = request_facts(Some(peer), request.method(), request.headers());
    if is_untrusted_browser_request(&facts) {
        let origin = facts.own_origin().unwrap_or_default();
        return detail(
            StatusCode::FORBIDDEN,
            &format!("Open {origin}/ in a new browser tab, then try again."),
        );
    }
    let caller = session::identify(&state, facts, request.headers()).await;
    let secure = state.inner.settings.secure_cookie;
    let path = request.uri().path().to_string();
    let local = is_local(&caller.facts);
    let get = request.method() == Method::GET;
    let admitted = caller.who != Who::Nobody
        || path.starts_with("/auth/")
        || (local && get && matches!(path.as_str(), "/api/server" | "/api/server/proof"))
        // The sign-in page needs the app's scripts and styles.
        || ((state.inner.settings.auth_enabled || local) && get && web::is_public_file(&path));
    if admitted {
        request.extensions_mut().insert(caller.clone());
        let response = next.run(request).await;
        return session::clear_stale(response, &caller, secure);
    }
    let response = if local && is_api(&path) {
        detail(StatusCode::UNAUTHORIZED, OPEN_FROM_THE_APP)
    } else if local {
        let wanted = request
            .uri()
            .path_and_query()
            .map_or("/", |p| p.as_str())
            .to_string();
        sign_in_redirect(&wanted)
    } else if !state.inner.settings.auth_enabled {
        detail(
            StatusCode::FORBIDDEN,
            "Remote access is disabled for this workspace.",
        )
    } else if is_api(&path) {
        detail(StatusCode::UNAUTHORIZED, SIGN_IN_FIRST)
    } else {
        let wanted = request
            .uri()
            .path_and_query()
            .map_or("/", |p| p.as_str())
            .to_string();
        sign_in_redirect(&wanted)
    };
    session::clear_stale(response, &caller, secure)
}

/// The API (the server's and a course's), as opposed to pages.
fn is_api(path: &str) -> bool {
    if path == "/api" || path.starts_with("/api/") {
        return true;
    }
    let Some(rest) = path.strip_prefix("/courses/") else {
        return false;
    };
    let inner = rest.split_once('/').map_or("", |(_, inner)| inner);
    let first = inner.split('/').next().unwrap_or("");
    first == "api" || first == "auth"
}

/// `303` to the sign-in page, which comes back to `wanted` afterwards.
fn sign_in_redirect(wanted: &str) -> Response {
    let location = format!("/auth/login?next={}", percent_encode(wanted));
    (StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response()
}

/// Percent-encode everything but unreserved characters and `/`.
fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_paths_are_told_apart_from_pages() {
        for api in [
            "/api",
            "/api/workspaces",
            "/courses/c1/api/me",
            "/courses/c1/auth/me",
        ] {
            assert!(is_api(api), "{api}");
        }
        for page in [
            "/",
            "/courses",
            "/courses/c1",
            "/courses/c1/",
            "/courses/c1/assignments",
        ] {
            assert!(!is_api(page), "{page}");
        }
    }

    #[test]
    fn the_wanted_page_is_encoded_into_the_redirect() {
        assert_eq!(
            percent_encode("/courses/c1/grade?a=1&b=é"),
            "/courses/c1/grade%3Fa%3D1%26b%3D%C3%A9"
        );
    }
}
