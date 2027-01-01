//! Keeping an assignment as a folder, under `/courses/{id}/api`, and taking the
//! answer key of such a folder back. Only instructors: the folder holds the
//! answers. Rules live in `gradercraft_core::{assignment_folder, folder_intake}`.
//!
//! - `POST /api/assignments/{id}/folder`: ask the person at this computer where,
//!   then write the folder there.
//! - `GET /api/assignments/{id}/folder.zip`: the same files as one download,
//!   for a browser on another computer.
//! - `POST /api/assignments/{id}/answer-import/folder/preview`: what importing
//!   the answer key of a folder on this computer would change.

use crate::AppState;
use crate::course_routes::{CourseCaller, KEY_FORBIDDEN, OpenCourse};
use crate::folder_routes::{asked, text};
use crate::server_routes::detail;
use crate::session::Caller;
use crate::submission_routes::attachment;
use crate::template_routes::{template_failed, work};
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::assignment_folder::{self, AssignmentFiles};
use gradercraft_core::course_folder::home_relative;
use gradercraft_core::folder_intake::{review_folder_key, typed_folder};
use gradercraft_core::registry::user_home;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// What a grader is told.
const DOWNLOAD_FORBIDDEN: &str = "Only instructors can download an assignment.";
/// What the folder window says.
const WINDOW_PROMPT: &str = "Choose where to save the assignment folder";
/// The header of the zip download that says what was left out: a JSON list,
/// percent-encoded because a header holds only plain characters.
const PROBLEMS_HEADER: &str = "x-download-problems";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/assignments/{assignment_id}/folder", post(save))
        .route("/api/assignments/{assignment_id}/folder.zip", get(download))
        .route(
            "/api/assignments/{assignment_id}/answer-import/folder/preview",
            post(preview),
        )
}

/// The answer to a value of `include_pdf` that is neither true nor false.
fn not_a_boolean(place: &str) -> Response {
    validation(vec![json!({
        "type": "bool_type", "loc": [place, "include_pdf"],
        "msg": "Input should be true or false",
    })])
}

/// Read the assignment's files off the async threads.
async fn collect(
    opened: Arc<OpenCourse>,
    assignment_id: String,
    with_pdf: bool,
) -> Result<AssignmentFiles, Response> {
    work(move || assignment_folder::collect(&opened.course, &assignment_id, with_pdf))
        .await
        .map_err(template_failed)
}

/// `POST .../folder`: `{}` shows the folder window; `{"path": …}` saves into a
/// typed folder instead, for when no window can be shown. The answer's `path`
/// is `null` when the window was closed. `"include_pdf": false` leaves out the
/// blank assignment PDF.
async fn save(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(who): Extension<CourseCaller>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = who.require_instructor(DOWNLOAD_FORBIDDEN) {
        return refusal;
    }
    // Checks that the request is from the person at this computer.
    let body = match asked(&caller, &body) {
        Ok(body) => body,
        Err(refusal) => return refusal,
    };
    let typed: Option<PathBuf> = match body.get("path") {
        None => None,
        Some(_) => match text(&body, "path") {
            Ok(path) => match typed_folder(&path) {
                Ok(folder) => Some(folder),
                Err(e) => return detail(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string()),
            },
            Err(refusal) => return refusal,
        },
    };
    let with_pdf = match body.get("include_pdf").map(serde_json::Value::as_bool) {
        None => true,
        Some(Some(chosen)) => chosen,
        Some(None) => return not_a_boolean("body"),
    };
    // Gathered first, so no window opens for an assignment that cannot be saved.
    let files = match collect(opened, assignment_id, with_pdf).await {
        Ok(files) => files,
        Err(refusal) => return refusal,
    };
    let written = tokio::task::spawn_blocking(move || {
        let parent = match typed {
            Some(folder) => folder,
            None => {
                let start = user_home().join("Documents");
                match state.inner.folder_window.ask(Some(&start), WINDOW_PROMPT) {
                    Ok(Some(folder)) => folder,
                    // Closed without choosing: nothing to say.
                    Ok(None) => {
                        return Json(json!({ "path": null, "name": "", "problems": [] }))
                            .into_response();
                    }
                    Err(message) => return detail(StatusCode::CONFLICT, &message),
                }
            }
        };
        match assignment_folder::write_into(&parent, &files) {
            Ok(folder) => {
                // `~/Documents/Quiz` is shown as `Documents/Quiz`.
                let shown = home_relative(&folder, &user_home());
                Json(json!({
                    "path": folder.to_string_lossy(),
                    "name": shown.strip_prefix("~/").unwrap_or(&shown),
                    "problems": files.problems,
                }))
                .into_response()
            }
            Err(e) => detail(
                StatusCode::UNPROCESSABLE_ENTITY,
                &format!("Could not save the folder there ({e}). Choose another place."),
            ),
        }
    })
    .await;
    written.unwrap_or_else(|e| {
        detail(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("The server stopped this work: {e}"),
        )
    })
}

/// Every byte that is not a plain letter or digit as `%XX`, which the browser
/// decodes with `decodeURIComponent`.
fn percent_encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// `GET .../folder.zip?include_pdf=`: the folder's files packed, to save in a
/// browser.
async fn download(
    Extension(who): Extension<CourseCaller>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(refusal) = who.require_instructor(DOWNLOAD_FORBIDDEN) {
        return refusal;
    }
    let with_pdf = match query.get("include_pdf").map(String::as_str) {
        None | Some("true") => true,
        Some("false") => false,
        Some(_) => return not_a_boolean("query"),
    };
    let files = match collect(opened, assignment_id, with_pdf).await {
        Ok(files) => files,
        Err(refusal) => return refusal,
    };
    let name = format!("{}.zip", files.name);
    let problems = percent_encoded(&json!(files.problems).to_string());
    let packed = match work(move || assignment_folder::zip(&files)).await {
        Ok(packed) => packed,
        Err(e) => return template_failed(e),
    };
    let mut response = packed.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    // It holds the answers, so no copy is kept by the browser or a proxy.
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(value) = HeaderValue::from_str(&attachment(&name)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    if let Ok(value) = HeaderValue::from_str(&problems) {
        headers.insert(HeaderName::from_static(PROBLEMS_HEADER), value);
    }
    response
}

/// `POST .../answer-import/folder/preview`: the review Import answers shows for
/// the answer key in the folder `path`. The path is read on this computer, so
/// only the person at it may ask.
async fn preview(
    Extension(caller): Extension<Caller>,
    Extension(who): Extension<CourseCaller>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = who.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let path = match asked(&caller, &body).and_then(|body| text(&body, "path")) {
        Ok(path) => path,
        Err(refusal) => return refusal,
    };
    let review = work(move || {
        let folder = typed_folder(&path)
            .map_err(|e| gradercraft_core::assignment_pdf::TemplateError::Invalid(e.to_string()))?;
        review_folder_key(&opened.course, &assignment_id, &folder)
    })
    .await;
    match review {
        Ok(review) => Json(review).into_response(),
        Err(e) => template_failed(e),
    }
}
