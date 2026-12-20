//! `/api/server`: which server this is, and quitting it.

use crate::AppState;
use crate::session::Caller;
use axum::{
    Extension, Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::access::may_configure_computer;
use serde::Serialize;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/server", get(info))
        .route("/api/server/quit", post(quit))
}

/// The contract's `ServerInfo`.
#[derive(Serialize)]
pub struct ServerInfo {
    pub id: String,
    /// Whether this page may stop the server (Quit in the sidebar): only the
    /// person at this computer, never a signed-in or remote visitor.
    pub can_quit: bool,
    /// Create assignment → From a folder: the person at this computer only.
    pub can_open_folders: bool,
    /// The code this server started with, so a launcher can restart an
    /// outdated server, but only when `busy` is empty.
    pub code: String,
    /// What the server is still doing, in words (the person at this
    /// computer only). Always empty for now.
    pub busy: Vec<String>,
}

async fn info(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Json<ServerInfo> {
    let local = may_configure_computer(&caller.facts);
    Json(ServerInfo {
        id: state.inner.server_id.clone(),
        can_quit: local,
        can_open_folders: local,
        code: state.inner.code.clone(),
        busy: Vec::new(),
    })
}

async fn quit(State(state): State<AppState>, Extension(caller): Extension<Caller>) -> Response {
    if !may_configure_computer(&caller.facts) {
        return detail(
            StatusCode::FORBIDDEN,
            "Only the person at this computer can quit GraderCraft.",
        );
    }
    match &state.inner.shutdown {
        None => detail(
            StatusCode::CONFLICT,
            "This server cannot be stopped from the browser.",
        ),
        Some(shutdown) => {
            shutdown.notify_one();
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

/// An error in the shape the web app reads: `{"detail": "..."}`.
pub fn detail(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "detail": message }))).into_response()
}
