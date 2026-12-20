//! A course's staff and who grades which question, under
//! `/courses/{id}/api`. Rules live in `gradercraft_core::staff`; these
//! routes only translate HTTP.

use crate::AppState;
use crate::answer_key_routes::parse_body;
use crate::course_routes::{CourseCaller, OpenCourse, blocking, course_error};
use crate::server_routes::detail;
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use gradercraft_core::course::Course;
use gradercraft_core::settings::ServerSettings;
use gradercraft_core::staff::{self, StaffError, StaffMember};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

const NO_SIGN_IN: &str = "Staff is managed within a course when sign-in is on.";
const MANAGE_FORBIDDEN: &str = "Only instructors can manage staff.";
const ASSIGN_FORBIDDEN: &str = "Only instructors can assign graders.";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/staff", get(list).post(add))
        .route("/api/staff/role", put(change_role))
        .route("/api/staff/remove", post(remove))
        .route(
            "/api/assignments/{assignment_id}/question-assignments",
            get(assigned).put(assign),
        )
}

/// Run staff work off the async threads and answer with its result.
async fn run<T: Serialize + Send + 'static>(
    state: &AppState,
    opened: &Arc<OpenCourse>,
    changes: bool,
    work: impl FnOnce(&Course, &ServerSettings) -> Result<T, StaffError> + Send + 'static,
) -> Response {
    let (state, course) = (state.clone(), opened.clone());
    let done = blocking(move || Ok(work(&course.course, &state.inner.settings))).await;
    match done {
        Ok(Ok(value)) => {
            if changes {
                opened.changed();
            }
            Json(value).into_response()
        }
        Ok(Err(e @ StaffError::Refused(_))) => {
            detail(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string())
        }
        Ok(Err(e @ StaffError::NoAssignment)) => detail(StatusCode::NOT_FOUND, &e.to_string()),
        Ok(Err(StaffError::Course(e))) | Err(e) => course_error(e),
    }
}

/// Staff lists exist with sign-in on, and only instructors see them.
fn may_manage(state: &AppState, caller: &CourseCaller) -> Result<(), Response> {
    if !state.inner.settings.auth_enabled {
        return Err(detail(StatusCode::NOT_FOUND, NO_SIGN_IN));
    }
    caller.require_instructor(MANAGE_FORBIDDEN)
}

/// The signed-in person, who cannot change their own access.
fn signed_in(caller: &CourseCaller) -> Option<String> {
    (!caller.is_owner).then(|| caller.viewer.login.clone())
}

async fn list(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
) -> Response {
    if let Err(refusal) = may_manage(&state, &caller) {
        return refusal;
    }
    run(&state, &opened, false, staff::staff).await
}

async fn add(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = may_manage(&state, &caller) {
        return refusal;
    }
    let member: StaffMember = match parse_body(&body) {
        Ok(member) => member,
        Err(response) => return response,
    };
    run(&state, &opened, true, move |course, settings| {
        staff::add(course, settings, &member)?;
        staff::staff(course, settings)
    })
    .await
}

async fn change_role(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = may_manage(&state, &caller) {
        return refusal;
    }
    let member: StaffMember = match parse_body(&body) {
        Ok(member) => member,
        Err(response) => return response,
    };
    run(&state, &opened, true, move |course, settings| {
        staff::change_role(course, settings, &member, signed_in(&caller).as_deref())?;
        staff::staff(course, settings)
    })
    .await
}

#[derive(Deserialize)]
struct StaffEmail {
    email: String,
}

async fn remove(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = may_manage(&state, &caller) {
        return refusal;
    }
    let person: StaffEmail = match parse_body(&body) {
        Ok(person) => person,
        Err(response) => return response,
    };
    run(&state, &opened, true, move |course, settings| {
        staff::remove(
            course,
            settings,
            &person.email,
            signed_in(&caller).as_deref(),
        )?;
        staff::staff(course, settings)
    })
    .await
}

/// Everyone in the course sees who grades what.
async fn assigned(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment)): Path<(String, String)>,
) -> Response {
    run(&state, &opened, false, move |course, settings| {
        staff::question_assignments(course, settings, &assignment)
    })
    .await
}

#[derive(Deserialize)]
struct QuestionAssignmentsUpdate {
    assignments: BTreeMap<String, String>,
}

async fn assign(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(ASSIGN_FORBIDDEN) {
        return refusal;
    }
    let update: QuestionAssignmentsUpdate = match parse_body(&body) {
        Ok(update) => update,
        Err(response) => return response,
    };
    run(&state, &opened, true, move |course, settings| {
        staff::assign_questions(course, settings, &assignment, &update.assignments)?;
        staff::question_assignments(course, settings, &assignment)
    })
    .await
}
