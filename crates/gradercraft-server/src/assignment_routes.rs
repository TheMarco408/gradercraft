//! A course's assignments under `/courses/{id}/api/assignments`:
//! list, create, save the answer key, delete, duplicate. Rules live in
//! `gradercraft_core::assignments`; these routes only translate HTTP.

use crate::course_routes::{
    CREATE_FORBIDDEN, CourseCaller, KEY_FORBIDDEN, OpenCourse, blocking, course_error,
};
use crate::draft_routes::unreadable;
use crate::server_routes::detail;
use crate::submission_routes::actor;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::Path,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use gradercraft_core::answer_key;
use gradercraft_core::assignments::{self, AssignmentError};
use gradercraft_core::qa::QuestionEdits;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub fn routes() -> Router<crate::AppState> {
    Router::new()
        .route("/api/assignments", get(list).post(create))
        .route(
            "/api/assignments/{assignment_id}",
            put(update).delete(remove),
        )
        .route(
            "/api/assignments/{assignment_id}/duplicate",
            post(duplicate),
        )
        .merge(crate::answer_key_routes::routes())
        .merge(crate::assignment_folder_routes::routes())
}

/// The contract's `AssignmentSaved`: on a graded assignment, how many
/// answers took the new key and how many grades changed.
#[derive(Serialize)]
pub struct AssignmentSaved {
    pub id: String,
    pub title: String,
    pub refreshed: u32,
    pub regraded: u32,
}

/// The part of the contract's `AssignmentUpdate` that is not a string field:
/// what the question editor changed. `None` from the Markdown view.
#[derive(Deserialize)]
struct EditorChanges {
    #[serde(default)]
    question_edits: Option<QuestionEdits>,
}

/// The string fields `names` of a JSON body, or the 422 the web app reads.
pub(crate) fn fields(body: &[u8], names: &[&str]) -> Result<Vec<String>, Response> {
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|_| {
        validation(vec![serde_json::json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })?;
    let mut found = Vec::new();
    let mut problems = Vec::new();
    for name in names {
        match value.get(*name) {
            Some(serde_json::Value::String(text)) => found.push(text.clone()),
            Some(_) => problems.push(serde_json::json!({
                "type": "string_type", "loc": ["body", name], "msg": "Input should be a valid string",
            })),
            None => problems.push(serde_json::json!({
                "type": "missing", "loc": ["body", name], "msg": "Field required",
            })),
        }
    }
    if problems.is_empty() {
        Ok(found)
    } else {
        Err(validation(problems))
    }
}

/// An assignment error in the shape the web app reads; a key that cannot be
/// read also says where.
pub(crate) fn failed(e: AssignmentError) -> Response {
    match e {
        // Only a problem the reader could place carries a location.
        AssignmentError::Parse(error)
            if error.location == gradercraft_core::qa::QaErrorLocation::default() =>
        {
            detail(StatusCode::UNPROCESSABLE_ENTITY, &error.message)
        }
        AssignmentError::Parse(error) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": error.message, "location": error.location })),
        )
            .into_response(),
        AssignmentError::Invalid(message) => detail(StatusCode::UNPROCESSABLE_ENTITY, &message),
        e @ AssignmentError::NotFound => detail(StatusCode::NOT_FOUND, &e.to_string()),
        AssignmentError::Conflict(message) => detail(StatusCode::CONFLICT, &message),
        AssignmentError::Course(e) => course_error(e),
    }
}

/// Run assignment work off the async threads.
pub(crate) async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AssignmentError> + Send + 'static,
) -> Result<T, AssignmentError> {
    let result = blocking(move || Ok(work())).await;
    match result {
        Ok(inner) => inner,
        Err(e) => Err(AssignmentError::Course(e)),
    }
}

async fn list(Extension(opened): Extension<Arc<OpenCourse>>) -> Response {
    match blocking(move || opened.course.assignments()).await {
        Ok(items) => Json(items).into_response(),
        Err(e) => course_error(e),
    }
}

/// `POST .../assignments {"qa_markdown"}`: make an assignment from an answer
/// key. Only an instructor may.
async fn create(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(CREATE_FORBIDDEN) {
        return refusal;
    }
    let source = match fields(&body, &["qa_markdown"]) {
        Ok(mut found) => found.remove(0),
        Err(response) => return response,
    };
    let course = opened.clone();
    let made = run(move || {
        assignments::preview_qa(&source)?;
        assignments::create(&course.course, &source)
    })
    .await;
    match made {
        Ok(made) => {
            opened.changed();
            (StatusCode::CREATED, Json(made)).into_response()
        }
        Err(e) => failed(e),
    }
}

/// `PUT .../assignments/{id}`: save the answer key. Only an instructor may,
/// because the key decides every paper's grade. Once there are scans or
/// submissions the change also regrades them; before that, `question_edits`
/// lets answer boxes move with their questions.
async fn update(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let (source, expected) = match fields(&body, &["qa_markdown", "expected_qa_markdown"]) {
        Ok(found) => (found[0].clone(), found[1].clone()),
        Err(response) => return response,
    };
    let edits = match serde_json::from_slice::<EditorChanges>(&body) {
        Ok(changes) => changes.question_edits,
        Err(e) => return unreadable(e),
    };
    let course = opened.clone();
    let by = actor(&caller);
    let saved = run(move || {
        let title = assignments::title_of(&assignments::preview_qa(&source)?.document);
        if !answer_key::has_papers(&course.course, &assignment_id)? {
            let saved = assignments::update(
                &course.course,
                &assignment_id,
                &source,
                &expected,
                edits.as_ref(),
            )?;
            return Ok(AssignmentSaved {
                id: saved.id,
                title: saved.title,
                refreshed: 0,
                regraded: 0,
            });
        }
        let done = answer_key::replace_key(
            &course.course,
            &assignment_id,
            &source,
            &expected,
            by.as_deref(),
        )?;
        Ok(AssignmentSaved {
            id: assignment_id,
            title,
            refreshed: done.refreshed,
            regraded: done.regraded,
        })
    })
    .await;
    match saved {
        Ok(saved) => {
            opened.changed();
            Json(saved).into_response()
        }
        Err(e) => failed(e),
    }
}

/// `DELETE .../assignments/{id}`: delete the assignment with its scans and
/// grades for good. Only an instructor may, because nothing can bring them
/// back.
async fn remove(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    if let Err(refusal) = caller.require_instructor("Only instructors can delete an assignment.") {
        return refusal;
    }
    let course = opened.clone();
    match run(move || assignments::delete(&course.course, &assignment_id)).await {
        Ok(()) => {
            opened.changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => failed(e),
    }
}

/// `POST .../duplicate {"title"}`: copy an assignment as a new one. The
/// title is 1 to 200 characters. Only an instructor may.
async fn duplicate(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(CREATE_FORBIDDEN) {
        return refusal;
    }
    let title = match fields(&body, &["title"]) {
        Ok(mut found) => found.remove(0),
        Err(response) => return response,
    };
    let length = title.chars().count();
    if length == 0 || length > 200 {
        let (kind, message, limit) = if length == 0 {
            (
                "string_too_short",
                "String should have at least 1 character",
                "min_length",
            )
        } else {
            (
                "string_too_long",
                "String should have at most 200 characters",
                "max_length",
            )
        };
        let bound = if length == 0 { 1 } else { 200 };
        return validation(vec![serde_json::json!({
            "type": kind, "loc": ["body", "title"], "msg": message, "input": title,
            "ctx": { limit: bound },
        })]);
    }
    let course = opened.clone();
    match run(move || assignments::duplicate(&course.course, &assignment_id, &title)).await {
        Ok(copy) => {
            opened.changed();
            (StatusCode::CREATED, Json(copy)).into_response()
        }
        Err(e) => failed(e),
    }
}
