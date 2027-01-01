//! Create assignment → From a folder, and every Browse… button.
//! For the person at the server's computer only, as Quit is: a folder path
//! reads this computer's disk, so nobody else may send one. Rules live in
//! `gradercraft_core::{folder_intake, folder_window}`.
//!
//! - `POST /api/folder-intake/browse`: the system's folder window.
//! - `POST /api/folder-intake/scan`: what the folder holds.
//! - `POST /api/folder-intake/file`: one file's bytes, so the page can hand
//!   it to the routes the upload forms use.

use crate::AppState;
use crate::server_routes::detail;
use crate::session::Caller;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use gradercraft_core::access::may_configure_computer;
use gradercraft_core::folder_intake::{resolve_inside, scan_folder, typed_folder};
use gradercraft_core::folder_window::choose_folder;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

type Ask = dyn Fn(Option<&Path>, &str) -> Result<Option<PathBuf>, String> + Send + Sync;

/// How this server shows a folder window: the desktop app sets its own native
/// one; otherwise the system's, from a child process.
#[derive(Default)]
pub struct FolderWindow {
    own: OnceLock<Box<Ask>>,
    open: Mutex<()>,
}

impl FolderWindow {
    /// Show windows with `ask`: the folder to start in and what the window
    /// says, giving the chosen folder or `None` when it was closed. It is
    /// called off the main thread and may wait. Only the first call counts.
    pub fn set(
        &self,
        ask: impl Fn(Option<&Path>, &str) -> Result<Option<PathBuf>, String> + Send + Sync + 'static,
    ) {
        let _ = self.own.set(Box::new(ask));
    }

    pub(crate) fn ask(
        &self,
        start: Option<&Path>,
        prompt: &str,
    ) -> Result<Option<PathBuf>, String> {
        // One window at a time: a second would hide behind the first.
        let _open = match self.open.try_lock() {
            Ok(open) => open,
            Err(std::sync::TryLockError::Poisoned(open)) => open.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err("A folder window is already open on this computer.".into());
            }
        };
        match self.own.get() {
            Some(ask) => ask(start, prompt),
            None => choose_folder(start, prompt),
        }
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/folder-intake/browse", post(browse))
        .route("/api/folder-intake/scan", post(scan))
        .route("/api/folder-intake/file", post(file))
}

/// The request's JSON, from the person at this computer.
pub(crate) fn asked(caller: &Caller, body: &[u8]) -> Result<Value, Response> {
    if !may_configure_computer(&caller.facts) {
        return Err(detail(
            StatusCode::FORBIDDEN,
            "Only the person at the computer running GraderCraft can open folders on it.",
        ));
    }
    if body.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(body).map_err(|_| {
        validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })
}

pub(crate) fn text(body: &Value, field: &str) -> Result<String, Response> {
    body.get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            validation(vec![json!({
                "type": "missing", "loc": ["body", field], "msg": "Field required",
            })])
        })
}

/// The folder and file name of a request for one file (the contract's
/// `FolderFileRequest`), from the person at this computer.
#[allow(clippy::result_large_err)]
pub(crate) fn folder_file_request(
    caller: &Caller,
    body: &[u8],
) -> Result<(String, String), Response> {
    let body = asked(caller, body)?;
    Ok((text(&body, "path")?, text(&body, "name")?))
}

/// Disk work, and waiting for a person, off the async threads.
async fn work(job: impl FnOnce() -> Response + Send + 'static) -> Response {
    tokio::task::spawn_blocking(job).await.unwrap_or_else(|e| {
        detail(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("The server stopped this work: {e}"),
        )
    })
}

async fn browse(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    body: Bytes,
) -> Response {
    let (start, prompt) = match browse_request(&caller, &body) {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    work(
        move || match state.inner.folder_window.ask(start.as_deref(), prompt) {
            Ok(chosen) => Json(json!({ "path": chosen.map(|p| p.to_string_lossy().into_owned()) }))
                .into_response(),
            Err(message) => detail(StatusCode::CONFLICT, &message),
        },
    )
    .await
}

/// Where the window starts, and what it says: only these fixed choices.
#[allow(clippy::result_large_err)]
fn browse_request(
    caller: &Caller,
    body: &[u8],
) -> Result<(Option<PathBuf>, &'static str), Response> {
    let body = asked(caller, body)?;
    let start = if body.is_null() {
        None
    } else {
        typed_folder(&text(&body, "path")?).ok()
    };
    let prompt = match body.get("purpose").map(Value::as_str) {
        None | Some(Some("assignment")) => "Choose the folder with the assignment's files",
        Some(Some("course")) => "Choose the folder for this course",
        Some(Some("courses")) => "Choose the folder to keep new courses in",
        Some(_) => {
            return Err(validation(vec![json!({
                "type": "literal_error", "loc": ["body", "purpose"],
                "msg": "Input should be 'assignment', 'course' or 'courses'",
            })]));
        }
    };
    Ok((start, prompt))
}

async fn scan(Extension(caller): Extension<Caller>, body: Bytes) -> Response {
    let path = match asked(&caller, &body).and_then(|body| text(&body, "path")) {
        Ok(path) => path,
        Err(refusal) => return refusal,
    };
    work(
        move || match typed_folder(&path).and_then(|folder| scan_folder(&folder)) {
            Ok(contents) => Json(contents).into_response(),
            Err(e) => detail(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string()),
        },
    )
    .await
}

async fn file(Extension(caller): Extension<Caller>, body: Bytes) -> Response {
    let (path, name) = match folder_file_request(&caller, &body) {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    work(move || {
        let folder = match typed_folder(&path) {
            Ok(folder) => folder,
            Err(e) => return detail(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string()),
        };
        let found = resolve_inside(&folder, &name)
            .map_err(|e| e.to_string())
            .and_then(|p| {
                std::fs::read(p).map_err(|e| format!("That file could not be read ({e})."))
            });
        match found {
            Ok(bytes) => {
                ([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response()
            }
            Err(message) => detail(StatusCode::NOT_FOUND, &message),
        }
    })
    .await
}
