//! `/api/course-storage`: where new courses go, and checking a folder. A
//! folder path reads this computer's disk, so only the person at it may send
//! one. Moving a course is in `workspace_routes`.

use crate::AppState;
use crate::server_routes::detail;
use crate::session::{self, Caller};
use crate::workspace_routes::{ADMINS_ONLY, CourseStorage, blocking, unavailable, validation};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::access::may_configure_computer;
use gradercraft_core::course::course_form;
use gradercraft_core::course_folder::{
    check_course_folder, check_parent_folder, home_relative, resolved,
};
use gradercraft_core::home::default_courses_dir;
use gradercraft_core::registry::{RegistryError, user_home};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/course-storage", get(current).put(change))
        .route("/api/course-storage/check", post(check))
        .route("/api/course-storage/suggest", post(suggest))
}

fn here(caller: &Caller) -> Result<(), Response> {
    if !caller.who.is_admin() {
        return Err(session::not_admin(ADMINS_ONLY));
    }
    if !may_configure_computer(&caller.facts) {
        return Err(detail(
            StatusCode::FORBIDDEN,
            "Only the person at the computer running GraderCraft can choose folders on it.",
        ));
    }
    Ok(())
}

/// The request's JSON, from the person at this computer.
fn asked(caller: &Caller, body: &[u8]) -> Result<Value, Response> {
    here(caller)?;
    serde_json::from_slice(body).map_err(|_| {
        validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })
}

fn storage(inner: &crate::Inner) -> Result<CourseStorage, RegistryError> {
    let parent = inner.registry.default_parent();
    let home = user_home();
    Ok(CourseStorage {
        folder: home_relative(&parent, &home),
        is_default: parent == resolved(&default_courses_dir()),
        warning: check_parent_folder(&parent, &inner.registry.registered_paths()?, &home).warning,
        path: parent.to_string_lossy().into_owned(),
    })
}

async fn current(State(state): State<AppState>, Extension(caller): Extension<Caller>) -> Response {
    if let Err(refusal) = here(&caller) {
        return refusal;
    }
    match blocking(state, storage).await {
        Ok(found) => Json(found).into_response(),
        Err(e) => unavailable(e),
    }
}

async fn change(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    body: Bytes,
) -> Response {
    let value = match asked(&caller, &body) {
        Ok(value) => value,
        Err(refusal) => return refusal,
    };
    let path = match value.get("path") {
        None | Some(Value::Null) => None,
        Some(Value::String(path)) => Some(path.trim().to_string()).filter(|p| !p.is_empty()),
        Some(_) => return not_text("path"),
    };
    let changed = blocking(state, move |s| {
        s.registry
            .set_default_parent(path.as_deref().map(Path::new))?;
        storage(s)
    })
    .await;
    match changed {
        Ok(found) => Json(found).into_response(),
        Err(e @ (RegistryError::Conflict(_) | RegistryError::Settings(_))) => {
            detail(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string())
        }
        Err(e) => unavailable(e),
    }
}

fn not_text(field: &str) -> Response {
    validation(vec![json!({
        "type": "string_type", "loc": ["body", field], "msg": "Input should be a valid string",
    })])
}

async fn check(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    body: Bytes,
) -> Response {
    let value = match asked(&caller, &body) {
        Ok(value) => value,
        Err(refusal) => return refusal,
    };
    let Some(folder) = value["path"].as_str().map(|p| p.trim().to_string()) else {
        return not_text("path");
    };
    if folder.is_empty() {
        return detail(StatusCode::UNPROCESSABLE_ENTITY, "Enter a folder.");
    }
    let purpose = value["purpose"].as_str().unwrap_or("course").to_string();
    if !["course", "courses", "move"].contains(&purpose.as_str()) {
        return validation(vec![json!({
            "type": "literal_error", "loc": ["body", "purpose"],
            "msg": "Input should be 'course', 'courses' or 'move'",
        })]);
    }
    let moving = value["workspace_id"].as_str().map(str::to_string);
    let checked = blocking(state, move |s| {
        let home = user_home();
        if purpose == "move"
            && let Some(id) = moving
        {
            return s.registry.move_check(&id, &folder);
        }
        let path = match Path::new(&folder).strip_prefix("~") {
            Ok(rest) => home.join(rest),
            Err(_) => PathBuf::from(&folder),
        };
        let registered = s.registry.registered_paths()?;
        let check = if purpose == "courses" {
            check_parent_folder(&path, &registered, &home)
        } else {
            check_course_folder(&path, &registered, &home)
        };
        Ok((path, check))
    })
    .await;
    match checked {
        Ok((path, check)) => Json(json!({
            "path": path.to_string_lossy(),
            "folder": home_relative(&path, &user_home()),
            "problem": check.problem,
            "warning": check.warning,
        }))
        .into_response(),
        Err(e @ RegistryError::NotRegistered) => detail(StatusCode::NOT_FOUND, &e.to_string()),
        Err(e) => unavailable(e),
    }
}

/// Where a course goes by default, for what is typed so far: a form that is
/// not complete yet still gets a folder.
async fn suggest(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    body: Bytes,
) -> Response {
    let value = match asked(&caller, &body) {
        Ok(value) => value,
        Err(refusal) => return refusal,
    };
    let suggested = blocking(state, move |s| {
        let details = match course_form(&value, false) {
            Ok((details, _)) => details,
            Err(_) => gradercraft_core::course::CourseDetails {
                number: "course".into(),
                name: None,
                term: None,
                year: None,
            },
        };
        s.registry.destination(&details)
    })
    .await;
    match suggested {
        Ok(path) => Json(json!({
            "path": path.to_string_lossy(),
            "folder": home_relative(&path, &user_home()),
        }))
        .into_response(),
        Err(e) => unavailable(e),
    }
}
