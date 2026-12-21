//! `/api/workspaces`: the course list on the home page.
//!
//! Who may do what: the person at this
//! computer (the owner) and server admins may add, remove and delete
//! courses; a course's instructors may change it; a signed-in person sees
//! only the courses whose staff list has them (every course for an admin).
//! Choosing a course's folder also needs a request the person at this
//! computer made.

use crate::AppState;
use crate::course_routes::Busy;
use crate::server_routes::detail;
use crate::session::{self, Caller, Who};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use gradercraft_core::access::may_configure_computer;
use gradercraft_core::assignments::AssignmentError;
use gradercraft_core::course::{CourseError, FieldProblem, course_form};
use gradercraft_core::course_folder::home_relative;
use gradercraft_core::course_move;
use gradercraft_core::course_service::{self, DeleteError, LockError};
use gradercraft_core::next_term;
use gradercraft_core::registry::user_home;
use gradercraft_core::registry::{RegisteredCourse, RegistryError};
use serde::Serialize;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/workspaces", get(list).post(create))
        .route("/api/workspaces/{workspace_id}", put(update).delete(remove))
        .route("/api/workspaces/{workspace_id}/delete", post(delete))
        .route("/api/workspaces/{workspace_id}/move", post(move_course))
        .route("/api/workspaces/{workspace_id}/next-term", post(next_term))
        .route(
            "/api/workspaces/{workspace_id}/freed-space",
            get(freed_space),
        )
}

/// The contract's `WorkspaceSummary`.
#[derive(Serialize)]
pub struct WorkspaceSummary {
    pub number: String,
    pub name: Option<String>,
    pub term: Option<String>,
    pub year: Option<i64>,
    pub id: String,
    pub url: String,
    pub last_opened: Option<String>,
    /// Whether the course folder can be reached (a drive may be unplugged).
    pub available: bool,
}

impl From<RegisteredCourse> for WorkspaceSummary {
    fn from(item: RegisteredCourse) -> Self {
        Self {
            url: item.url(),
            available: item.available(),
            number: item.course.number,
            name: item.course.name,
            term: item.course.term,
            year: item.course.year,
            id: item.id,
            last_opened: item.last_opened,
        }
    }
}

async fn list(State(state): State<AppState>, Extension(caller): Extension<Caller>) -> Response {
    let who = caller.who;
    if who == Who::Nobody {
        return Json(Vec::<WorkspaceSummary>::new()).into_response();
    }
    let listed = blocking(state, move |s| {
        let mut items = s.registry.list()?;
        if let Who::User(user) = &who
            && !user.admin
        {
            items.retain(|item| session::course_role(item, user, &s.owner).is_some());
        }
        Ok(items)
    })
    .await;
    match listed {
        Ok(items) => Json(
            items
                .into_iter()
                .map(WorkspaceSummary::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => unavailable(e),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    body: Bytes,
) -> Response {
    if !caller.who.is_admin() {
        return session::not_admin(ADMINS_ONLY);
    }
    let (details, folder) = match parse(&body, true) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let folder = folder
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty());
    if folder.is_some() && !may_configure_computer(&caller.facts) {
        return detail(
            StatusCode::FORBIDDEN,
            "Only the person at the computer running GraderCraft can choose the folder.",
        );
    }
    let created = blocking(state, move |s| {
        s.registry
            .create(&details, folder.as_deref().map(std::path::Path::new))
    })
    .await;
    match created {
        Ok(item) => (StatusCode::CREATED, Json(WorkspaceSummary::from(item))).into_response(),
        Err(e) if is_conflict(&e) => detail(StatusCode::CONFLICT, &e.to_string()),
        Err(_) => detail(
            StatusCode::SERVICE_UNAVAILABLE,
            "The course could not be created. Check that the server's storage is available and writable.",
        ),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = course_instructor(&state, &caller, &workspace_id).await {
        return refusal;
    }
    let (details, _) = match parse(&body, false) {
        Ok(found) => found,
        Err(response) => return response,
    };
    match blocking(state, move |s| s.registry.update(&workspace_id, &details)).await {
        Ok(item) => Json(WorkspaceSummary::from(item)).into_response(),
        Err(e @ RegistryError::NotRegistered) => detail(StatusCode::NOT_FOUND, &e.to_string()),
        Err(e) => detail(StatusCode::CONFLICT, &e.to_string()),
    }
}

async fn remove(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
) -> Response {
    if !caller.who.is_admin() {
        return session::not_admin(ADMINS_ONLY);
    }
    match blocking(state, move |s| s.registry.remove(&workspace_id)).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e @ RegistryError::NotRegistered) => detail(StatusCode::NOT_FOUND, &e.to_string()),
        Err(e) => unavailable(e),
    }
}

/// The contract's `FreedSpace`.
#[derive(Serialize)]
pub struct FreedSpace {
    pub bytes: u64,
}

/// How much space Delete course would free.
async fn freed_space(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
) -> Response {
    // The same people who may delete a course.
    if !caller.who.is_admin() {
        return session::not_admin(ADMINS_ONLY);
    }
    match blocking(state, move |s| {
        let item = s.registry.get(&workspace_id)?;
        Ok(course_service::freed_bytes(&item.path))
    })
    .await
    {
        Ok(bytes) => Json(FreedSpace { bytes }).into_response(),
        Err(e @ RegistryError::NotRegistered) => detail(StatusCode::NOT_FOUND, &e.to_string()),
        Err(e) => unavailable(e),
    }
}

/// Delete a course and its grades for good, once its number is typed. The
/// course folder goes too when nothing else is in it.
async fn delete(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
    body: Bytes,
) -> Response {
    if !caller.who.is_admin() {
        return session::not_admin(ADMINS_ONLY);
    }
    let typed = match serde_json::from_slice::<serde_json::Value>(&body) {
        Ok(value) => match value.get("number").and_then(|n| n.as_str()) {
            Some(number) => number.trim().to_string(),
            None => {
                return validation(vec![serde_json::json!({
                    "type": "missing", "loc": ["body", "number"], "msg": "Field required",
                })]);
            }
        },
        Err(_) => {
            return validation(vec![serde_json::json!({
                "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
            })]);
        }
    };
    let lookup = {
        let id = workspace_id.clone();
        blocking(state.clone(), move |s| s.registry.get(&id)).await
    };
    let item = match lookup {
        Ok(item) => item,
        Err(e @ RegistryError::NotRegistered) => {
            return detail(StatusCode::NOT_FOUND, &e.to_string());
        }
        Err(e) => return unavailable(e),
    };
    if typed != item.course.number {
        return detail(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("Type {} to delete this course.", item.course.number),
        );
    }
    let courses = &state.inner.courses;
    let _busy = match courses.begin(&item.id, Busy::Deleting) {
        Ok(guard) => guard,
        Err(message) => return detail(StatusCode::CONFLICT, message),
    };
    let lock = courses.close(&item.id).await;
    let set_aside = {
        let state = state.clone();
        tokio::task::spawn_blocking(move || {
            let trash = course_service::set_aside(&item.path, &item.id, lock)?;
            if let Err(e) = state.inner.registry.remove(&item.id) {
                // Put the files back, so the course is not half deleted.
                let _ = course_service::retry_while_busy(|| {
                    std::fs::rename(&trash, item.path.join(course_service::OWN_FOLDER))
                });
                return Err(match e {
                    RegistryError::Database(e) => DeleteError::Io(std::io::Error::other(e)),
                    other => DeleteError::Io(std::io::Error::other(other.to_string())),
                });
            }
            Ok(trash)
        })
        .await
    };
    match set_aside {
        Ok(Ok(trash)) => {
            // The course is gone from the list; removing its files is tidying.
            let _ = tokio::task::spawn_blocking(move || course_service::discard(&trash)).await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(Err(DeleteError::Lock(LockError::InUse))) => detail(
            StatusCode::CONFLICT,
            "Another GraderCraft server is using this course. Close it there, then try again.",
        ),
        Ok(Err(e @ (DeleteError::Unavailable | DeleteError::Changed))) => {
            detail(StatusCode::CONFLICT, &e.to_string())
        }
        failed => {
            // The teacher gets a plain message; the exact cause, such as the
            // system's error for a refused rename, goes to the server log.
            if let Ok(Err(e)) = &failed {
                eprintln!("A course could not be deleted: {e}");
            }
            detail(
                StatusCode::SERVICE_UNAVAILABLE,
                "The course could not be deleted. Check that its folder is available and writable.",
            )
        }
    }
}

/// The contract's `CourseStorage`: where a course (or the default place for
/// new ones) is.
#[derive(Serialize)]
pub struct CourseStorage {
    /// `~/...` when in the home folder.
    pub folder: String,
    pub path: String,
    pub is_default: bool,
    /// Set when the folder is allowed but risky (a cloud-sync folder).
    pub warning: Option<String>,
}

/// Move a course to another folder on this computer: copy it, check the
/// copy, switch the list to it, then remove the old files. Only the person
/// at this computer may choose the folder.
async fn move_course(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = course_instructor(&state, &caller, &workspace_id).await {
        return refusal;
    }
    if !may_configure_computer(&caller.facts) {
        return detail(
            StatusCode::FORBIDDEN,
            "Only the person at the computer running GraderCraft can choose folders on it.",
        );
    }
    let folder = match serde_json::from_slice::<serde_json::Value>(&body) {
        Ok(value) => match value.get("folder").and_then(|f| f.as_str()) {
            Some(folder) => folder.trim().to_string(),
            None => {
                return validation(vec![serde_json::json!({
                    "type": "missing", "loc": ["body", "folder"], "msg": "Field required",
                })]);
            }
        },
        Err(_) => {
            return validation(vec![serde_json::json!({
                "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
            })]);
        }
    };
    let checked = {
        let id = workspace_id.clone();
        blocking(state.clone(), move |s| {
            let item = s.registry.get(&id)?;
            let (target, check) = s.registry.move_check(&id, &folder)?;
            Ok((item, target, check))
        })
        .await
    };
    let (item, target, check) = match checked {
        Ok(found) => found,
        Err(e @ RegistryError::NotRegistered) => {
            return detail(StatusCode::NOT_FOUND, &e.to_string());
        }
        Err(e) => return unavailable(e),
    };
    if let Some(problem) = check.problem {
        return detail(StatusCode::UNPROCESSABLE_ENTITY, &problem);
    }
    let courses = &state.inner.courses;
    let _busy = match courses.begin(&item.id, Busy::Moving) {
        Ok(guard) => guard,
        Err(message) => return detail(StatusCode::CONFLICT, message),
    };
    let lock = courses.close(&item.id).await;
    let moved = {
        let state = state.clone();
        tokio::task::spawn_blocking(move || -> Result<_, String> {
            let root = &item.path;
            if !root.join(gradercraft_core::course::DATABASE).is_file() {
                return Err("This course's folder is unavailable.".into());
            }
            let lock = match lock {
                Some(lock) => lock,
                None => course_service::lock_course(root).map_err(|e| match e {
                    LockError::InUse => "Another GraderCraft server is using this course. Close it there, then try again.".to_string(),
                    other => other.to_string(),
                })?,
            };
            let copied = course_move::copy_course_folder(root, &target, &item.id)
                .map_err(|e| e.to_string())?;
            let moved = match state.inner.registry.relocate(&item.id, &copied.target) {
                Ok(moved) => moved,
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&copied.target);
                    return Err(e.to_string());
                }
            };
            drop(lock);
            course_move::remove_copied(&copied);
            Ok(moved)
        })
        .await
    };
    match moved {
        Ok(Ok(moved)) => Json(CourseStorage {
            folder: home_relative(&moved.path, &user_home()),
            path: moved.path.to_string_lossy().into_owned(),
            is_default: false,
            warning: check.warning,
        })
        .into_response(),
        Ok(Err(message)) => detail(StatusCode::CONFLICT, &message),
        Err(_) => detail(StatusCode::CONFLICT, "The server stopped this work."),
    }
}

pub(crate) const ADMINS_ONLY: &str = "Only admins can add or remove courses.";

/// Refuse anyone but the owner and the course's instructors (an admin is
/// one in every course). An unknown course is 404 for a signed-in person.
pub(crate) async fn course_instructor(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> Result<(), Response> {
    let user = match &caller.who {
        Who::Owner => return Ok(()),
        Who::User(user) => user.clone(),
        Who::Nobody => {
            return Err(detail(
                StatusCode::FORBIDDEN,
                "Only this course's instructors can edit it.",
            ));
        }
    };
    let id = id.to_string();
    let role = blocking(state.clone(), move |s| {
        let item = s.registry.get(&id)?;
        Ok(session::course_role(&item, &user, &s.owner))
    })
    .await;
    match role {
        Ok(Some(role)) if role == "instructor" => Ok(()),
        Ok(_) => Err(detail(
            StatusCode::FORBIDDEN,
            "Only this course's instructors can edit it.",
        )),
        Err(e @ RegistryError::NotRegistered) => Err(detail(StatusCode::NOT_FOUND, &e.to_string())),
        Err(e) => Err(unavailable(e)),
    }
}

/// Run registry work off the async threads: it reads and writes files.
pub(crate) async fn blocking<T: Send + 'static>(
    state: AppState,
    work: impl FnOnce(&crate::Inner) -> Result<T, RegistryError> + Send + 'static,
) -> Result<T, RegistryError> {
    tokio::task::spawn_blocking(move || work(&state.inner))
        .await
        .unwrap_or_else(|e| {
            Err(RegistryError::Conflict(format!(
                "The server stopped this work: {e}"
            )))
        })
}

pub(crate) fn is_conflict(e: &RegistryError) -> bool {
    matches!(
        e,
        RegistryError::Conflict(_)
            | RegistryError::Course(
                CourseError::Exists(_)
                    | CourseError::NotACourse
                    | CourseError::Incompatible
                    | CourseError::NeedsUpgrade
            )
    )
}

pub(crate) fn unavailable(e: RegistryError) -> Response {
    detail(StatusCode::SERVICE_UNAVAILABLE, &e.to_string())
}

/// The course form from a JSON body, or the 422 the web app shows next to
/// each field (the contract's `HTTPValidationError`).
fn parse(
    body: &[u8],
    with_folder: bool,
) -> Result<(gradercraft_core::course::CourseDetails, Option<String>), Response> {
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|_| {
        validation(vec![serde_json::json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })?;
    parse_value(&value, with_folder)
}

/// [`parse`] for a body already read.
fn parse_value(
    value: &serde_json::Value,
    with_folder: bool,
) -> Result<(gradercraft_core::course::CourseDetails, Option<String>), Response> {
    course_form(value, with_folder).map_err(|problems| {
        validation(
            problems
                .iter()
                .map(
                    |FieldProblem {
                         field,
                         message,
                         kind,
                     }| {
                        let loc = if field.is_empty() {
                            serde_json::json!(["body"])
                        } else {
                            serde_json::json!(["body", field])
                        };
                        serde_json::json!({ "type": kind, "loc": loc, "msg": message })
                    },
                )
                .collect(),
        )
    })
}

pub(crate) fn validation(issues: Vec<serde_json::Value>) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(serde_json::json!({ "detail": issues })),
    )
        .into_response()
}

/// `POST /api/workspaces/{id}/next-term`: a new course with the old one's
/// setup (`gradercraft_core::next_term`). The body is the new course's form
/// plus `assignment_ids`, the assignments to copy (all when absent or null).
async fn next_term(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
    body: Bytes,
) -> Response {
    // A new course is an admin's to make; the old one must be this
    // person's to read.
    if !caller.who.is_admin() {
        return session::not_admin(ADMINS_ONLY);
    }
    if let Err(refusal) = course_instructor(&state, &caller, &workspace_id).await {
        return refusal;
    }
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return validation(vec![serde_json::json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })]);
    };
    let ids = match value
        .as_object_mut()
        .and_then(|o| o.remove("assignment_ids"))
    {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Array(items)) => {
            let mut ids = Vec::new();
            for (index, item) in items.into_iter().enumerate() {
                match item {
                    serde_json::Value::String(id) => ids.push(id),
                    _ => {
                        return validation(vec![serde_json::json!({
                            "type": "string_type", "loc": ["body", "assignment_ids", index],
                            "msg": "Input should be a valid string",
                        })]);
                    }
                }
            }
            Some(ids)
        }
        Some(_) => {
            return validation(vec![serde_json::json!({
                "type": "list_type", "loc": ["body", "assignment_ids"],
                "msg": "Input should be a valid list",
            })]);
        }
    };
    let (details, folder) = match parse_value(&value, true) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let folder = folder
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty());
    if folder.is_some() && !may_configure_computer(&caller.facts) {
        return detail(
            StatusCode::FORBIDDEN,
            "Only the person at the computer running GraderCraft can choose the folder.",
        );
    }
    let made = tokio::task::spawn_blocking(move || {
        let registry = &state.inner.registry;
        let old = registry
            .get(&workspace_id)
            .map_err(NextTermError::Registry)?;
        let source = gradercraft_core::course::Course::open(&old.path)
            .map_err(|e| NextTermError::Registry(RegistryError::Course(e)))?;
        let created = registry
            .create(&details, folder.as_deref().map(std::path::Path::new))
            .map_err(NextTermError::Registry)?;
        let started = gradercraft_core::course::Course::open(&created.path)
            .map_err(AssignmentError::Course)
            .and_then(|target| next_term::start_next_term(&source, &target, ids.as_deref()));
        match started {
            Ok(_) => Ok(created),
            Err(e) => {
                discard_new_course(registry, &created);
                Err(NextTermError::Copy(e))
            }
        }
    })
    .await
    .unwrap_or_else(|e| {
        Err(NextTermError::Registry(RegistryError::Conflict(format!(
            "The server stopped this work: {e}"
        ))))
    });
    match made {
        Ok(item) => (StatusCode::CREATED, Json(WorkspaceSummary::from(item))).into_response(),
        Err(NextTermError::Registry(e @ RegistryError::NotRegistered)) => {
            detail(StatusCode::NOT_FOUND, &e.to_string())
        }
        Err(NextTermError::Registry(e)) if is_conflict(&e) => {
            detail(StatusCode::CONFLICT, &e.to_string())
        }
        // The only request error before copying: an assignment not in the course.
        Err(NextTermError::Copy(AssignmentError::Invalid(message))) => {
            detail(StatusCode::NOT_FOUND, &message)
        }
        Err(NextTermError::Copy(
            e @ (AssignmentError::Conflict(_) | AssignmentError::Parse(_)),
        )) => detail(StatusCode::CONFLICT, &e.to_string()),
        Err(_) => detail(
            StatusCode::SERVICE_UNAVAILABLE,
            "The new course could not be made. Check that the server's storage is available and writable.",
        ),
    }
}

enum NextTermError {
    Registry(RegistryError),
    Copy(AssignmentError),
}

/// Undo a half-made course: unregister it and remove what was made.
fn discard_new_course(registry: &gradercraft_core::registry::Registry, item: &RegisteredCourse) {
    let _ = registry.remove(&item.id);
    let _ = std::fs::remove_dir_all(item.path.join(".gradercraft"));
    let _ = std::fs::remove_dir(&item.path);
}
