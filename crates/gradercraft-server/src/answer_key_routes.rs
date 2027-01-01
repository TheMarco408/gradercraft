//! The answer key of an assignment under `/courses/{id}/api`: reading it and
//! its grading progress, saving it, saving one rubric, and adding or removing
//! versions. Rules live in `gradercraft_core` (`answer_key`,
//! `outline`, `statistics`, `qa`); these routes only translate HTTP.
//!
//! Not here: the two `rubric/draft` routes, which need the AI assistant
//!.

use crate::assignment_routes::{failed, fields, run};
use crate::course_routes::{CourseCaller, KEY_FORBIDDEN, OpenCourse};
use crate::server_routes::detail;
use crate::submission_routes::actor;
use crate::template_routes::upload;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Query},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use gradercraft_core::answer_key::{self, RubricChange};
use gradercraft_core::assignments::{self, AssignmentError};
use gradercraft_core::key_file::{KeyFileError, MAX_KEY_FILE_BYTES, review_key_file};
use gradercraft_core::qa::{QaRubricItem, SourceLine, answer_fields, check_answer_key};
use gradercraft_core::statistics;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

pub fn routes() -> Router<crate::AppState> {
    Router::new()
        .route("/api/assignment-summaries", get(summaries))
        .route("/api/assignments/{assignment_id}/qa", get(qa))
        .route("/api/assignments/{assignment_id}/source", get(source))
        .route(
            "/api/assignments/{assignment_id}/answer-fields",
            get(answer_fields_of),
        )
        .route("/api/assignments/{assignment_id}/key-check", get(key_check))
        .route(
            "/api/assignments/{assignment_id}/answer-import/preview",
            post(import_preview).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/assignments/{assignment_id}/statistics", get(stats))
        .route(
            "/api/assignments/{assignment_id}/answer-key",
            put(replace_key),
        )
        .route(
            "/api/assignments/{assignment_id}/questions/{question_id}/rubric",
            put(save_rubric),
        )
        .route(
            "/api/assignments/{assignment_id}/versions",
            post(add_version),
        )
        .route(
            "/api/assignments/{assignment_id}/versions/{version}",
            axum::routing::delete(remove_version),
        )
}

/// A 422 for a body that is not JSON of the expected shape.
fn bad_body(message: String) -> Response {
    validation(vec![serde_json::json!({
        "type": "value_error", "loc": ["body"], "msg": message,
    })])
}

/// A body of type `T`, or the 422 the web app reads.
pub(crate) fn parse_body<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Response> {
    serde_json::from_slice(body).map_err(|e| {
        if serde_json::from_slice::<serde_json::Value>(body).is_err() {
            validation(vec![serde_json::json!({
                "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
            })])
        } else {
            bad_body(e.to_string())
        }
    })
}

async fn summaries(Extension(opened): Extension<Arc<OpenCourse>>) -> Response {
    match run(move || statistics::assignment_summaries(&opened.course)).await {
        Ok(items) => Json(items).into_response(),
        Err(e) => failed(e),
    }
}

async fn qa(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    let found = run(move || {
        let text = assignments::source(&opened.course, &assignment_id)?;
        Ok(assignments::parse_preview(&text)?.with_missing_pictures(&opened.course))
    })
    .await;
    match found {
        Ok(preview) => Json(preview).into_response(),
        Err(e) => failed(e),
    }
}

/// `POST .../answer-import/preview?filename=`: what importing this file
/// would change. Nothing is saved.
async fn import_preview(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(mut query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    let Some(filename) = query.remove("filename") else {
        return validation(vec![serde_json::json!({
            "type": "missing", "loc": ["query", "filename"], "msg": "Field required",
            "input": null,
        })]);
    };
    let too_large = "An answer file can be at most 10 MB.";
    let data = match upload(body, MAX_KEY_FILE_BYTES, too_large).await {
        Ok(data) => data,
        Err(response) => return response,
    };
    let review = run(move || {
        let current = assignments::source(&opened.course, &assignment_id)?;
        Ok(review_key_file(&current, &filename, &data))
    });
    match review.await {
        Ok(Ok(review)) => Json(review).into_response(),
        Ok(Err(KeyFileError {
            message,
            code: Some(code),
        })) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": message, "code": code })),
        )
            .into_response(),
        Ok(Err(e)) => detail(StatusCode::UNPROCESSABLE_ENTITY, &e.message),
        Err(e) => failed(e),
    }
}

async fn source(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    match run(move || assignments::source(&opened.course, &assignment_id)).await {
        Ok(text) => Json(serde_json::json!({ "qa_markdown": text })).into_response(),
        Err(e) => failed(e),
    }
}

#[derive(Serialize)]
struct Choice {
    label: String,
    text: String,
}

/// The contract's `AnswerFieldInfo`.
#[derive(Serialize)]
struct AnswerFieldInfo {
    question_id: String,
    version: Option<String>,
    label: String,
    prompt: String,
    points: gradercraft_core::qa::Points,
    choices: Vec<Choice>,
    answers: Vec<String>,
}

fn some(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

async fn answer_fields_of(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    let found = run(move || {
        let text = assignments::source(&opened.course, &assignment_id)?;
        Ok(answer_fields(&text)?)
    })
    .await;
    match found {
        Ok(items) => Json(
            items
                .into_iter()
                .map(|field| AnswerFieldInfo {
                    question_id: field.key,
                    version: some(field.version),
                    label: field.label,
                    prompt: field.prompt,
                    points: field.points,
                    choices: field
                        .choices
                        .into_iter()
                        .map(|(label, text)| Choice { label, text })
                        .collect(),
                    answers: field.answers,
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => failed(e),
    }
}

#[derive(Serialize)]
struct KeyProblem {
    question_id: String,
    version: Option<String>,
    message: String,
}

async fn key_check(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    let found = run(move || {
        let text = assignments::source(&opened.course, &assignment_id)?;
        Ok(check_answer_key(&text))
    })
    .await;
    match found {
        Ok(result) => Json(serde_json::json!({
            "errors": result.errors,
            "warnings": result.warnings,
            "problems": result.located.into_iter().map(|(version, question_id, message)| KeyProblem {
                question_id,
                version: some(version),
                message,
            }).collect::<Vec<_>>(),
        }))
        .into_response(),
        Err(e) => failed(e),
    }
}

async fn stats(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    match run(move || statistics::statistics(&opened.course, &assignment_id)).await {
        Ok(items) => Json(items).into_response(),
        Err(e) => failed(e),
    }
}

/// `PUT .../answer-key {qa_markdown, expected_qa_markdown}`.
async fn replace_key(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    // Owner only.
    if let Err(refusal) = caller.require_owner("replace its answer key") {
        return refusal;
    }
    let (source, expected) = match fields(&body, &["qa_markdown", "expected_qa_markdown"]) {
        Ok(found) => (found[0].clone(), found[1].clone()),
        Err(response) => return response,
    };
    let course = opened.clone();
    let by = actor(&caller);
    let saved = run(move || {
        answer_key::replace_key(
            &course.course,
            &assignment_id,
            &source,
            &expected,
            by.as_deref(),
        )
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

/// A rubric line as the web app sends it: only the label is required.
#[derive(Deserialize)]
struct RubricItemIn {
    label: String,
    /// A named group of criteria, and whether only one of them may be chosen.
    #[serde(default)]
    group: bool,
    #[serde(default)]
    pick_one: bool,
    #[serde(default)]
    points_delta: Option<f64>,
    #[serde(default)]
    notes: Vec<String>,
    #[serde(default)]
    subitems: Vec<RubricItemIn>,
    #[serde(default)]
    default_comment: Option<String>,
    #[serde(default)]
    source_line: Option<usize>,
}

impl From<RubricItemIn> for QaRubricItem {
    fn from(item: RubricItemIn) -> Self {
        QaRubricItem {
            label: item.label,
            group: item.group,
            pick_one: item.pick_one,
            points_delta: item.points_delta,
            notes: item.notes,
            subitems: item.subitems.into_iter().map(Into::into).collect(),
            default_comment: item.default_comment,
            source_line: SourceLine(item.source_line),
        }
    }
}

/// The contract's `RubricEdit`.
#[derive(Deserialize)]
struct RubricEditIn {
    #[serde(default)]
    version: Option<String>,
    rubric: Vec<RubricItemIn>,
    expected_rubric: Vec<RubricItemIn>,
    #[serde(default)]
    answers: Option<Vec<String>>,
    #[serde(default)]
    expected_answers: Option<Vec<String>>,
}

/// `PUT .../questions/{question_id}/rubric`.
async fn save_rubric(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id, question_id)): Path<(String, String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let edit: RubricEditIn = match parse_body(&body) {
        Ok(edit) => edit,
        Err(response) => return response,
    };
    let course = opened.clone();
    let by = actor(&caller);
    let saved = run(move || {
        // The assignment must exist before anything else is said about the edit.
        assignments::source(&course.course, &assignment_id)?;
        if edit.answers.is_some() {
            return Err(AssignmentError::Conflict(
                "Accepted answers are edited on the Answers & rubric page, before submissions \
                 are added."
                    .into(),
            ));
        }
        let change = RubricChange {
            version: edit.version,
            rubric: edit.rubric.into_iter().map(Into::into).collect(),
            expected_rubric: edit.expected_rubric.into_iter().map(Into::into).collect(),
            expected_answers: edit.expected_answers,
        };
        answer_key::edit_rubric(
            &course.course,
            &assignment_id,
            &question_id,
            &change,
            by.as_deref(),
        )
    })
    .await;
    match saved {
        Ok(result) => {
            if result.changed {
                opened.changed();
            }
            Json(result).into_response()
        }
        Err(e) => failed(e),
    }
}

#[derive(Deserialize)]
struct NewVersionIn {
    label: String,
    #[serde(default)]
    copy_from: Option<String>,
}

/// `POST .../versions {label, copy_from?}`: the new version's outline.
async fn add_version(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let request: NewVersionIn = match parse_body(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    if request.label.chars().count() > 20 {
        return validation(vec![serde_json::json!({
            "type": "string_too_long", "loc": ["body", "label"],
            "msg": "String should have at most 20 characters",
            "input": request.label, "ctx": { "max_length": 20 },
        })]);
    }
    let course = opened.clone();
    let made = run(move || {
        answer_key::create_version(
            &course.course,
            &assignment_id,
            &request.label,
            request.copy_from.as_deref(),
        )
    })
    .await;
    match made {
        Ok(outline) => {
            opened.changed();
            (StatusCode::CREATED, Json(outline)).into_response()
        }
        Err(e) => failed(e),
    }
}

/// `DELETE .../versions/{version}`: the first version's outline. Only an
/// instructor may do it, because it erases that version's questions, answers,
/// rubric, template and boxes for good.
async fn remove_version(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id, version)): Path<(String, String, String)>,
) -> Response {
    if let Err(refusal) = caller.require_instructor("Only instructors can remove a version.") {
        return refusal;
    }
    let course = opened.clone();
    match run(move || answer_key::delete_version(&course.course, &assignment_id, &version)).await {
        Ok(outline) => {
            opened.changed();
            Json(outline).into_response()
        }
        Err(e) => failed(e),
    }
}
