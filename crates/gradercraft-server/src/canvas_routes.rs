//! Canvas under `/courses/{id}/api`: grades as a gradebook file, the
//! connection and sending grades, and importing submissions. Rules live in
//! `gradercraft_core::canvas`; these routes only translate HTTP and run the
//! slow work in the background.
//!
//! Only instructors may use these, and only the person at the computer the
//! server runs on can change the connection. The token is in a request once
//! and never in an answer.

use crate::AppState;
use crate::answer_key_routes::parse_body;
use crate::course_routes::{CourseCaller, OpenCourse, blocking};
use crate::server_routes::detail;
use crate::session::Caller;
use crate::submission_routes::{failed, run};
use crate::template_routes::upload;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::StatusCode,
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::access::may_configure_computer;
use gradercraft_core::assignments;
use gradercraft_core::canvas::client::CanvasError;
use gradercraft_core::canvas::download::MAX_DOWNLOAD_BYTES;
use gradercraft_core::canvas::gradebook::{self, GradebookError};
use gradercraft_core::canvas::grades::{self, GradeStatus};
use gradercraft_core::canvas::import::{self, ImportJob};
use gradercraft_core::canvas::posts::{CanvasTarget, Posts, Sent};
use gradercraft_core::canvas::send::{self, Destination, JobStatus, PostJob, SendOptions, held};
use gradercraft_core::canvas::setup::CanvasSetup;
use gradercraft_core::course::CourseError;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const INSTRUCTORS_ONLY: &str = "Only instructors can use Canvas.";
const BUSY: &str = "Another Canvas task is running. Wait for it to finish first.";
/// The largest gradebook export read, in bytes.
const MAX_GRADEBOOK_BYTES: usize = 20 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    let one = |rest: &str| format!("/api/assignments/{{assignment_id}}/canvas/{rest}");
    Router::new()
        .route("/api/canvas", get(status).put(connect).delete(disconnect))
        .route("/api/canvas/courses", get(courses))
        .route(
            "/api/canvas/courses/{course_id}/assignments",
            get(canvas_assignments),
        )
        .route(&one("grades"), get(preview))
        .route(
            &one("gradebook/columns"),
            post(columns).layer(DefaultBodyLimit::disable()),
        )
        .route(
            &one("gradebook"),
            post(fill).layer(DefaultBodyLimit::disable()),
        )
        .route(&one("post"), get(post_job).post(start_post))
        .route(&one("post/cancel"), post(cancel_post))
        .route(
            &one("import"),
            get(import_job)
                .post(start_import)
                .delete(dismiss_import)
                .layer(DefaultBodyLimit::disable()),
        )
        .route_layer(from_fn(instructors))
}

async fn instructors(
    Extension(course): Extension<CourseCaller>,
    request: Request,
    next: Next,
) -> Response {
    match course.require_instructor(INSTRUCTORS_ONLY) {
        Ok(()) => next.run(request).await,
        Err(refusal) => refusal,
    }
}

// ----- A course's Canvas work -----

struct Sending {
    job: Arc<Mutex<PostJob>>,
    cancelled: Arc<AtomicBool>,
}

/// What a course is sending to Canvas and importing from it, one at a time,
/// and how the last of each ended, by assignment.
#[derive(Default)]
pub struct CanvasWork {
    posts: Mutex<HashMap<String, Sending>>,
    imports: Mutex<HashMap<String, Arc<Mutex<ImportJob>>>>,
    /// Held from checking that nothing runs until the new job is listed.
    starting: Mutex<()>,
}

impl CanvasWork {
    fn busy(&self) -> bool {
        held(&self.posts)
            .values()
            .any(|sending| held(&sending.job).status.active())
            || held(&self.imports)
                .values()
                .any(|job| held(job).status.active())
    }
}

/// Run `work`, called `what` for the person, in the background, unless the
/// course is closing; closing it waits for the work to end.
fn background(
    opened: Arc<OpenCourse>,
    what: &'static str,
    work: impl FnOnce(&Arc<OpenCourse>) + Send + 'static,
) {
    let doing = opened.activities.begin(what);
    tokio::task::spawn_blocking(move || {
        let _doing = doing;
        let _working = held(&opened.canvas_working);
        work(&opened);
        opened.changed();
    });
}

// ----- Answers -----

fn canvas_failed(e: CanvasError) -> Response {
    let status = match e {
        CanvasError::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
        CanvasError::Refused(_) => StatusCode::CONFLICT,
    };
    detail(status, &e.to_string())
}

/// Ask Canvas or the password store off the async threads.
async fn canvas<T: Send + 'static>(
    state: &AppState,
    work: impl FnOnce(&CanvasSetup) -> Result<T, CanvasError> + Send + 'static,
) -> Result<T, Response> {
    let state = state.clone();
    match tokio::task::spawn_blocking(move || work(&state.inner.canvas)).await {
        Ok(done) => done.map_err(canvas_failed),
        Err(_) => Err(detail(
            StatusCode::SERVICE_UNAVAILABLE,
            "The server stopped this work.",
        )),
    }
}

fn answer<T: Serialize>(done: Result<T, Response>) -> Response {
    done.map_or_else(|refusal| refusal, |value| Json(value).into_response())
}

fn gradebook_failed(e: GradebookError) -> Response {
    detail(StatusCode::UNPROCESSABLE_ENTITY, &e.0)
}

type Asked = Query<HashMap<String, String>>;

fn issue(kind: &str, name: &str, message: &str) -> Response {
    validation(vec![json!({
        "type": kind, "loc": ["query", name], "msg": message,
    })])
}

/// `?partial=`: papers with ungraded questions count those as 0.
fn partial(query: &HashMap<String, String>) -> Result<bool, Response> {
    match query.get("partial").map(|v| v.to_lowercase()).as_deref() {
        None | Some("false" | "0") => Ok(false),
        Some("true" | "1") => Ok(true),
        Some(_) => Err(issue(
            "bool_parsing",
            "partial",
            "Input should be a valid boolean",
        )),
    }
}

fn number(query: &HashMap<String, String>, name: &str) -> Result<Option<i64>, Response> {
    query
        .get(name)
        .map(|value| {
            value.parse().map_err(|_| {
                issue(
                    "int_parsing",
                    name,
                    "Input should be a valid integer, unable to parse string as an integer",
                )
            })
        })
        .transpose()
}

// ----- The connection -----

/// Refuse anyone but the person at this computer.
fn at_this_computer(caller: &Caller, what: &str) -> Result<(), Response> {
    if may_configure_computer(&caller.facts) {
        Ok(())
    } else {
        Err(detail(
            StatusCode::FORBIDDEN,
            &format!("{what} from the computer GraderCraft runs on."),
        ))
    }
}

async fn status(State(state): State<AppState>, Extension(caller): Extension<Caller>) -> Response {
    let can_configure = may_configure_computer(&caller.facts);
    answer(canvas(&state, move |setup| Ok(setup.status(can_configure))).await)
}

#[derive(Deserialize)]
struct Connect {
    base_url: String,
    token: String,
}

async fn connect(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = at_this_computer(&caller, "Connect to Canvas") {
        return refusal;
    }
    // A parser's message could repeat the token, so it is not passed on.
    let Ok(asked) = serde_json::from_slice::<Connect>(&body) else {
        return validation(vec![json!({
            "type": "value_error", "loc": ["body"],
            "msg": "Send the Canvas address and an access token.",
        })]);
    };
    for (name, value, most) in [
        ("base_url", &asked.base_url, 300),
        ("token", &asked.token, 500),
    ] {
        if !(1..=most).contains(&value.chars().count()) {
            return validation(vec![json!({
                "type": "value_error", "loc": ["body", name],
                "msg": format!("String should have 1 to {most} characters"),
            })]);
        }
    }
    let connected = canvas(&state, move |setup| {
        let account = setup.connect(&asked.base_url, &asked.token)?;
        Ok(json!({ "status": setup.status(true), "account": account }))
    });
    answer(connected.await)
}

async fn disconnect(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if let Err(refusal) = at_this_computer(&caller, "Disconnect Canvas") {
        return refusal;
    }
    match canvas(&state, CanvasSetup::disconnect).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(refusal) => refusal,
    }
}

async fn courses(State(state): State<AppState>) -> Response {
    answer(canvas(&state, |setup| setup.ask(|client| client.courses())).await)
}

async fn canvas_assignments(
    State(state): State<AppState>,
    Path((_, course_id)): Path<(String, String)>,
) -> Response {
    let Ok(course_id) = course_id.parse::<i64>() else {
        return validation(vec![json!({
            "type": "int_parsing", "loc": ["path", "course_id"],
            "msg": "Input should be a valid integer, unable to parse string as an integer",
        })]);
    };
    let found = canvas(&state, move |setup| {
        setup.ask(|client| client.assignments(course_id))
    });
    answer(found.await)
}

// ----- Grades, and the gradebook file -----

/// The contract's `CanvasGradeRow`.
#[derive(Serialize)]
struct GradeRow {
    submission_id: i64,
    student_id: String,
    student_name: String,
    total: f64,
    raw_total: f64,
    possible: f64,
    status: GradeStatus,
    reason: String,
    held_back: usize,
    sent: Sent,
}

async fn preview(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Asked,
) -> Response {
    let asked = partial(&query).and_then(|partial| {
        Ok((
            partial,
            number(&query, "course_id")?,
            number(&query, "canvas_assignment_id")?,
        ))
    });
    let (partial, course_id, canvas_assignment) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return refusal,
    };
    let found = run(&opened, move |course| {
        let grades = grades::grades(course, &assignment_id, partial)?;
        let earlier = match (course_id, canvas_assignment) {
            (Some(course_id), Some(canvas_assignment)) => Posts::load(
                course,
                &assignment_id,
                &CanvasTarget {
                    host: state.inner.canvas.host(),
                    course_id,
                    assignment_id: canvas_assignment,
                },
            )?,
            _ => Posts::default(),
        };
        Ok(grades
            .into_iter()
            .map(|grade| GradeRow {
                sent: earlier.state(&grade),
                submission_id: grade.submission_id,
                student_id: grade.student_id,
                student_name: grade.student_name,
                total: grade.total,
                raw_total: grade.total,
                possible: grade.possible,
                status: grade.status,
                reason: grade.reason,
                held_back: grade.held_back,
            })
            .collect::<Vec<_>>())
    })
    .await;
    let rows = match found {
        Ok(rows) => rows,
        Err(e) => return failed(e),
    };
    let ready: Vec<&GradeRow> = rows
        .iter()
        .filter(|row| row.status == GradeStatus::Ready)
        .collect();
    let sent = |state: Sent| ready.iter().filter(|row| row.sent == state).count();
    Json(json!({
        "ready": ready.len(),
        // This version has no score curves.
        "curved": false,
        "held_back": ready.iter().map(|row| row.held_back).sum::<usize>(),
        // Papers kept from Canvas because the AI or an assistant gave a
        // score nobody confirmed; the send confirmation names them.
        "ai_unconfirmed": rows
            .iter()
            .filter(|row| row.status == GradeStatus::AiUnconfirmed)
            .count(),
        "already_sent": sent(Sent::Same),
        "changed_since_sent": sent(Sent::Changed),
        "grades": rows,
    }))
    .into_response()
}

/// The gradebook export in the body.
async fn csv(body: Body) -> Result<String, Response> {
    let bytes = upload(
        body,
        MAX_GRADEBOOK_BYTES,
        "This file is larger than a gradebook export can be.",
    )
    .await?;
    String::from_utf8(bytes).map_err(|_| {
        detail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Save the gradebook as a UTF-8 CSV file.",
        )
    })
}

async fn columns(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Body,
) -> Response {
    let text = match csv(body).await {
        Ok(text) => text,
        Err(refusal) => return refusal,
    };
    let found = run(&opened, move |course| {
        assignments::source(course, &assignment_id)?;
        Ok(gradebook::columns(&text))
    });
    match found.await {
        Ok(found) => answer(found.map_err(gradebook_failed)),
        Err(e) => failed(e),
    }
}

async fn fill(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Asked,
    body: Body,
) -> Response {
    let partial = match partial(&query) {
        Ok(partial) => partial,
        Err(refusal) => return refusal,
    };
    let column = match query.get("column") {
        None => return issue("missing", "column", "Field required"),
        Some(column) if !(1..=300).contains(&column.chars().count()) => {
            return issue(
                "value_error",
                "column",
                "String should have 1 to 300 characters",
            );
        }
        Some(column) => column.clone(),
    };
    let text = match csv(body).await {
        Ok(text) => text,
        Err(refusal) => return refusal,
    };
    let filled = run(&opened, move |course| {
        let grades = grades::grades(course, &assignment_id, partial)?;
        Ok(gradebook::fill(&text, &grades, &column))
    });
    match filled.await {
        Ok(filled) => answer(filled.map_err(gradebook_failed)),
        Err(e) => failed(e),
    }
}

// ----- Sending -----

/// The contract's `CanvasPostInput`.
#[derive(Deserialize)]
struct PostInput {
    course_id: i64,
    assignment_id: i64,
    #[serde(default)]
    partial: bool,
    #[serde(default)]
    attach_feedback: bool,
    /// The person saw what leaves this computer, and where it goes.
    #[serde(default)]
    confirm_send: bool,
    #[serde(default)]
    grades_only: bool,
    #[serde(default)]
    resend_unchanged: bool,
}

async fn post_job(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    let posts = held(&opened.canvas.posts);
    let job = posts
        .get(&assignment_id)
        .map(|sending| held(&sending.job).clone());
    Json(job).into_response()
}

async fn start_post(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let asked: PostInput = match parse_body(&body) {
        Ok(asked) => asked,
        Err(refusal) => return refusal,
    };
    if !asked.confirm_send {
        return detail(
            StatusCode::CONFLICT,
            "Confirm sending these grades to Canvas first.",
        );
    }
    let id = assignment_id.clone();
    let planned = run(&opened, move |course| {
        grades::grades(course, &id, asked.partial)
    });
    let planned = match planned.await {
        Ok(planned) => planned,
        Err(e) => return failed(e),
    };
    if !planned.iter().any(|grade| grade.ready()) {
        return detail(
            StatusCode::CONFLICT,
            "No grade is ready to send. Finish grading, or allow partial grades.",
        );
    }
    let connection = match canvas(&state, CanvasSetup::connection).await {
        Ok(connection) => connection,
        Err(refusal) => return refusal,
    };
    let job = Arc::new(Mutex::new(PostJob::default()));
    let cancelled = Arc::new(AtomicBool::new(false));
    {
        let _starting = held(&opened.canvas.starting);
        if opened.canvas.busy() {
            return detail(StatusCode::CONFLICT, BUSY);
        }
        held(&opened.canvas.posts).insert(
            assignment_id.clone(),
            Sending {
                job: job.clone(),
                cancelled: cancelled.clone(),
            },
        );
    }
    let begun = held(&job).clone();
    background(opened, "Grades are being sent to Canvas", move |opened| {
        let stopped = || cancelled.load(Ordering::SeqCst) || opened.is_closing();
        // Stopped during a pause: nothing is sent after it.
        let pause = |time: Duration| {
            let until = Instant::now() + time;
            while !stopped() {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return true;
                }
                std::thread::sleep(left.min(Duration::from_millis(200)));
            }
            false
        };
        let target = CanvasTarget {
            host: connection.host().to_string(),
            course_id: asked.course_id,
            assignment_id: asked.assignment_id,
        };
        send::send(
            &opened.course,
            &assignment_id,
            Destination {
                client: &state.inner.canvas.client(&connection, &pause),
                target: &target,
            },
            &planned,
            SendOptions {
                attach_feedback: asked.attach_feedback,
                grades_only: asked.grades_only,
                resend_unchanged: asked.resend_unchanged,
            },
            &job,
            &stopped,
        );
    });
    Json(begun).into_response()
}

async fn cancel_post(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> StatusCode {
    if let Some(sending) = held(&opened.canvas.posts).get(&assignment_id) {
        let mut job = held(&sending.job);
        if job.status.active() {
            sending.cancelled.store(true, Ordering::SeqCst);
            job.status = JobStatus::Cancelling;
        }
    }
    StatusCode::NO_CONTENT
}

// ----- Importing -----

async fn import_job(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    let imports = held(&opened.canvas.imports);
    let job = imports.get(&assignment_id).map(|job| held(job).clone());
    Json(job).into_response()
}

/// An import being uploaded: taken off the list again unless it got to run.
struct Receiving {
    opened: Arc<OpenCourse>,
    assignment_id: String,
    running: bool,
}

impl Drop for Receiving {
    fn drop(&mut self) {
        if !self.running {
            held(&self.opened.canvas.imports).remove(&self.assignment_id);
        }
    }
}

/// `POST .../canvas/import?assignment_version=`: the body is the zip. It is
/// written to disk as it arrives and deleted after the import.
async fn start_import(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Asked,
    body: Body,
) -> Response {
    let version = query
        .get("assignment_version")
        .filter(|version| !version.is_empty())
        .cloned();
    if version.as_ref().is_some_and(|v| v.chars().count() > 20) {
        return issue(
            "string_too_long",
            "assignment_version",
            "String should have at most 20 characters",
        );
    }
    let (id, named) = (assignment_id.clone(), version.clone());
    let checked = run(&opened, move |course| {
        import::check(course, &id, named.as_deref())
    });
    if let Err(e) = checked.await {
        return failed(e);
    }
    let job = Arc::new(Mutex::new(ImportJob::default()));
    {
        let _starting = held(&opened.canvas.starting);
        if opened.canvas.busy() {
            return detail(StatusCode::CONFLICT, BUSY);
        }
        held(&opened.canvas.imports).insert(assignment_id.clone(), job.clone());
    }
    let mut receiving = Receiving {
        opened: opened.clone(),
        assignment_id: assignment_id.clone(),
        running: false,
    };
    let zip = match receive(&opened, body).await {
        Ok(zip) => zip,
        Err(refusal) => return refusal,
    };
    receiving.running = true;
    let begun = held(&job).clone();
    background(
        opened,
        "Submissions are being imported from Canvas",
        move |opened| {
            import::import(
                &opened.course,
                &assignment_id,
                version.as_deref(),
                zip.path(),
                &job,
                &|| opened.is_closing(),
                &|work| {
                    opened.start(work);
                    opened.changed();
                },
            );
        },
    );
    Json(begun).into_response()
}

/// The zip in a file of its own, on the course's drive, where there is room
/// for its papers too. It goes when this is dropped.
async fn receive(
    opened: &Arc<OpenCourse>,
    body: Body,
) -> Result<tempfile::NamedTempFile, Response> {
    let failed = |why: String| {
        detail(
            StatusCode::SERVICE_UNAVAILABLE,
            &format!("The download could not be kept: {why}. Check that there is free space."),
        )
    };
    let folder = opened.course.root().join(".gradercraft");
    let made = blocking(move || {
        tempfile::Builder::new()
            .prefix(".canvas-")
            .suffix(".zip")
            .tempfile_in(folder)
            .map_err(|e| CourseError::Corrupt(e.to_string()))
    });
    let zip = made.await.map_err(|e| failed(e.to_string()))?;
    let file = zip.reopen().map_err(|e| failed(e.to_string()))?;
    let mut file = tokio::fs::File::from_std(file);
    let mut stream = body.into_data_stream();
    let mut size = 0;
    while let Some(chunk) = futures_util::StreamExt::next(&mut stream).await {
        let chunk =
            chunk.map_err(|_| detail(StatusCode::BAD_REQUEST, "The upload was interrupted."))?;
        size += chunk.len() as u64;
        if size > MAX_DOWNLOAD_BYTES {
            return Err(detail(
                StatusCode::PAYLOAD_TOO_LARGE,
                "This download is larger than 2 GB.",
            ));
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| failed(e.to_string()))?;
    }
    file.flush().await.map_err(|e| failed(e.to_string()))?;
    Ok(zip)
}

async fn dismiss_import(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    let mut imports = held(&opened.canvas.imports);
    if imports
        .get(&assignment_id)
        .is_some_and(|job| held(job).status.active())
    {
        return detail(StatusCode::CONFLICT, "Wait for the import to finish.");
    }
    imports.remove(&assignment_id);
    StatusCode::NO_CONTENT.into_response()
}
