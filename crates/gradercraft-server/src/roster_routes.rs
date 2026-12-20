//! A course's roster under `/courses/{id}/api/roster`: list,
//! add, edit and remove students, and import a roster CSV. Rules live in
//! `gradercraft_core::roster`; these routes only translate HTTP.
//!
//! Only an instructor may manage the roster. With sign-in off every caller is
//! the course owner, who is one.

use crate::course_routes::{CourseCaller, OpenCourse, blocking, course_error};
use crate::server_routes::detail;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{Path, Query},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use futures_util::StreamExt;
use gradercraft_core::roster::{
    self, ImportMode, Issue, MAX_ROSTER_BYTES, RosterError, StudentDetails,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// Every roster route is for instructors only.
pub fn routes() -> Router<crate::AppState> {
    Router::new()
        .route("/api/roster", get(list))
        .route("/api/roster/students", post(add))
        .route(
            "/api/roster/students/{student_id}",
            put(edit).delete(remove),
        )
        .route("/api/roster/import/preview", post(preview_import))
        .route("/api/roster/import", post(import))
        .layer(axum::middleware::from_fn(instructors_only))
}

const ROSTER_FORBIDDEN: &str = "Only instructors can manage the roster.";

async fn instructors_only(
    caller: Option<Extension<CourseCaller>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let refusal = match caller {
        Some(Extension(caller)) => caller.require_instructor(ROSTER_FORBIDDEN),
        None => Err(detail(StatusCode::FORBIDDEN, ROSTER_FORBIDDEN)),
    };
    match refusal {
        Ok(()) => next.run(request).await,
        Err(response) => response,
    }
}

/// A roster error in the shape the web app reads.
fn failed(e: RosterError) -> Response {
    match e {
        RosterError::NotFound(message) => detail(StatusCode::NOT_FOUND, &message),
        RosterError::Conflict(message) => detail(StatusCode::CONFLICT, &message),
        RosterError::Invalid(message) => detail(StatusCode::UNPROCESSABLE_ENTITY, &message),
        // This one names the field it is about.
        RosterError::Taken { field, message } => (
            StatusCode::CONFLICT,
            Json(json!({
                "detail": [{ "loc": ["body", field], "msg": message, "type": "conflict" }]
            })),
        )
            .into_response(),
        RosterError::Course(e) => course_error(e),
    }
}

/// Run roster work off the async threads.
async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, RosterError> + Send + 'static,
) -> Result<T, RosterError> {
    match blocking(move || Ok(work())).await {
        Ok(inner) => inner,
        Err(e) => Err(RosterError::Course(e)),
    }
}

fn type_error(loc: Vec<Value>, kind: &str, message: &str, input: &Value) -> Value {
    json!({ "type": kind, "loc": loc, "msg": message, "input": input })
}

/// The student details in a JSON body, checked, plus `expected_revision` when `revision` is set. Every problem is
/// reported together, in field order.
fn student_body(body: &[u8], revision: bool) -> Result<(StudentDetails, i64), Response> {
    let value: Value = serde_json::from_slice(body).map_err(|_| {
        validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })?;
    let Value::Object(object) = &value else {
        return Err(validation(vec![type_error(
            vec![json!("body")],
            "model_attributes_type",
            "Input should be a valid dictionary or object to extract fields from",
            &value,
        )]));
    };
    // A text field: `required` ones must be present; others default to "".
    let text = |field: &'static str,
                required: bool,
                check: &dyn Fn(&str) -> Result<String, Issue>,
                errors: &mut Vec<Value>| match object.get(field) {
        None if required => {
            errors.push(json!({
                "type": "missing", "loc": ["body", field], "msg": "Field required", "input": value,
            }));
            String::new()
        }
        None => String::new(),
        Some(Value::String(text)) => match check(text) {
            Ok(clean) => clean,
            Err(found) => {
                errors.push(type_error(
                    vec![json!("body"), json!(field)],
                    found.kind,
                    &found.message,
                    &object[field],
                ));
                String::new()
            }
        },
        Some(other) => {
            errors.push(type_error(
                vec![json!("body"), json!(field)],
                "string_type",
                "Input should be a valid string",
                other,
            ));
            String::new()
        }
    };
    let mut found: Vec<Value> = Vec::new();
    let sid = text("sid", true, &roster::check_sid, &mut found);
    let first = text(
        "first_name",
        false,
        &|v| roster::check_name("first_name", v),
        &mut found,
    );
    let last = text(
        "last_name",
        false,
        &|v| roster::check_name("last_name", v),
        &mut found,
    );
    let email = match object.get("email") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => match roster::check_email(text) {
            Ok(email) => email,
            Err(found_issue) => {
                found.push(type_error(
                    vec![json!("body"), json!("email")],
                    found_issue.kind,
                    &found_issue.message,
                    &object["email"],
                ));
                None
            }
        },
        Some(other) => {
            // `str | None`: neither branch took it.
            found.push(type_error(
                vec![json!("body"), json!("email"), json!("str")],
                "string_type",
                "Input should be a valid string",
                other,
            ));
            found.push(type_error(
                vec![json!("body"), json!("email"), json!("none")],
                "none_required",
                "Input should be None",
                other,
            ));
            None
        }
    };
    let mut expected = 0;
    if revision {
        match object.get("expected_revision") {
            None => found.push(json!({
                "type": "missing", "loc": ["body", "expected_revision"],
                "msg": "Field required", "input": value,
            })),
            Some(number) => match number.as_i64() {
                Some(n) => expected = n,
                None => found.push(type_error(
                    vec![json!("body"), json!("expected_revision")],
                    "int_type",
                    "Input should be a valid integer",
                    number,
                )),
            },
        }
    }
    if !found.is_empty() {
        return Err(validation(found));
    }
    match StudentDetails::new(sid, first, last, email) {
        Ok(details) => Ok((details, expected)),
        Err(missing) => Err(validation(vec![type_error(
            vec![json!("body")],
            missing.kind,
            &missing.message,
            &value,
        )])),
    }
}

async fn list(Extension(opened): Extension<Arc<OpenCourse>>) -> Response {
    match blocking(move || opened.course.students()).await {
        Ok(students) => Json(students).into_response(),
        Err(e) => course_error(e),
    }
}

async fn add(Extension(opened): Extension<Arc<OpenCourse>>, body: Bytes) -> Response {
    let (details, _) = match student_body(&body, false) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let course = opened.clone();
    match run(move || roster::add_student(&course.course, &details)).await {
        Ok(student) => {
            opened.changed();
            (StatusCode::CREATED, Json(student)).into_response()
        }
        Err(e) => failed(e),
    }
}

async fn edit(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, student_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let (details, expected) = match student_body(&body, true) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let course = opened.clone();
    let changed =
        run(move || roster::update_student(&course.course, &student_id, &details, expected)).await;
    match changed {
        Ok(change) => {
            opened.changed();
            Json(change).into_response()
        }
        Err(e) => failed(e),
    }
}

async fn remove(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, student_id)): Path<(String, String)>,
) -> Response {
    let course = opened.clone();
    match run(move || roster::remove_student(&course.course, &student_id)).await {
        Ok(()) => {
            opened.changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => failed(e),
    }
}

/// The request body, read only up to one byte past the roster size limit:
/// an oversize file is then reported by the reader instead of being refused outright.
async fn csv_body(body: Body) -> Vec<u8> {
    let mut data = Vec::new();
    let mut stream = body.into_data_stream();
    while let Some(Ok(chunk)) = stream.next().await {
        data.extend_from_slice(&chunk);
        if data.len() > MAX_ROSTER_BYTES {
            break;
        }
    }
    data
}

async fn preview_import(Extension(opened): Extension<Arc<OpenCourse>>, body: Body) -> Response {
    let data = csv_body(body).await;
    match run(move || roster::import_roster(&opened.course, &data, ImportMode::Preview)).await {
        Ok(result) => Json(result).into_response(),
        Err(e) => failed(e),
    }
}

async fn import(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    let Some(expected) = query.get("expected").cloned() else {
        return validation(vec![json!({
            "type": "missing", "loc": ["query", "expected"], "msg": "Field required", "input": null,
        })]);
    };
    let data = csv_body(body).await;
    let course = opened.clone();
    let imported = run(move || {
        roster::import_roster(
            &course.course,
            &data,
            ImportMode::Apply {
                expected: &expected,
            },
        )
    })
    .await;
    match imported {
        Ok(result) if !result.problems.is_empty() => failed(RosterError::Invalid(
            "Fix the problems in this file, then import it again.".into(),
        )),
        Ok(result) => {
            opened.changed();
            Json(result).into_response()
        }
        Err(e) => failed(e),
    }
}
