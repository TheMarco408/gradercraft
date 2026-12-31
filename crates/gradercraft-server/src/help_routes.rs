//! The Help and This computer pages: this computer, whether it is ready, and
//! what a course takes on it. Computer details, its checks and showing a folder are for the person at this computer only; a
//! course's storage is for its instructors.

use crate::AppState;
use crate::server_routes::detail;
use crate::session::Caller;
use crate::setup_routes::health_report;
use crate::workspace_routes::{blocking, course_instructor, unavailable};
use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::access::may_configure_computer;
use gradercraft_core::computer::{self, CourseFiles};
use gradercraft_core::course_folder::home_relative;
use gradercraft_core::courses_folder;
use gradercraft_core::registry::{RegistryError, user_home};
use serde::Serialize;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/help/computer", get(this_computer))
        .route("/api/help/health", get(health))
        .route("/api/help/courses-folder", get(courses_folder))
        .route("/api/help/courses-folder/show", post(show_courses_folder))
        .route(
            "/api/help/update",
            get(last_update_check).post(check_for_update),
        )
        .route(
            "/api/help/update/install",
            get(update_install_state).post(install_update),
        )
        .route("/api/help/courses/{workspace_id}/storage", get(storage))
        .route(
            "/api/help/courses/{workspace_id}/show-folder",
            post(show_folder),
        )
}

fn at_computer(caller: &Caller) -> Result<(), Response> {
    if may_configure_computer(&caller.facts) {
        Ok(())
    } else {
        Err(detail(
            StatusCode::FORBIDDEN,
            "Only the person at this computer can see its details.",
        ))
    }
}

async fn this_computer(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    match blocking(state, |s| {
        Ok(computer::details(&s.registry.default_parent()))
    })
    .await
    {
        Ok(found) => Json(found).into_response(),
        Err(e) => unavailable(e),
    }
}

/// Whether this computer is ready to grade. It needs no course, so a new
/// teacher can look before creating one.
async fn health(State(state): State<AppState>, Extension(caller): Extension<Caller>) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    health_report(state).await
}

/// What is in the folder new courses go in. It names folders of any course on
/// this computer, so it is not part of the health report, which a course's
/// instructors can read too.
async fn courses_folder(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    match blocking(state, |s| courses_folder::look(&s.registry)).await {
        Ok(found) => Json(found).into_response(),
        Err(e) => unavailable(e),
    }
}

/// Open the folder new courses go in, in Finder, Explorer or the file
/// manager. The page never sends a path, so nothing else can be opened.
async fn show_courses_folder(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    let shown = blocking(state, |s| {
        Ok(computer::show_folder(&s.registry.default_parent()))
    })
    .await;
    match shown {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(why)) => detail(
            StatusCode::CONFLICT,
            &format!("Could not show the folder: {why}"),
        ),
        Err(e) => unavailable(e),
    }
}

/// What the last check for updates found, or null. It asks the internet
/// nothing, so a page may read it at any time.
async fn last_update_check(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    Json(state.inner.updates.remembered()).into_response()
}

/// Ask GitHub now whether a newer GraderCraft is published.
async fn check_for_update(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    match blocking(state, |s| Ok(s.updates.check())).await {
        Ok(Ok(found)) => Json(found).into_response(),
        Ok(Err(why)) => detail(StatusCode::SERVICE_UNAVAILABLE, &why.to_string()),
        Err(e) => unavailable(e),
    }
}

/// Whether this GraderCraft can update itself, what would be interrupted,
/// and how far an update is. It asks the internet nothing.
async fn update_install_state(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    let busy = state.busy().await;
    Json(state.inner.installer.state(busy)).into_response()
}

/// Start installing the newest version, in the background: the answer is how
/// far it is, at the start.
async fn install_update(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    let busy = state.busy().await;
    match state.inner.installer.begin(busy) {
        Ok(begun) => (StatusCode::ACCEPTED, Json(begun)).into_response(),
        Err(why) => detail(StatusCode::CONFLICT, &why.to_string()),
    }
}

/// The contract's `CourseStorageDetails`.
#[derive(Serialize)]
struct Storage {
    id: String,
    available: bool,
    /// `~/...` when in the home folder.
    folder: String,
    can_show_folder: bool,
    #[serde(flatten)]
    files: CourseFiles,
}

async fn storage(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
) -> Response {
    if let Err(refusal) = course_instructor(&state, &caller, &workspace_id).await {
        return refusal;
    }
    let can_show_folder = may_configure_computer(&caller.facts);
    let found = blocking(state, move |s| {
        let item = s.registry.get(&workspace_id)?;
        let files = computer::course_files(&item.path);
        Ok(Storage {
            id: item.id,
            available: files.is_some(),
            folder: home_relative(&item.path, &user_home()),
            can_show_folder,
            files: files.unwrap_or_default(),
        })
    })
    .await;
    match found {
        Ok(found) => Json(found).into_response(),
        Err(e @ RegistryError::NotRegistered) => detail(StatusCode::NOT_FOUND, &e.to_string()),
        Err(e) => unavailable(e),
    }
}

async fn show_folder(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
) -> Response {
    if let Err(refusal) = at_computer(&caller) {
        return refusal;
    }
    if let Err(refusal) = course_instructor(&state, &caller, &workspace_id).await {
        return refusal;
    }
    let shown = blocking(state, move |s| {
        Ok(computer::show_folder(&s.registry.get(&workspace_id)?.path))
    })
    .await;
    match shown {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(why)) => detail(
            StatusCode::CONFLICT,
            &format!("Could not show the folder: {why}"),
        ),
        Err(e @ RegistryError::NotRegistered) => detail(StatusCode::NOT_FOUND, &e.to_string()),
        Err(e) => unavailable(e),
    }
}
