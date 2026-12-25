//! AI work on an assignment under `/courses/{id}/api`: reading handwritten
//! answers, drafting grades and rubrics, and approving a drafted grade. The
//! rules live in `gradercraft_core::ai_work`; these routes translate HTTP
//! and run the slow work in the background.

use crate::AppState;
use crate::answer_key_routes::parse_body;
use crate::course_routes::{CourseCaller, OpenCourse};
use crate::server_routes::detail;
use crate::submission_routes::{AnswerPath, actor, failed, number, run, save_checked, saved};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::ai_setup::AiSetup;
use gradercraft_core::ai_work::grades::{self, DraftJob, DraftPlan};
use gradercraft_core::ai_work::reading::{self, NO_ROUGH_READER, ReadJob};
use gradercraft_core::ai_work::rubric::{self, RubricDraftInput};
use gradercraft_core::ai_work::{WorkError, tag};
use gradercraft_core::canvas::send::{JobStatus, held};
use gradercraft_core::course::Course;
use gradercraft_core::submissions::{self, SubmissionError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const READING_ELSEWHERE: &str = "Answers are being read for another assignment. Wait for it to \
     finish or cancel it first.";
const DRAFTING_ELSEWHERE: &str = "The AI is drafting grades for another assignment. Wait for it \
     to finish or cancel it first.";
const DRAFTING_HERE: &str =
    "The AI is drafting grades for this assignment. Wait for it to finish or cancel it first.";
const READING_HERE: &str =
    "The answers of this assignment are being read. Wait for it to finish or cancel it first.";

pub fn routes() -> Router<AppState> {
    let one = |rest: &str| format!("/api/assignments/{{assignment_id}}/{rest}");
    Router::new()
        .route(
            &one("read-answers"),
            get(read_job).post(start_reading).delete(dismiss_reading),
        )
        .route(&one("read-answers/plan"), get(read_plan))
        .route(&one("read-answers/cancel"), post(cancel_reading))
        .route(
            &one("ai-drafts"),
            get(draft_job).post(start_drafts).delete(dismiss_drafts),
        )
        .route(&one("ai-drafts/plan"), get(draft_plan))
        .route(&one("ai-drafts/cancel"), post(cancel_drafts))
        .route(
            &one("questions/{question_id}/rubric/draft"),
            post(draft_rubric),
        )
        .route(
            &one("questions/{question_id}/rubric/draft/plan"),
            get(rubric_plan),
        )
        .route(
            &one("submissions/{submission_id}/answers/{question_id}/ai-review"),
            post(confirm_draft),
        )
}

// ----- A course's AI work -----

/// How a job says how far it is.
trait Progress: Clone + Serialize + Send + 'static {
    fn status(&mut self) -> &mut JobStatus;
}

impl Progress for ReadJob {
    fn status(&mut self) -> &mut JobStatus {
        &mut self.status
    }
}

impl Progress for DraftJob {
    fn status(&mut self) -> &mut JobStatus {
        &mut self.status
    }
}

struct Running<J> {
    job: Arc<Mutex<J>>,
    cancelled: Arc<AtomicBool>,
}

/// The last job of each assignment; one runs at a time.
struct Jobs<J>(Mutex<HashMap<String, Running<J>>>);

impl<J> Default for Jobs<J> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<J: Progress> Jobs<J> {
    fn last(&self, assignment_id: &str) -> Option<J> {
        held(&self.0)
            .get(assignment_id)
            .map(|running| held(&running.job).clone())
    }

    /// The assignment whose job runs now.
    fn active(&self) -> Option<String> {
        held(&self.0)
            .iter()
            .find(|(_, running)| held(&running.job).status().active())
            .map(|(id, _)| id.clone())
    }

    fn list(&self, assignment_id: &str, job: J) -> Running<J> {
        let job = Arc::new(Mutex::new(job));
        let cancelled = Arc::new(AtomicBool::new(false));
        let running = || Running {
            job: job.clone(),
            cancelled: cancelled.clone(),
        };
        held(&self.0).insert(assignment_id.to_string(), running());
        running()
    }

    fn cancel(&self, assignment_id: &str) {
        if let Some(running) = held(&self.0).get(assignment_id) {
            let mut job = held(&running.job);
            if job.status().active() {
                running.cancelled.store(true, Ordering::SeqCst);
                *job.status() = JobStatus::Cancelling;
            }
        }
    }

    /// Forget an ended job; `false` while it runs.
    fn dismiss(&self, assignment_id: &str) -> bool {
        let mut jobs = held(&self.0);
        let active = jobs
            .get(assignment_id)
            .is_some_and(|running| held(&running.job).status().active());
        if !active {
            jobs.remove(assignment_id);
        }
        !active
    }
}

/// What a course's AI is doing, and how the last of each ended.
#[derive(Default)]
pub struct AiWork {
    reading: Jobs<ReadJob>,
    drafting: Jobs<DraftJob>,
    /// Held from checking that nothing runs until the new job is listed.
    starting: Mutex<()>,
}

/// Run a job, called `what` for the person, in the background. Closing the course stops it and waits.
fn background<J: Progress>(
    state: AppState,
    opened: Arc<OpenCourse>,
    running: Running<J>,
    what: &'static str,
    work: impl FnOnce(&Course, &AiSetup, &Mutex<J>, &(dyn Fn() -> bool + Sync)) + Send + 'static,
) {
    /// A job that panicked must not look as if it ran for ever.
    struct Ended<J: Progress>(Arc<Mutex<J>>);
    impl<J: Progress> Drop for Ended<J> {
        fn drop(&mut self) {
            let mut job = held(&self.0);
            if job.status().active() {
                *job.status() = JobStatus::Failed;
            }
        }
    }
    let doing = opened.activities.begin(what);
    tokio::task::spawn_blocking(move || {
        let _doing = doing;
        let _working = held(&opened.ai_working);
        let ended = Ended(running.job.clone());
        let stopped = || running.cancelled.load(Ordering::SeqCst) || opened.is_closing();
        work(&opened.course, &state.inner.ai, &running.job, &stopped);
        drop(ended);
        opened.changed();
    });
}

// ----- Answers -----

fn work_failed(e: WorkError) -> Response {
    let status = match e {
        WorkError::Refused(_) => StatusCode::CONFLICT,
        WorkError::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
        WorkError::Service(_) => StatusCode::BAD_GATEWAY,
        WorkError::Course(e) => return failed(e),
    };
    detail(status, &e.to_string())
}

/// Run work that uses the AI setup without holding up other requests.
async fn with_ai<T: Send + 'static>(
    state: &AppState,
    opened: &Arc<OpenCourse>,
    work: impl FnOnce(&Course, &AiSetup) -> Result<T, WorkError> + Send + 'static,
) -> Result<T, Response> {
    let state = state.clone();
    let done = run(opened, move |course| Ok(work(course, &state.inner.ai)));
    done.await.map_err(failed)?.map_err(work_failed)
}

/// Only instructors send student work to a cloud service.
fn may_send(
    state: &AppState,
    caller: &CourseCaller,
) -> impl FnOnce() -> Result<(), Response> + Send + use<> {
    let instructor = caller.is_owner || caller.viewer.role == "instructor";
    let state = state.clone();
    move || match state.inner.ai.ready() {
        Ok(ai) if ai.cloud() && !instructor => Err(detail(
            StatusCode::FORBIDDEN,
            &format!("Only instructors can send student work to {}.", ai.label()),
        )),
        _ => Ok(()),
    }
}

async fn allowed(state: &AppState, caller: &CourseCaller) -> Result<(), Response> {
    let check = may_send(state, caller);
    tokio::task::spawn_blocking(check)
        .await
        .unwrap_or_else(|_| Err(StatusCode::INTERNAL_SERVER_ERROR.into_response()))
}

// ----- Reading -----

async fn read_job(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    Json(opened.ai_work.reading.last(&assignment_id)).into_response()
}

async fn read_plan(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    let plan = with_ai(&state, &opened, move |course, setup| {
        Ok(reading::plan(course, &assignment_id, setup)?)
    });
    match plan.await {
        Ok(plan) => Json(plan).into_response(),
        Err(refusal) => refusal,
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum AskedReader {
    Ai,
    Tesseract,
}

#[derive(Debug, Deserialize)]
struct ReadAnswersInput {
    #[serde(default = "ai")]
    reader: AskedReader,
    #[serde(default)]
    send_to_cloud: bool,
}

fn ai() -> AskedReader {
    AskedReader::Ai
}

async fn start_reading(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let asked: ReadAnswersInput = match parse_body(&body) {
        Ok(asked) => asked,
        Err(refusal) => return refusal,
    };
    if matches!(asked.reader, AskedReader::Tesseract) {
        return detail(StatusCode::CONFLICT, NO_ROUGH_READER);
    }
    if opened.ai_work.reading.active().as_deref() == Some(assignment_id.as_str()) {
        return Json(opened.ai_work.reading.last(&assignment_id)).into_response();
    }
    if let Err(refusal) = allowed(&state, &caller).await {
        return refusal;
    }
    let id = assignment_id.clone();
    let plan = with_ai(&state, &opened, move |course, setup| {
        setup.ready()?;
        Ok(reading::plan(course, &id, setup)?)
    });
    let plan = match plan.await {
        Ok(plan) => plan,
        Err(refusal) => return refusal,
    };
    if plan.unread == 0 {
        return detail(
            StatusCode::CONFLICT,
            "Every answer in this assignment already has text.",
        );
    }
    if plan.confirm.is_some() && !asked.send_to_cloud {
        return detail(
            StatusCode::CONFLICT,
            "Confirm sending the answers to the cloud AI before reading.",
        );
    }
    let running = {
        let work = &opened.ai_work;
        let _starting = held(&work.starting);
        match work.reading.active() {
            Some(id) if id == assignment_id => {
                return Json(work.reading.last(&assignment_id)).into_response();
            }
            Some(_) => return detail(StatusCode::CONFLICT, READING_ELSEWHERE),
            None => {}
        }
        match work.drafting.active() {
            Some(id) if id == assignment_id => {
                return detail(StatusCode::CONFLICT, DRAFTING_HERE);
            }
            Some(_) => return detail(StatusCode::CONFLICT, DRAFTING_ELSEWHERE),
            None => {}
        }
        let job = ReadJob {
            total: plan.unread,
            ..ReadJob::default()
        };
        work.reading.list(&assignment_id, job)
    };
    let begun = held(&running.job).clone();
    background(
        state,
        opened,
        running,
        "Handwritten answers are being read",
        move |course, setup, job, stopped| {
            reading::read_answers(course, &assignment_id, setup, job, stopped);
        },
    );
    Json(begun).into_response()
}

async fn cancel_reading(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> StatusCode {
    opened.ai_work.reading.cancel(&assignment_id);
    StatusCode::NO_CONTENT
}

async fn dismiss_reading(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    if opened.ai_work.reading.dismiss(&assignment_id) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        detail(StatusCode::CONFLICT, "Cancel reading before dismissing it.")
    }
}

// ----- Drafting grades -----

async fn draft_job(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    Json(opened.ai_work.drafting.last(&assignment_id)).into_response()
}

async fn planned_drafts(
    state: &AppState,
    opened: &Arc<OpenCourse>,
    caller: &CourseCaller,
    assignment_id: &str,
) -> Result<(DraftJob, DraftPlan), Response> {
    allowed(state, caller).await?;
    let id = assignment_id.to_string();
    with_ai(state, opened, move |course, setup| {
        grades::plan(course, &id, setup)
    })
    .await
}

async fn draft_plan(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    match planned_drafts(&state, &opened, &caller, &assignment_id).await {
        Ok((_, plan)) => Json(plan).into_response(),
        Err(refusal) => refusal,
    }
}

async fn start_drafts(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    if opened.ai_work.drafting.active().as_deref() == Some(assignment_id.as_str()) {
        return Json(opened.ai_work.drafting.last(&assignment_id)).into_response();
    }
    let job = match planned_drafts(&state, &opened, &caller, &assignment_id).await {
        Ok((job, _)) => job,
        Err(refusal) => return refusal,
    };
    let running = {
        let work = &opened.ai_work;
        let _starting = held(&work.starting);
        match work.drafting.active() {
            Some(id) if id == assignment_id => {
                return Json(work.drafting.last(&assignment_id)).into_response();
            }
            Some(_) => return detail(StatusCode::CONFLICT, DRAFTING_ELSEWHERE),
            None => {}
        }
        match work.reading.active() {
            Some(id) if id == assignment_id => return detail(StatusCode::CONFLICT, READING_HERE),
            Some(_) => return detail(StatusCode::CONFLICT, READING_ELSEWHERE),
            None => {}
        }
        work.drafting.list(&assignment_id, job)
    };
    let begun = held(&running.job).clone();
    background(
        state,
        opened,
        running,
        "The AI is drafting grades",
        move |course, setup, job, stopped| {
            grades::draft_grades(course, &assignment_id, setup, job, stopped);
        },
    );
    Json(begun).into_response()
}

async fn cancel_drafts(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> StatusCode {
    opened.ai_work.drafting.cancel(&assignment_id);
    StatusCode::NO_CONTENT
}

async fn dismiss_drafts(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    if opened.ai_work.drafting.dismiss(&assignment_id) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        detail(StatusCode::CONFLICT, "Cancel the AI before dismissing it.")
    }
}

// ----- A rubric -----

type QuestionPath = Path<(String, String, String)>;

#[derive(Debug, Deserialize)]
struct OfVersion {
    version: Option<String>,
}

async fn rubric_plan(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id, question_id)): QuestionPath,
    Query(asked): Query<OfVersion>,
) -> Response {
    if let Err(refusal) = allowed(&state, &caller).await {
        return refusal;
    }
    let plan = with_ai(&state, &opened, move |course, setup| {
        let version = asked.version.as_deref();
        rubric::plan(course, &assignment_id, &question_id, version, setup)
    });
    match plan.await {
        Ok(plan) => Json(plan).into_response(),
        Err(refusal) => refusal,
    }
}

async fn draft_rubric(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id, question_id)): QuestionPath,
    body: Bytes,
) -> Response {
    /// Set when the request ends, also when the browser gave up on it.
    struct Left(Arc<AtomicBool>);
    impl Drop for Left {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let input: RubricDraftInput = match parse_body(&body) {
        Ok(input) => input,
        Err(refusal) => return refusal,
    };
    if let Err(refusal) = allowed(&state, &caller).await {
        return refusal;
    }
    let left = Left(Arc::default());
    let (gone, course_open) = (left.0.clone(), opened.clone());
    let drafted = with_ai(&state, &opened, move |course, setup| {
        let stopped = || gone.load(Ordering::SeqCst) || course_open.is_closing();
        rubric::draft(
            course,
            &assignment_id,
            &question_id,
            &input,
            setup,
            &stopped,
        )
    })
    .await;
    // Reading the answers may have changed some.
    opened.changed();
    match drafted {
        Ok(draft) => Json(draft).into_response(),
        Err(refusal) => refusal,
    }
}

// ----- Approving a drafted grade -----

#[derive(Debug, Deserialize)]
struct AiReview {
    expected_revision: String,
    expected_context_revision: String,
}

async fn confirm_draft(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper, question)): AnswerPath,
    body: Bytes,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(refusal) => return refusal,
    };
    let review: AiReview = match parse_body(&body) {
        Ok(review) => review,
        Err(refusal) => return refusal,
    };
    let done = run(&opened, move |course| {
        let current = submissions::answer(course, &assignment, paper, &question)?;
        let edit = tag::approval(
            &current,
            review.expected_revision,
            review.expected_context_revision,
        )
        .ok_or_else(|| {
            SubmissionError::Conflict("This grade has no AI draft to confirm.".into())
        })?;
        let by = actor(&caller);
        save_checked(course, &caller, by, (&assignment, paper, &question), &edit)
    });
    saved(&opened, done.await)
}
