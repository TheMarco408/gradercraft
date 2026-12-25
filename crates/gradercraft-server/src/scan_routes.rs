//! Scan intake under `/courses/{id}/api/assignments/{assignment_id}/scans`
//! and the feedback job list. Rules live in
//! `gradercraft_core::scans`; these routes only translate HTTP.

use crate::answer_key_routes::parse_body;
use crate::course_routes::{CourseCaller, OpenCourse, blocking, course_error};
use crate::server_routes::detail;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{Path, Query},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::course::{Course, CourseError};
use gradercraft_core::scan_setup::{self, ScanSetupError, ScanSetupUpdate};
use gradercraft_core::scans::jobs::ScanJob;
use gradercraft_core::scans::{self, PageSize, ScanError, ScanUpload, moves, split};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::AsyncReadExt;

const BASE: &str = "/api/assignments/{assignment_id}/scans";
const LATE_FORBIDDEN: &str = "Only instructors can mark a submission late.";
const ANOTHER_FORBIDDEN: &str = "Only instructors can add a second submission for a student.";

pub fn routes() -> Router<crate::AppState> {
    Router::new()
        .route(BASE, get(list).post(upload))
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}",
            axum::routing::delete(remove_forever),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/pdf",
            get(pdf),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/pages/{page_number}",
            get(page),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/remove",
            post(remove),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/restore",
            post(restore),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/analyze",
            post(analyze),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/groups",
            axum::routing::put(review),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/process",
            post(process),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/arrange",
            post(arrange),
        )
        .route(
            "/api/assignments/{assignment_id}/scans/{batch_id}/arrange/undo",
            post(undo_arrange),
        )
        .route("/api/jobs", get(jobs))
        .route(
            "/api/assignments/{assignment_id}/scan-setup",
            get(scan_setup).patch(patch_scan_setup),
        )
}

/// A scan error in the shape the web app reads.
pub(crate) fn failed(e: ScanError) -> Response {
    let status = match &e {
        ScanError::NotFound(_) => StatusCode::NOT_FOUND,
        ScanError::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
        ScanError::TooLarge(_) => StatusCode::PAYLOAD_TOO_LARGE,
        ScanError::Conflict(_) => StatusCode::CONFLICT,
        ScanError::Failed(_) => StatusCode::INTERNAL_SERVER_ERROR,
        ScanError::Course(_) => return failed_course(e),
    };
    detail(status, &e.to_string())
}

fn failed_course(e: ScanError) -> Response {
    match e {
        ScanError::Course(e) => course_error(e),
        other => detail(StatusCode::INTERNAL_SERVER_ERROR, &other.to_string()),
    }
}

/// Run scan work off the async threads.
pub(crate) async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ScanError> + Send + 'static,
) -> Result<T, ScanError> {
    match blocking(move || Ok(work())).await {
        Ok(inner) => inner,
        Err(e) => Err(ScanError::Course(e)),
    }
}

fn issue(kind: &str, loc: &[&str], message: &str) -> Value {
    json!({ "type": kind, "loc": loc, "msg": message })
}

/// A required `expected_revision`: in the query, or in a JSON body.
fn revision_from(value: Option<&Value>, place: &str) -> Result<i64, Response> {
    match value {
        None => Err(validation(vec![issue(
            "missing",
            &[place, "expected_revision"],
            "Field required",
        )])),
        Some(value) => value.as_i64().ok_or_else(|| {
            validation(vec![issue(
                "int_type",
                &[place, "expected_revision"],
                "Input should be a valid integer",
            )])
        }),
    }
}

async fn list(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    match run(move || scans::list(&opened.course, &assignment_id)).await {
        Ok(batches) => Json(scans::list_json(&batches)).into_response(),
        Err(e) => failed(e),
    }
}

/// `POST .../scans?filename=...`: the body is the PDF itself
/// (`application/pdf`), not a form. It is written to disk as it arrives, so
/// a 250 MB scan never sits in memory; nothing limits the body but
/// [`scans::MAX_SCAN_BYTES`].
///
/// Without more, the PDF is a class scan, to be split. It is one student's
/// whole paper when `student_id` says whose, or with `whole_paper=true` (the
/// paper is then read to say whose) or `late=true`. Only instructors may mark
/// a paper late, or add one with `allow_duplicate=true` for a student who
/// already has a submission.
async fn upload(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    let mut problems = Vec::new();
    let mut length = |name: &str, min: usize, max: usize| -> Option<String> {
        let value = query.get(name)?;
        let chars = value.chars().count();
        if chars < min {
            problems.push(issue(
                "string_too_short",
                &["query", name],
                "String should have at least 1 character",
            ));
        } else if chars > max {
            problems.push(issue(
                "string_too_long",
                &["query", name],
                &format!("String should have at most {max} characters"),
            ));
        }
        Some(value.clone())
    };
    let filename = length("filename", 1, 255);
    let student_id = length("student_id", 1, 64);
    let version = length("assignment_version", 0, 20).filter(|version| !version.is_empty());
    let mut flag = |name: &str| match query.get(name).map(String::as_str) {
        None | Some("false") => false,
        Some("true") => true,
        Some(_) => {
            problems.push(issue(
                "bool_parsing",
                &["query", name],
                "Input should be a valid boolean",
            ));
            false
        }
    };
    let whole_paper = flag("whole_paper");
    let marks = split::PaperMarks {
        late: flag("late"),
        additional: flag("allow_duplicate"),
    };
    if filename.is_none() {
        problems.insert(
            0,
            issue("missing", &["query", "filename"], "Field required"),
        );
    }
    if !problems.is_empty() {
        return validation(problems);
    }
    let filename = filename.unwrap_or_default();
    // Refused before the body is read, so nothing is kept of it.
    if marks.late
        && let Err(refusal) = caller.require_instructor(LATE_FORBIDDEN)
    {
        return refusal;
    }
    if marks.additional
        && let Err(refusal) = caller.require_instructor(ANOTHER_FORBIDDEN)
    {
        return refusal;
    }

    let course = opened.clone();
    let id = assignment_id.clone();
    if let Err(e) = run(move || scans::get_assignment(&course.course, &id)).await {
        return failed(e);
    }
    let name = filename
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_string();
    if !name.to_lowercase().ends_with(".pdf") {
        return detail(StatusCode::UNPROCESSABLE_ENTITY, "Choose a PDF file.");
    }
    // The body goes to a writer thread, a chunk at a time.
    let (sender, mut receiver) = tokio::sync::mpsc::channel::<Bytes>(8);
    let course = opened.clone();
    let writer = tokio::task::spawn_blocking(move || -> Result<ScanUpload, ScanError> {
        let mut received = ScanUpload::new(&course.course)?;
        while let Some(chunk) = receiver.blocking_recv() {
            received.write(&chunk)?;
        }
        Ok(received)
    });
    let mut stream = body.into_data_stream();
    let mut broken = false;
    while let Some(chunk) = futures_util::StreamExt::next(&mut stream).await {
        match chunk {
            // A closed channel means the writer stopped (too large): its
            // result says why.
            Ok(chunk) => {
                if sender.send(chunk).await.is_err() {
                    break;
                }
            }
            Err(_) => {
                broken = true;
                break;
            }
        }
    }
    drop(sender);
    let received = match writer.await {
        Ok(Ok(received)) => received,
        Ok(Err(e)) => return failed(e),
        Err(_) => {
            return failed(ScanError::Course(CourseError::Corrupt(
                "The server stopped this work.".into(),
            )));
        }
    };
    if broken {
        return detail(StatusCode::BAD_REQUEST, "The upload was interrupted.");
    }
    let course = opened.clone();
    // A late paper is one student's, never a class scan to split.
    let one_paper = whole_paper || marks.late || student_id.is_some();
    let accepted = run(move || {
        if !one_paper {
            return scans::accept(&course.course, &assignment_id, received, &name);
        }
        let whose = student_id
            .as_deref()
            .map_or(split::Whose::Unknown, split::Whose::Chosen);
        split::accept_paper(
            &course.course,
            &assignment_id,
            received,
            &name,
            whose,
            version.as_deref(),
            marks,
        )
        .map(|(batch, job)| (batch, Some(job)))
    })
    .await;
    started(&opened, accepted, StatusCode::OK)
}

/// Answer with a changed batch, and start the job it waits for.
fn started(
    opened: &Arc<OpenCourse>,
    done: Result<(scans::ScanBatch, Option<ScanJob>), ScanError>,
    status: StatusCode,
) -> Response {
    match done {
        Ok((batch, job)) => {
            opened.changed();
            if let Some(job) = job {
                opened.start(job);
            }
            (status, Json(batch.to_json())).into_response()
        }
        Err(e) => failed(e),
    }
}

/// Read the request, change one batch and start its job.
async fn change_and_start<R: DeserializeOwned + Send + 'static>(
    opened: Arc<OpenCourse>,
    (assignment_id, batch_id): (String, String),
    body: &[u8],
    status: StatusCode,
    action: impl FnOnce(
        &Course,
        &str,
        &str,
        &R,
    ) -> Result<(scans::ScanBatch, Option<ScanJob>), ScanError>
    + Send
    + 'static,
) -> Response {
    let request: R = match parse_body(body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let course = opened.clone();
    let done = run(move || action(&course.course, &assignment_id, &batch_id, &request)).await;
    started(&opened, done, status)
}

type BatchPath = Path<(String, String, String)>;

/// `POST .../analyze`: separate the scan into papers.
async fn analyze(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id)): BatchPath,
    body: Bytes,
) -> Response {
    let place = (assignment_id, batch_id);
    change_and_start(opened, place, &body, StatusCode::ACCEPTED, |c, a, b, r| {
        split::analyze(c, a, b, r).map(|(batch, job)| (batch, Some(job)))
    })
    .await
}

/// `PUT .../groups`: save how the teacher grouped the pages.
async fn review(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id)): BatchPath,
    body: Bytes,
) -> Response {
    let place = (assignment_id, batch_id);
    change_and_start(opened, place, &body, StatusCode::OK, |c, a, b, r| {
        split::review(c, a, b, r).map(|batch| (batch, None))
    })
    .await
}

/// `POST .../process`: make the submissions of a reviewed split.
async fn process(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id)): BatchPath,
    body: Bytes,
) -> Response {
    let place = (assignment_id, batch_id);
    change_and_start(opened, place, &body, StatusCode::ACCEPTED, |c, a, b, r| {
        split::process(c, a, b, r).map(|(batch, job)| (batch, Some(job)))
    })
    .await
}

/// `POST .../arrange`: move pages between papers already made.
async fn arrange(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id)): BatchPath,
    body: Bytes,
) -> Response {
    let place = (assignment_id, batch_id);
    change_and_start(opened, place, &body, StatusCode::OK, |c, a, b, r| {
        moves::arrange(c, a, b, r).map(|(batch, job)| (batch, Some(job)))
    })
    .await
}

/// `POST .../arrange/undo`: put the last page move back.
async fn undo_arrange(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id)): BatchPath,
    body: Bytes,
) -> Response {
    let revision = match body_revision(&body) {
        Ok(revision) => revision,
        Err(response) => return response,
    };
    let course = opened.clone();
    let done = run(move || moves::undo(&course.course, &assignment_id, &batch_id, revision)).await;
    let done = done.map(|(batch, job)| (batch, Some(job)));
    started(&opened, done, StatusCode::OK)
}

/// `GET .../scans/{batch_id}/pdf`: the original, shown in the browser.
async fn pdf(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id)): Path<(String, String, String)>,
) -> Response {
    let found = run(move || scans::original(&opened.course, &assignment_id, &batch_id)).await;
    let (batch, path) = match found {
        Ok(found) => found,
        Err(e) => return failed(e),
    };
    let file = match tokio::fs::File::open(&path).await {
        Ok(file) => file,
        Err(_) => return detail(StatusCode::NOT_FOUND, "Scan not found."),
    };
    let length = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let stream = futures_util::stream::unfold(file, |mut file| async move {
        let mut buffer = vec![0u8; 256 * 1024];
        match file.read(&mut buffer).await {
            Ok(0) | Err(_) => None,
            Ok(read) => {
                buffer.truncate(read);
                Some((Ok::<_, std::io::Error>(Bytes::from(buffer)), file))
            }
        }
    });
    let mut response = Response::new(Body::from_stream(stream));
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    if let Ok(value) = HeaderValue::from_str(&inline_disposition(&batch.filename)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// `Content-Disposition: inline` with the file's name. A name with other than
/// plain characters is sent percent-encoded.
pub(crate) fn inline_disposition(filename: &str) -> String {
    if filename.is_ascii() && !filename.contains(['"', '\\']) {
        return format!("inline; filename=\"{filename}\"");
    }
    let mut quoted = String::new();
    for byte in filename.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~/".contains(&byte) {
            quoted.push(byte as char);
        } else {
            quoted.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("inline; filename*=utf-8''{quoted}")
}

/// `GET .../pages/{page_number}?size=small|large`: a PNG of the page.
async fn page(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id, page_number)): Path<(String, String, String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Ok(page_number) = page_number.parse::<i64>() else {
        return validation(vec![issue(
            "int_parsing",
            &["path", "page_number"],
            "Input should be a valid integer, unable to parse string as an integer",
        )]);
    };
    let size = match query.get("size").map(String::as_str) {
        None | Some("small") => PageSize::Small,
        Some("large") => PageSize::Large,
        Some(_) => {
            return validation(vec![issue(
                "enum",
                &["query", "size"],
                "Input should be 'small' or 'large'",
            )]);
        }
    };
    let made =
        run(move || scans::page_png(&opened.course, &assignment_id, &batch_id, page_number, size))
            .await;
    match made {
        Ok(png) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "private, max-age=86400"),
            ],
            png,
        )
            .into_response(),
        Err(e) => failed(e),
    }
}

/// The JSON body `{"expected_revision": n}`.
fn body_revision(body: &[u8]) -> Result<i64, Response> {
    let value: Value = serde_json::from_slice(body).map_err(|_| {
        validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })?;
    revision_from(value.get("expected_revision"), "body")
}

async fn remove(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id)): Path<(String, String, String)>,
    body: Bytes,
) -> Response {
    change(opened, assignment_id, batch_id, &body, scans::remove).await
}

async fn restore(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id, batch_id)): Path<(String, String, String)>,
    body: Bytes,
) -> Response {
    change(opened, assignment_id, batch_id, &body, scans::restore).await
}

/// Run a change to one batch that answers with the batch.
async fn change(
    opened: Arc<OpenCourse>,
    assignment_id: String,
    batch_id: String,
    body: &[u8],
    action: fn(
        &gradercraft_core::course::Course,
        &str,
        &str,
        i64,
    ) -> Result<scans::ScanBatch, ScanError>,
) -> Response {
    let revision = match body_revision(body) {
        Ok(revision) => revision,
        Err(response) => return response,
    };
    let course = opened.clone();
    match run(move || action(&course.course, &assignment_id, &batch_id, revision)).await {
        Ok(batch) => {
            opened.changed();
            Json(batch.to_json()).into_response()
        }
        Err(e) => failed(e),
    }
}

/// `DELETE .../scans/{batch_id}?expected_revision=n`: erase the scan with
/// every submission and grade made from it. Only an instructor may, because
/// nothing can bring them back.
async fn remove_forever(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id, batch_id)): Path<(String, String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(refusal) = caller.require_instructor("Only instructors can delete a scan.") {
        return refusal;
    }
    let revision = match query.get("expected_revision") {
        None => revision_from(None, "query"),
        Some(text) => text.parse::<i64>().map_err(|_| {
            validation(vec![issue(
                "int_parsing",
                &["query", "expected_revision"],
                "Input should be a valid integer, unable to parse string as an integer",
            )])
        }),
    };
    let revision = match revision {
        Ok(revision) => revision,
        Err(response) => return response,
    };
    let course = opened.clone();
    match run(move || scans::delete(&course.course, &assignment_id, &batch_id, revision)).await {
        Ok(()) => {
            opened.changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => failed(e),
    }
}

/// `GET /api/jobs`: every feedback PDF job.
async fn jobs(Extension(opened): Extension<Arc<OpenCourse>>) -> Response {
    match blocking(move || gradercraft_core::feedback_jobs::jobs(&opened.course)).await {
        Ok(found) => Json(found).into_response(),
        Err(e) => course_error(e),
    }
}

const SPLIT_FORBIDDEN: &str = "Only instructors can change how this assignment's scans split.";

fn setup_failed(e: ScanSetupError) -> Response {
    match e {
        ScanSetupError::NotFound => detail(StatusCode::NOT_FOUND, "Assignment not found."),
        ScanSetupError::Invalid(message) => detail(StatusCode::UNPROCESSABLE_ENTITY, &message),
        ScanSetupError::Course(e) => course_error(e),
        ScanSetupError::Other(message) => detail(StatusCode::INTERNAL_SERVER_ERROR, &message),
    }
}

/// `GET .../scan-setup`: how this assignment's scans split.
async fn scan_setup(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    match blocking(move || Ok(scan_setup::scan_setup(&opened.course, &assignment_id))).await {
        Ok(Ok(setup)) => Json(setup).into_response(),
        Ok(Err(e)) => setup_failed(e),
        Err(e) => course_error(e),
    }
}

/// `PATCH .../scan-setup`: only the fields given change; `check_splits:
/// null` follows the course again.
async fn patch_scan_setup(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(SPLIT_FORBIDDEN) {
        return refusal;
    }
    let update = match setup_update(&body) {
        Ok(update) => update,
        Err(response) => return response,
    };
    let course = opened.clone();
    let done = blocking(move || {
        Ok(scan_setup::set_scan_setup(
            &course.course,
            &assignment_id,
            &update,
        ))
    })
    .await;
    match done {
        Ok(Ok(setup)) => {
            opened.changed();
            Json(setup).into_response()
        }
        Ok(Err(e)) => setup_failed(e),
        Err(e) => course_error(e),
    }
}

/// The body of a scan-setup change, checked as its request model was.
fn setup_update(body: &[u8]) -> Result<ScanSetupUpdate, Response> {
    let bad = |kind: &str, loc: Vec<Value>, message: &str, input: &Value| {
        validation(vec![json!({
            "type": kind, "loc": loc, "msg": message, "input": input,
        })])
    };
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return Err(validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })]));
    };
    let Value::Object(object) = &value else {
        return Err(bad(
            "model_attributes_type",
            vec![json!("body")],
            "Input should be a valid dictionary or object to extract fields from",
            &value,
        ));
    };
    let mut update = ScanSetupUpdate::default();
    if let Some(given) = object.get("split_automatically") {
        update.split_automatically = Some(match given {
            Value::Null => None,
            Value::Bool(flag) => Some(*flag),
            other => {
                return Err(bad(
                    "bool_type",
                    vec![json!("body"), json!("split_automatically")],
                    "Input should be a valid boolean",
                    other,
                ));
            }
        });
    }
    if let Some(given) = object.get("check_splits") {
        update.check_splits = Some(match given {
            Value::Null => None,
            Value::String(text) if matches!(text.as_str(), "always" | "skip_when_clean") => {
                Some(text.clone())
            }
            other => {
                return Err(bad(
                    "literal_error",
                    vec![json!("body"), json!("check_splits")],
                    "Input should be 'always' or 'skip_when_clean'",
                    other,
                ));
            }
        });
    }
    if let Some(given) = object.get("pages_per_student") {
        update.pages_per_student = Some(match given {
            Value::Null => None,
            Value::Object(map) => {
                let mut counts = std::collections::BTreeMap::new();
                for (version, count) in map {
                    let place = vec![json!("body"), json!("pages_per_student"), json!(version)];
                    counts.insert(
                        version.clone(),
                        match count {
                            Value::Null => None,
                            other => Some(other.as_i64().ok_or_else(|| {
                                bad("int_type", place, "Input should be a valid integer", other)
                            })?),
                        },
                    );
                }
                Some(counts)
            }
            other => {
                return Err(bad(
                    "dict_type",
                    vec![json!("body"), json!("pages_per_student")],
                    "Input should be a valid dictionary",
                    other,
                ));
            }
        });
    }
    Ok(update)
}
