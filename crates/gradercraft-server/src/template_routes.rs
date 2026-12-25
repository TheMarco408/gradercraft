//! An assignment's PDFs and template under `/courses/{id}/api`:
//! its printed PDF, the template the questions are drawn on (read, replaced,
//! generated, or an assignment made from the teacher's own PDF or from a
//! folder's answer key), question pictures and formula sheets. Rules live in
//! `gradercraft_core::{assignment_pdf, template, question_images,
//! formula_sheets}`; these routes only translate HTTP.
//!
//! The two `drafts` routes that print an answer key still being written are
//! in `draft_routes`; they share the helpers here.

use crate::assignment_routes::failed;
use crate::course_routes::{
    CREATE_FORBIDDEN, CourseCaller, KEY_FORBIDDEN, OpenCourse, course_error,
};
use crate::folder_routes::folder_file_request;
use crate::server_routes::detail;
use crate::session::Caller;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{Path, Query},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::answer_areas;
use gradercraft_core::assignment_pdf::TemplateError;
use gradercraft_core::folder_intake::{create_from_key, typed_folder};
use gradercraft_core::formula_sheets::{self, FORMULA_SHEET_TOO_LARGE, MAX_FORMULA_SHEET_BYTES};
use gradercraft_core::outline::AssignmentOutline;
use gradercraft_core::question_images::{self, MAX_IMAGE_BYTES};
use gradercraft_core::template::{self, MAX_TEMPLATE_BYTES};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

pub fn routes() -> Router<crate::AppState> {
    Router::new()
        .route("/api/assignments/from-template", post(from_template))
        .route("/api/assignments/from-folder-key", post(from_folder_key))
        .route("/api/assignments/{assignment_id}/pdf", get(assignment_pdf))
        .route("/api/assignments/{assignment_id}/blank-pdf", get(blank_pdf))
        .route(
            "/api/assignments/{assignment_id}/template",
            get(get_template).put(put_template),
        )
        .route(
            "/api/assignments/{assignment_id}/template/generate",
            post(generate),
        )
        .route("/api/question-images", post(question_image))
        .route("/api/formula-sheets", post(formula_sheet))
}

/// A template error in the shape the web app reads.
pub(crate) fn template_failed(e: TemplateError) -> Response {
    match e {
        TemplateError::Invalid(message) => detail(StatusCode::UNPROCESSABLE_ENTITY, &message),
        TemplateError::NotFound(message) => detail(StatusCode::NOT_FOUND, &message),
        TemplateError::Conflict(message) => detail(StatusCode::CONFLICT, &message),
        TemplateError::Internal(message) => detail(StatusCode::INTERNAL_SERVER_ERROR, &message),
        TemplateError::Assignment(e) => failed(e),
        TemplateError::Course(e) => course_error(e),
    }
}

/// Run PDF work off the async threads: it lays out pages and reads files.
pub(crate) async fn work<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, TemplateError> + Send + 'static,
) -> Result<T, TemplateError> {
    tokio::task::spawn_blocking(job).await.unwrap_or_else(|e| {
        Err(TemplateError::Internal(format!(
            "The server stopped this work: {e}"
        )))
    })
}

/// A PDF to show in the browser, named `name`.
pub(crate) fn pdf_response(content: Vec<u8>, disposition: String) -> Response {
    let mut response = content.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// The printed assignment: `inline; filename="assignment.pdf"`, never cached.
pub(crate) fn assignment_pdf_response(content: Vec<u8>) -> Response {
    let mut response = pdf_response(content, "inline; filename=\"assignment.pdf\"".into());
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// `inline` with the file name as Starlette's `FileResponse` writes it: quoted
/// when plain, else percent-encoded as UTF-8.
fn inline_filename(name: &str) -> String {
    let mut quoted = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~/".contains(&byte) {
            quoted.push(byte as char);
        } else {
            quoted.push_str(&format!("%{byte:02X}"));
        }
    }
    if quoted == name {
        format!("inline; filename=\"{name}\"")
    } else {
        format!("inline; filename*=utf-8''{quoted}")
    }
}

/// One query value, checked (`min`/`max` are lengths in characters). A problem is added to `problems`.
fn text_query(
    query: &HashMap<String, String>,
    name: &str,
    required: bool,
    length: (usize, usize),
    problems: &mut Vec<Value>,
) -> Option<String> {
    let Some(value) = query.get(name) else {
        if required {
            problems.push(json!({
                "type": "missing", "loc": ["query", name], "msg": "Field required", "input": null,
            }));
        }
        return None;
    };
    let count = value.chars().count();
    if count < length.0 {
        problems.push(json!({
            "type": "string_too_short", "loc": ["query", name],
            "msg": format!(
                "String should have at least {} character{}",
                length.0,
                if length.0 == 1 { "" } else { "s" }
            ),
            "input": value, "ctx": { "min_length": length.0 },
        }));
    } else if count > length.1 {
        problems.push(json!({
            "type": "string_too_long", "loc": ["query", name],
            "msg": format!("String should have at most {} characters", length.1),
            "input": value, "ctx": { "max_length": length.1 },
        }));
    }
    Some(value.clone())
}

/// An uploaded body of at most `limit` bytes, or the 413 saying so.
pub(crate) async fn upload(body: Body, limit: usize, too_large: &str) -> Result<Vec<u8>, Response> {
    match to_bytes(body, limit).await {
        Ok(bytes) => Ok(bytes.to_vec()),
        Err(_) => Err(detail(StatusCode::PAYLOAD_TOO_LARGE, too_large)),
    }
}

const NO_LENGTH: (usize, usize) = (0, usize::MAX);

/// `GET .../pdf?version=`: the assignment as students get it, in the style
/// it was last generated with.
async fn assignment_pdf(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let version = query.get("version").cloned();
    let made =
        work(move || template::assignment_pdf(&opened.course, &assignment_id, version.as_deref()))
            .await;
    match made {
        Ok(pdf) => assignment_pdf_response(pdf),
        Err(e) => template_failed(e),
    }
}

/// `GET .../blank-pdf?version=`: the PDF students write on, exactly as Download
/// folder saves it: the template, or one made from the answer key.
async fn blank_pdf(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let version = query.get("version").cloned();
    let found = work(move || {
        template::blank_assignment(&opened.course, &assignment_id, version.as_deref())
    })
    .await;
    match found {
        Ok(pdf) => assignment_pdf_response(pdf),
        Err(e) => template_failed(e),
    }
}

/// `GET .../template?version=`: the version's template PDF.
async fn get_template(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let version = query.get("version").cloned();
    let found =
        work(move || template::template_file(&opened.course, &assignment_id, version.as_deref()))
            .await;
    match found {
        Ok((pdf, name)) => pdf_response(pdf, inline_filename(&name)),
        Err(e) => template_failed(e),
    }
}

/// `PUT .../template?filename=&version=`: replace the version's template with
/// the PDF in the body, keeping the boxes that still fit.
async fn put_template(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let mut problems = Vec::new();
    let filename = text_query(&query, "filename", true, (1, 255), &mut problems);
    let (Some(filename), true) = (filename, problems.is_empty()) else {
        return validation(problems);
    };
    let version = query.get("version").cloned();
    let checked = {
        let (opened, id, version, filename) = (
            opened.clone(),
            assignment_id.clone(),
            version.clone(),
            filename.clone(),
        );
        work(move || {
            template::check_replaceable(&opened.course, &id, version.as_deref(), &filename)
        })
        .await
    };
    if let Err(e) = checked {
        return template_failed(e);
    }
    let bytes = match upload(body, MAX_TEMPLATE_BYTES, "Templates can be at most 50 MB.").await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let course = opened.clone();
    let replaced = work(move || {
        template::replace_template(
            &course.course,
            &assignment_id,
            version.as_deref(),
            &filename,
            &bytes,
        )
        .map(|outline| read_labels(&course, &assignment_id, &outline.version).unwrap_or(outline))
    })
    .await;
    match replaced {
        Ok(outline) => {
            opened.changed();
            Json(outline).into_response()
        }
        Err(e) => template_failed(e),
    }
}

/// Start reading an uploaded PDF GraderCraft made by its printed labels: the
/// outline as it is meanwhile, or `None` when there is nothing to read. The
/// upload is done either way, so a failure here only leaves the teacher to
/// ask for the areas.
fn read_labels(
    opened: &Arc<OpenCourse>,
    assignment_id: &str,
    version: &str,
) -> Option<AssignmentOutline> {
    let (outline, job) =
        answer_areas::start_for_upload(&opened.course, assignment_id, version).ok()??;
    opened.start(job);
    Some(outline)
}

/// `POST .../template/generate?version=&style=`: make the template from the
/// answer key. `style` is a style's id, or empty for the standard look; left
/// out, the assignment keeps the style it was last generated with.
async fn generate(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let (version, style) = (query.get("version").cloned(), query.get("style").cloned());
    let course = opened.clone();
    let made = work(move || {
        template::generate_template(
            &course.course,
            &assignment_id,
            version.as_deref(),
            style.as_deref(),
        )
    })
    .await;
    match made {
        Ok(outline) => {
            opened.changed();
            Json(outline).into_response()
        }
        Err(e) => template_failed(e),
    }
}

/// `POST .../assignments/from-template?title=&filename=`: a new assignment
/// with no questions yet, drawn on the PDF in the body. Only an instructor may.
async fn from_template(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(who): Extension<CourseCaller>,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    if let Err(refusal) = who.require_instructor(CREATE_FORBIDDEN) {
        return refusal;
    }
    let mut problems = Vec::new();
    let title = text_query(&query, "title", true, (1, 200), &mut problems);
    let filename = text_query(&query, "filename", true, (1, 255), &mut problems);
    let (Some(title), Some(filename), true) = (title, filename, problems.is_empty()) else {
        return validation(problems);
    };
    let (title, name) = match template::checked_new_template(&title, &filename) {
        Ok(found) => found,
        Err(e) => return template_failed(e),
    };
    let bytes = match upload(body, MAX_TEMPLATE_BYTES, "Templates can be at most 50 MB.").await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let course = opened.clone();
    let made = work(move || {
        let made = template::create_from_template(&course.course, &title, &name, &bytes)?;
        read_labels(&course, &made.id, "");
        Ok(made)
    })
    .await;
    match made {
        Ok(assignment) => {
            opened.changed();
            (StatusCode::CREATED, Json(assignment)).into_response()
        }
        Err(e) => template_failed(e),
    }
}

/// `POST .../assignments/from-folder-key`: a new assignment from the answer key
/// `name` in the folder `path`, with the pictures it names. It reads this
/// computer's disk, so only the person at the computer may ask, and only as
/// an instructor.
async fn from_folder_key(
    Extension(caller): Extension<Caller>,
    Extension(who): Extension<CourseCaller>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = who.require_instructor(CREATE_FORBIDDEN) {
        return refusal;
    }
    let (path, name) = match folder_file_request(&caller, &body) {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let course = opened.clone();
    let made = work(move || {
        let folder = typed_folder(&path).map_err(|e| TemplateError::Invalid(e.to_string()))?;
        create_from_key(&course.course, &folder, &name)
    })
    .await;
    match made {
        Ok(made) => {
            opened.changed();
            (StatusCode::CREATED, Json(made)).into_response()
        }
        Err(e) => template_failed(e),
    }
}

/// `POST .../question-images?filename=`: keep a printable copy of the picture
/// in the body as a course asset and say where.
async fn question_image(
    Extension(caller): Extension<CourseCaller>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    // Graders may not change the answer key.
    if let Err(refusal) = caller.require_instructor("Only instructors can change answer keys.") {
        return refusal;
    }
    let mut problems = Vec::new();
    let filename = text_query(&query, "filename", true, NO_LENGTH, &mut problems);
    let (Some(filename), true) = (filename, problems.is_empty()) else {
        return validation(problems);
    };
    let bytes = match upload(body, MAX_IMAGE_BYTES, "A picture can be at most 10 MB.").await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let stored =
        work(move || question_images::add_question_image(&opened.course, &bytes, &filename)).await;
    match stored {
        Ok(image) => (StatusCode::CREATED, Json(image)).into_response(),
        Err(e) => template_failed(e),
    }
}

/// `POST .../formula-sheets?filename=`: keep the PDF in the body as a course
/// asset, to be printed at the end of an assignment, and say where.
async fn formula_sheet(
    Extension(caller): Extension<CourseCaller>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    // Graders may not change the answer key.
    if let Err(refusal) = caller.require_instructor("Only instructors can change answer keys.") {
        return refusal;
    }
    let mut problems = Vec::new();
    let filename = text_query(&query, "filename", true, NO_LENGTH, &mut problems);
    let (Some(filename), true) = (filename, problems.is_empty()) else {
        return validation(problems);
    };
    let bytes = match upload(body, MAX_FORMULA_SHEET_BYTES, FORMULA_SHEET_TOO_LARGE).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let stored =
        work(move || formula_sheets::add_formula_sheet(&opened.course, &bytes, &filename)).await;
    match stored {
        Ok(sheet) => (StatusCode::CREATED, Json(sheet)).into_response(),
        Err(e) => template_failed(e),
    }
}
