//! The assignment editor's drafts under `/courses/{id}/api/drafts`
//!: read an answer key being written, apply the question
//! editor's changes to it, and balance its points to a total. Nothing is
//! stored. Only instructors write answer keys, so only they may use these. Rules live in `gradercraft_core::assignments` and
//! `gradercraft_core::qa::points_balance`; these routes only translate HTTP.

use crate::assignment_routes::{failed, fields};
use crate::course_routes::{CourseCaller, KEY_FORBIDDEN, OpenCourse};
use crate::server_routes::detail;
use crate::template_routes::{assignment_pdf_response, template_failed, work};
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::Bytes,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use gradercraft_core::assignment_pdf;
use gradercraft_core::assignments::{self, AssignmentError};
use gradercraft_core::qa::points_balance::{BalanceMode, QuestionPoints, balance_points};
use gradercraft_core::qa::{DocumentEdit, Points, QuestionEdit, normalize_points};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn routes() -> Router<crate::AppState> {
    Router::new()
        .route("/api/drafts/preview", post(preview))
        .route("/api/drafts/edit", post(edit))
        .route("/api/drafts/balance-points", post(balance))
        .route("/api/drafts/layout", post(layout))
        .route("/api/drafts/pdf", post(pdf))
}

/// The contract's `AssignmentPDFInput`: an answer key being written, the
/// version to print (the first when left out) and the style to print with.
#[derive(Deserialize)]
struct PdfInput {
    qa_markdown: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    style_id: Option<String>,
}

/// The draft printed: its key is checked first (422, with where when
/// known), then rendered.
async fn print_draft(
    opened: Arc<OpenCourse>,
    body: &[u8],
) -> Result<gradercraft_core::pdf::generate::GeneratedAssignment, Response> {
    let input: PdfInput = serde_json::from_slice(body).map_err(unreadable)?;
    work(move || {
        let document = assignments::preview_qa(&input.qa_markdown)?.document;
        assignment_pdf::render(
            &opened.course,
            &document,
            input.version.as_deref(),
            input.style_id.as_deref(),
        )
    })
    .await
    .map_err(template_failed)
}

/// `POST /api/drafts/pdf`: the draft as a PDF to look at.
async fn pdf(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    match print_draft(opened, &body).await {
        Ok(generated) => assignment_pdf_response(generated.pdf),
        Err(response) => response,
    }
}

/// `POST /api/drafts/layout`: where the header and each question sit on the
/// draft's PDF, to edit them in place.
async fn layout(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    match print_draft(opened, &body).await {
        Ok(generated) => Json(assignment_pdf::assignment_layout(&generated)).into_response(),
        Err(response) => response,
    }
}

/// Parsing and editing a long answer key is CPU work: keep it off the async
/// threads.
async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AssignmentError> + Send + 'static,
) -> Result<T, AssignmentError> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(_) => Err(AssignmentError::Invalid(
            "This answer key could not be read.".into(),
        )),
    }
}

/// `POST /api/drafts/preview {"qa_markdown"}`: the answer key as the editor
/// shows it, or why it cannot be used (422, with where when known).
async fn preview(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let source = match fields(&body, &["qa_markdown"]) {
        Ok(mut found) => found.remove(0),
        Err(response) => return response,
    };
    match off_thread(move || {
        Ok(assignments::preview_qa(&source)?.with_missing_pictures(&opened.course))
    })
    .await
    {
        Ok(preview) => Json(preview).into_response(),
        Err(e) => failed(e),
    }
}

/// The contract's `VisualEditInput`.
#[derive(Deserialize)]
struct VisualEditInput {
    qa_markdown: String,
    edits: Vec<QuestionEdit>,
    #[serde(default)]
    metadata: Option<DocumentEdit>,
}

/// A body that does not match its model, as one 422 issue:
/// `serde` stops at the first wrong field.
pub(crate) fn unreadable(error: serde_json::Error) -> Response {
    validation(vec![json!({
        "type": "value_error", "loc": ["body"], "msg": error.to_string(),
    })])
}

/// `POST /api/drafts/edit`: the question editor's changes applied to the
/// answer key. A draft that does not read yet still comes back (200) with
/// `validation_error`; only edits that cannot be applied are refused.
async fn edit(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let input: VisualEditInput = match serde_json::from_slice(&body) {
        Ok(input) => input,
        Err(e) => return unreadable(e),
    };
    let result = off_thread(move || {
        let mut result =
            assignments::edit_draft(&input.qa_markdown, &input.edits, input.metadata.as_ref())?;
        result.preview = result
            .preview
            .map(|preview| preview.with_missing_pictures(&opened.course));
        Ok(result)
    })
    .await;
    match result {
        Ok(result) => Json(result).into_response(),
        Err(e) => failed(e),
    }
}

/// The contract's `BalancedQuestion`.
#[derive(Serialize)]
struct BalancedQuestion {
    points: Points,
    parts: Vec<Points>,
}

/// One request-model issue in the shape the web app reads.
fn issue(kind: &str, loc: Value, msg: String, input: &Value, ctx: Option<Value>) -> Value {
    let mut issue = json!({ "type": kind, "loc": loc, "msg": msg, "input": input });
    if let Some(ctx) = ctx {
        issue["ctx"] = ctx;
    }
    issue
}

/// A number at `loc` within its bounds, or the issue to
/// report. `minimum` is inclusive unless `exclusive`.
fn number(
    value: Option<&Value>,
    loc: Value,
    minimum: f64,
    exclusive: bool,
    maximum: Option<f64>,
    problems: &mut Vec<Value>,
) -> f64 {
    let Some(value) = value else {
        problems.push(issue(
            "missing",
            loc,
            "Field required".into(),
            &Value::Null,
            None,
        ));
        return 0.0;
    };
    let Some(number) = value.as_f64().filter(|_| !value.is_boolean()) else {
        problems.push(issue(
            "float_type",
            loc,
            "Input should be a valid number".into(),
            value,
            None,
        ));
        return 0.0;
    };
    let shown = gradercraft_core::qa::format_points(minimum);
    if exclusive && number <= minimum {
        problems.push(issue(
            "greater_than",
            loc,
            format!("Input should be greater than {shown}"),
            value,
            Some(json!({ "gt": minimum })),
        ));
    } else if !exclusive && number < minimum {
        problems.push(issue(
            "greater_than_equal",
            loc,
            format!("Input should be greater than or equal to {shown}"),
            value,
            Some(json!({ "ge": minimum })),
        ));
    } else if let Some(maximum) = maximum.filter(|max| number > *max) {
        problems.push(issue(
            "less_than_equal",
            loc,
            format!(
                "Input should be less than or equal to {}",
                gradercraft_core::qa::format_points(maximum)
            ),
            value,
            Some(json!({ "le": maximum })),
        ));
    }
    number
}

/// A list at `loc` of at most `most` items, or the issue.
fn list<'a>(
    value: Option<&'a Value>,
    loc: Value,
    required: bool,
    most: usize,
    problems: &mut Vec<Value>,
) -> &'a [Value] {
    match value {
        None if !required => &[],
        None => {
            problems.push(issue(
                "missing",
                loc,
                "Field required".into(),
                &Value::Null,
                None,
            ));
            &[]
        }
        Some(Value::Array(items)) if items.len() > most => {
            problems.push(issue(
                "too_long",
                loc,
                format!(
                    "List should have at most {most} items after validation, not {}",
                    items.len()
                ),
                &Value::Array(items.clone()),
                Some(json!({ "field_type": "List", "max_length": most, "actual_length": items.len() })),
            ));
            &[]
        }
        Some(Value::Array(items)) => items,
        Some(other) => {
            problems.push(issue(
                "list_type",
                loc,
                "Input should be a valid list".into(),
                other,
                None,
            ));
            &[]
        }
    }
}

/// The contract's `BalancePointsInput`, checked: at most 500 questions of at most 200 parts, points zero or
/// more, a target above 0 and at most 100,000.
fn balance_input(body: &[u8]) -> Result<(Vec<QuestionPoints>, f64, BalanceMode), Response> {
    let body: Value = serde_json::from_slice(body).map_err(|_| {
        validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })?;
    let mut problems = Vec::new();
    let target = number(
        body.get("target"),
        json!(["body", "target"]),
        0.0,
        true,
        Some(100_000.0),
        &mut problems,
    );
    let mode = match body.get("mode") {
        None => BalanceMode::Proportional,
        Some(value) => match value.as_str() {
            Some("proportional") => BalanceMode::Proportional,
            Some("even") => BalanceMode::Even,
            _ => {
                problems.push(issue(
                    "literal_error",
                    json!(["body", "mode"]),
                    "Input should be 'proportional' or 'even'".into(),
                    value,
                    Some(json!({ "expected": "'proportional' or 'even'" })),
                ));
                BalanceMode::Proportional
            }
        },
    };
    let items = list(
        body.get("questions"),
        json!(["body", "questions"]),
        true,
        500,
        &mut problems,
    );
    let mut questions = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let at = |rest: &[Value]| {
            let mut loc = vec![json!("body"), json!("questions"), json!(index)];
            loc.extend_from_slice(rest);
            Value::Array(loc)
        };
        if !item.is_object() {
            problems.push(issue(
                "model_attributes_type",
                at(&[]),
                "Input should be a valid dictionary or object to extract fields from".into(),
                item,
                None,
            ));
            continue;
        }
        let points = number(
            item.get("points"),
            at(&[json!("points")]),
            0.0,
            false,
            None,
            &mut problems,
        );
        let raw_parts = list(
            item.get("parts"),
            at(&[json!("parts")]),
            false,
            200,
            &mut problems,
        );
        let parts = raw_parts
            .iter()
            .enumerate()
            .map(|(part, value)| {
                number(
                    Some(value),
                    at(&[json!("parts"), json!(part)]),
                    0.0,
                    false,
                    None,
                    &mut problems,
                )
            })
            .collect();
        let pinned = match item.get("pinned") {
            None => false,
            Some(Value::Bool(pinned)) => *pinned,
            Some(other) => {
                problems.push(issue(
                    "bool_type",
                    at(&[json!("pinned")]),
                    "Input should be a valid boolean".into(),
                    other,
                    None,
                ));
                false
            }
        };
        questions.push(QuestionPoints {
            points,
            parts,
            pinned,
        });
    }
    if problems.is_empty() {
        Ok((questions, target, mode))
    } else {
        Err(validation(problems))
    }
}

/// `POST /api/drafts/balance-points`: new points that add up to the target.
/// The editor applies them as edits, so they can be undone like
/// any other change.
async fn balance(Extension(caller): Extension<CourseCaller>, body: Bytes) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let (questions, target, mode) = match balance_input(&body) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let balanced = match balance_points(&questions, target, mode) {
        Ok(balanced) => balanced,
        Err(e) => return detail(StatusCode::UNPROCESSABLE_ENTITY, &e.0),
    };
    let mut result = Vec::with_capacity(balanced.len());
    for question in balanced {
        let points = normalize_points(question.points, "points");
        let parts: Result<Vec<Points>, String> = question
            .parts
            .iter()
            .map(|part| normalize_points(*part, "points"))
            .collect();
        match (points, parts) {
            (Ok(points), Ok(parts)) => result.push(BalancedQuestion { points, parts }),
            // A pinned question kept points that are not whole or half.
            (Err(message), _) | (_, Err(message)) => {
                return detail(StatusCode::UNPROCESSABLE_ENTITY, &message);
            }
        }
    }
    Json(json!({ "questions": result })).into_response()
}
