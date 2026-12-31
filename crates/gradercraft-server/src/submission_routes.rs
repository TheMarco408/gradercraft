//! Student papers under `/courses/{id}/api`: reading and grading them, whose
//! they are, taking one off, regrade and change requests, and their feedback
//! PDFs. Rules live
//! in `gradercraft_core::{submissions, feedback_jobs, scans::removal}`;
//! these routes only translate HTTP.

use crate::answer_key_routes::parse_body;
use crate::course_routes::{CourseCaller, OpenCourse, blocking, course_error};
use crate::scan_routes::{failed as scan_failed, inline_disposition, run as run_scan};
use crate::server_routes::detail;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{Path, RawQuery},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use gradercraft_core::assignments;
use gradercraft_core::course::Course;
use gradercraft_core::feedback_jobs;
use gradercraft_core::identity;
use gradercraft_core::scans::{ScanError, removal};
use gradercraft_core::submissions::{
    self, GradeEdit, GradeSaveResult, PaperBoxesUpdate, RegradeDecision, SubmissionError,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tokio::io::AsyncReadExt;

const PAPER: &str = "/api/assignments/{assignment_id}/submissions/{submission_id}";
const REMOVAL_FORBIDDEN: &str = "Only instructors can remove or restore submissions.";

pub fn routes() -> Router<crate::AppState> {
    let paper = |rest: &str| format!("{PAPER}{rest}");
    Router::new()
        .route("/api/assignments/{assignment_id}/submissions", get(list))
        .route(
            "/api/assignments/{assignment_id}/submissions/match",
            post(match_roster),
        )
        .route(&paper("/questions"), get(questions))
        .route(&paper("/answers"), get(answers))
        .route(&paper("/answers/{question_id}"), get(answer).put(grade))
        .route(
            &paper("/answers/{question_id}/regrade-requests"),
            post(record_regrade),
        )
        .route(
            "/api/assignments/{assignment_id}/needs-look",
            get(needs_look),
        )
        .route(
            "/api/assignments/{assignment_id}/hand-back-check",
            get(hand_back_check),
        )
        .route(
            "/api/assignments/{assignment_id}/regrade-requests",
            get(regrades),
        )
        .route(
            "/api/assignments/{assignment_id}/regrade-requests/{request_id}/resolve",
            post(resolve_regrade),
        )
        .route(
            "/api/assignments/{assignment_id}/regrade-requests/{request_id}/deny",
            post(deny_regrade),
        )
        .route(
            "/api/assignments/{assignment_id}/change-requests",
            get(changes),
        )
        .route(
            "/api/assignments/{assignment_id}/change-requests/{request_id}/{decision}",
            post(decide_change),
        )
        .route(
            "/api/assignments/{assignment_id}/student-suggestions",
            get(student_suggestions),
        )
        .route(
            "/api/assignments/{assignment_id}/student-suggestions/{suggestion_id}/{decision}",
            post(decide_student),
        )
        .route(&paper("/document"), get(document))
        .route(&paper("/pdf"), get(pdf))
        .route(&paper("/student"), put(set_student))
        .route(&paper("/late"), put(set_late))
        .route(&paper("/student-suggestions"), post(suggest_student))
        .route(&paper("/boxes"), get(paper_boxes).put(save_paper_boxes))
        .route(&paper("/places"), get(paper_places))
        .route(&paper("/removal"), get(removal_info))
        .route(&paper("/remove"), post(remove))
        .route(&paper("/feedback"), get(feedback))
        .route(
            "/api/assignments/{assignment_id}/removed-submissions",
            get(removed),
        )
        .route(
            "/api/assignments/{assignment_id}/removed-submissions/{submission_id}/restore",
            post(restore),
        )
        .route(
            "/api/assignments/{assignment_id}/feedback",
            get(feedback_archive),
        )
        .route(
            "/api/jobs/{assignment_id}/{submission_id}/retry",
            post(retry),
        )
}

pub(crate) fn failed(e: SubmissionError) -> Response {
    let status = match &e {
        SubmissionError::NotFound(_) => StatusCode::NOT_FOUND,
        SubmissionError::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
        SubmissionError::Conflict(_) => StatusCode::CONFLICT,
        SubmissionError::Failed(_) => StatusCode::INTERNAL_SERVER_ERROR,
        SubmissionError::Changed { message, current } => {
            let body = json!({ "detail": message, "current": current, "assigned_to": null });
            return (StatusCode::CONFLICT, Json(body)).into_response();
        }
        SubmissionError::Assigned(grader) => {
            let body = json!({ "detail": e.to_string(), "current": null, "assigned_to": grader });
            return (StatusCode::CONFLICT, Json(body)).into_response();
        }
        SubmissionError::Course(_) => {
            return match e {
                SubmissionError::Course(e) => course_error(e),
                other => detail(StatusCode::INTERNAL_SERVER_ERROR, &other.to_string()),
            };
        }
    };
    detail(status, &e.to_string())
}

/// Run work on the course off the async threads.
pub(crate) async fn run<T: Send + 'static>(
    opened: &Arc<OpenCourse>,
    work: impl FnOnce(&Course) -> Result<T, SubmissionError> + Send + 'static,
) -> Result<T, SubmissionError> {
    let opened = opened.clone();
    match blocking(move || Ok(work(&opened.course))).await {
        Ok(done) => done,
        Err(e) => Err(e.into()),
    }
}

fn shown<T: Serialize>(done: Result<T, SubmissionError>) -> Response {
    match done {
        Ok(value) => Json(value).into_response(),
        Err(e) => failed(e),
    }
}

/// Like [`shown`], for a change: the course's open pages are told.
pub(crate) fn saved<T: Serialize>(
    opened: &OpenCourse,
    done: Result<T, SubmissionError>,
) -> Response {
    if done.is_ok() {
        opened.changed();
    }
    shown(done)
}

/// A paper's number in the address.
pub(crate) fn number(text: &str) -> Result<i64, Response> {
    path_number("submission_id", text)
}

fn path_number(name: &str, text: &str) -> Result<i64, Response> {
    text.parse().map_err(|_| {
        validation(vec![json!({
            "type": "int_parsing", "loc": ["path", name],
            "msg": "Input should be a valid integer, unable to parse string as an integer",
            "input": text,
        })])
    })
}

/// Who a change is recorded as; the owner is the course's own name.
pub(crate) fn actor(caller: &CourseCaller) -> Option<String> {
    (!caller.is_owner).then(|| caller.viewer.login.clone())
}

fn known(course: &Course, assignment_id: &str) -> Result<(), SubmissionError> {
    assignments::source(course, assignment_id)?;
    Ok(())
}

type PaperPath = Path<(String, String, String)>;
pub(crate) type AnswerPath = Path<(String, String, String, String)>;

async fn list(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment)): Path<(String, String)>,
) -> Response {
    let found = run(&opened, move |course| {
        known(course, &assignment)?;
        Ok(course.submissions(&assignment)?)
    });
    shown(found.await)
}

async fn questions(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let found = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::document(course, &assignment, paper)?;
        let answers = submissions::answers(course, &assignment, paper)?;
        Ok(answers.into_iter().map(|a| a.question).collect::<Vec<_>>())
    });
    shown(found.await)
}

async fn answers(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    shown(
        run(&opened, move |course| {
            submissions::answers(course, &assignment, paper)
        })
        .await,
    )
}

async fn answer(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper, question)): AnswerPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    shown(
        run(&opened, move |course| {
            submissions::answer(course, &assignment, paper, &question)
        })
        .await,
    )
}

/// Save a grade. A question assigned to someone else asks first; instructors
/// and the owner are never asked.
pub(crate) fn save_checked(
    course: &Course,
    caller: &CourseCaller,
    actor: Option<String>,
    (assignment, paper, question): (&str, i64, &str),
    edit: &GradeEdit,
) -> Result<GradeSaveResult, SubmissionError> {
    if caller.viewer.role != "instructor"
        && !edit.confirm_assigned
        && let Some(grader) = submissions::assigned_grader(course, assignment, question)?
        && actor.as_ref() != Some(&grader)
    {
        return Err(SubmissionError::Assigned(grader));
    }
    submissions::save_grade(course, assignment, paper, question, edit, actor.as_deref())
}

/// `PUT .../answers/{question_id}`: save a grade.
async fn grade(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper, question)): AnswerPath,
    body: Bytes,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let edit: GradeEdit = match parse_body(&body) {
        Ok(edit) => edit,
        Err(response) => return response,
    };
    let done = run(&opened, move |course| {
        let by = actor(&caller);
        save_checked(course, &caller, by, (&assignment, paper, &question), &edit)
    })
    .await;
    saved(&opened, done)
}

#[derive(Deserialize)]
struct RegradeRecord {
    reason: String,
}

async fn record_regrade(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper, question)): AnswerPath,
    body: Bytes,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let record: RegradeRecord = match parse_body(&body) {
        Ok(record) => record,
        Err(response) => return response,
    };
    let done = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::record_regrade_request(
            course,
            &assignment,
            paper,
            &question,
            &record.reason,
            actor(&caller).as_deref(),
        )
    })
    .await;
    saved(&opened, done)
}

/// `GET .../needs-look`: what a person should look at before handing back, the
/// most serious first.
async fn needs_look(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment)): Path<(String, String)>,
) -> Response {
    let found = run(&opened, move |course| {
        submissions::needs_look(course, &assignment)
    });
    shown(found.await)
}

/// `GET .../hand-back-check`: whether the assignment can be handed back, and
/// what stands in the way. Open to whoever may see the needs-look list.
async fn hand_back_check(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment)): Path<(String, String)>,
) -> Response {
    let found = run(&opened, move |course| {
        submissions::ready_to_hand_back(course, &assignment)
    });
    shown(found.await)
}

async fn regrades(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment)): Path<(String, String)>,
) -> Response {
    let found = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::regrade_requests(course, &assignment)
    });
    shown(found.await)
}

#[derive(Deserialize)]
struct RegradeClose {
    #[serde(default)]
    reply: String,
}

async fn close_regrade(
    opened: Arc<OpenCourse>,
    caller: CourseCaller,
    (assignment, request): (String, String),
    decision: RegradeDecision,
    body: Bytes,
) -> Response {
    let request = match path_number("request_id", &request) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let close: RegradeClose = match parse_body(&body) {
        Ok(close) => close,
        Err(response) => return response,
    };
    let done = run(&opened, move |course| {
        known(course, &assignment)?;
        let actor = actor(&caller);
        submissions::close_regrade_request(
            course,
            &assignment,
            request,
            decision,
            &close.reply,
            actor.as_deref(),
        )
    })
    .await;
    saved(&opened, done)
}

async fn resolve_regrade(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, request)): PaperPath,
    body: Bytes,
) -> Response {
    let decision = RegradeDecision::Resolved;
    close_regrade(opened, caller, (assignment, request), decision, body).await
}

async fn deny_regrade(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, request)): PaperPath,
    body: Bytes,
) -> Response {
    let decision = RegradeDecision::Denied;
    close_regrade(opened, caller, (assignment, request), decision, body).await
}

async fn changes(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment)): Path<(String, String)>,
) -> Response {
    let found = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::change_requests(course, &assignment)
    });
    shown(found.await)
}

/// An instructor's decision, from the end of the address: the number of what
/// is decided (called `name` there), and whether it is approved.
fn decision_by_instructor(
    caller: &CourseCaller,
    name: &str,
    id: &str,
    decision: &str,
) -> Result<(i64, bool), Response> {
    caller.require_instructor(&format!(
        "Only an instructor can do that; ask {}.",
        caller.viewer.owner
    ))?;
    let approve = match decision {
        "approve" => true,
        "dismiss" => false,
        _ => return Err(detail(StatusCode::NOT_FOUND, "Approve or dismiss.")),
    };
    Ok((path_number(name, id)?, approve))
}

/// `POST .../change-requests/{request_id}/{approve|dismiss}`.
async fn decide_change(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, request, decision)): AnswerPath,
) -> Response {
    let (request, approve) =
        match decision_by_instructor(&caller, "request_id", &request, &decision) {
            Ok(asked) => asked,
            Err(refusal) => return refusal,
        };
    let done = run(&opened, move |course| {
        known(course, &assignment)?;
        let actor = actor(&caller);
        submissions::decide_change(course, &assignment, request, approve, actor.as_deref())
    })
    .await;
    saved(&opened, done)
}

async fn document(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    shown(
        run(&opened, move |course| {
            known(course, &assignment)?;
            submissions::document(course, &assignment, paper)
        })
        .await,
    )
}

/// `GET .../pdf`: the paper's scan, shown in the browser.
async fn pdf(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let found = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::paper_pdf(course, &assignment, paper)
    });
    match found.await {
        Ok((bytes, name)) => file(
            Body::from(bytes),
            "application/pdf",
            &inline_disposition(&name),
        ),
        Err(e) => failed(e),
    }
}

fn file(body: Body, kind: &'static str, disposition: &str) -> Response {
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    if let Ok(value) = HeaderValue::from_str(disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

#[derive(Deserialize)]
struct StudentUpdate {
    student_name: String,
    student_id: String,
}

/// `POST .../submissions/match`: match the papers nobody named to the roster.
async fn match_roster(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
) -> Response {
    let done = run(&opened, move |course| {
        known(course, &assignment_id)?;
        identity::match_papers(course, &assignment_id)
    })
    .await;
    saved(&opened, done)
}

/// `PUT .../student`: say whose paper it is. A grader only fills in what is
/// missing or confirms the student that is there; an instructor sets any.
async fn set_student(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper)): PaperPath,
    body: Bytes,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let update: StudentUpdate = match parse_body(&body) {
        Ok(update) => update,
        Err(response) => return response,
    };
    let done = run(&opened, move |course| {
        known(course, &assignment)?;
        let set = if caller.is_instructor() {
            submissions::set_student
        } else {
            submissions::fill_in_student
        };
        set(
            course,
            &assignment,
            paper,
            &update.student_name,
            &update.student_id,
        )
    })
    .await;
    saved(&opened, done)
}

/// The contract's `LateUpdate`.
#[derive(Deserialize)]
struct LateUpdate {
    late: bool,
}

/// `PUT .../late`: say that a paper was turned in late, or that it was not.
/// Only instructors; it changes no score.
async fn set_late(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper)): PaperPath,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor("Only instructors can mark a submission late.")
    {
        return refusal;
    }
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let update: LateUpdate = match parse_body(&body) {
        Ok(update) => update,
        Err(response) => return response,
    };
    let done = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::set_late(course, &assignment, paper, update.late)
    })
    .await;
    saved(&opened, done)
}

/// The contract's `StudentSuggestionCreate`.
#[derive(Deserialize)]
struct SuggestedStudent {
    student_name: String,
    student_id: String,
    reason: String,
}

/// `POST .../submissions/{submission_id}/student-suggestions`: suggest another
/// student for a paper that has one. The paper stays as it is.
async fn suggest_student(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper)): PaperPath,
    body: Bytes,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let suggested: SuggestedStudent = match parse_body(&body) {
        Ok(suggested) => suggested,
        Err(response) => return response,
    };
    let done = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::suggest_other_student(
            course,
            &assignment,
            paper,
            submissions::Named {
                name: &suggested.student_name,
                student_id: &suggested.student_id,
            },
            &suggested.reason,
            actor(&caller).as_deref(),
        )
    })
    .await;
    saved(&opened, done)
}

/// `GET .../student-suggestions`: those still waiting. An instructor sees all
/// of them, a grader their own.
async fn student_suggestions(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment)): Path<(String, String)>,
) -> Response {
    let found = run(&opened, move |course| {
        known(course, &assignment)?;
        let by = (!caller.is_instructor()).then_some(caller.viewer.login.as_str());
        submissions::student_suggestions(course, &assignment, by)
    });
    shown(found.await)
}

/// `POST .../student-suggestions/{suggestion_id}/{approve|dismiss}`.
async fn decide_student(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, suggestion, decision)): AnswerPath,
) -> Response {
    let (suggestion, approve) =
        match decision_by_instructor(&caller, "suggestion_id", &suggestion, &decision) {
            Ok(asked) => asked,
            Err(refusal) => return refusal,
        };
    let done = run(&opened, move |course| {
        known(course, &assignment)?;
        let actor = actor(&caller);
        submissions::decide_student(course, &assignment, suggestion, approve, actor.as_deref())
    })
    .await;
    saved(&opened, done)
}

/// `GET .../boxes`: the boxes drawn on this paper alone.
async fn paper_boxes(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let found = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::paper_boxes(course, &assignment, paper)
    });
    shown(found.await)
}

/// `PUT .../boxes`: save them and cut the changed answers. Graders may too:
/// it is part of reading one paper, and touches no other.
async fn save_paper_boxes(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper)): PaperPath,
    body: Bytes,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let update: PaperBoxesUpdate = match parse_body(&body) {
        Ok(update) => update,
        Err(response) => return response,
    };
    let done = run(&opened, move |course| {
        known(course, &assignment)?;
        let by = actor(&caller);
        submissions::save_paper_boxes(course, &assignment, paper, &update, by.as_deref())
    })
    .await;
    saved(&opened, done)
}

/// `GET .../places`: where the answers, name and ID are on this paper's PDF.
/// Graders may read it: it says where to look, not who the student is.
async fn paper_places(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let found = run(&opened, move |course| {
        known(course, &assignment)?;
        submissions::paper_places(course, &assignment, paper)
    });
    shown(found.await)
}

/// Removal work, for instructors only.
async fn removal_work<T: Serialize + Send + 'static>(
    opened: Arc<OpenCourse>,
    caller: CourseCaller,
    changes: bool,
    work: impl FnOnce(&Course, Option<&str>) -> Result<T, ScanError> + Send + 'static,
) -> Response {
    if let Err(refusal) = caller.require_instructor(REMOVAL_FORBIDDEN) {
        return refusal;
    }
    let course = opened.clone();
    let done = run_scan(move || work(&course.course, actor(&caller).as_deref())).await;
    match done {
        Ok(value) => {
            if changes {
                opened.changed();
            }
            Json(value).into_response()
        }
        Err(e) => scan_failed(e),
    }
}

async fn removal_info(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    removal_work(opened, caller, false, move |course, _| {
        removal::removal_info(course, &assignment, paper)
    })
    .await
}

async fn remove(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    removal_work(opened, caller, true, move |course, actor| {
        removal::remove(course, &assignment, paper, actor)
    })
    .await
}

async fn removed(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment)): Path<(String, String)>,
) -> Response {
    removal_work(opened, caller, false, move |course, _| {
        removal::removed(course, &assignment)
    })
    .await
}

async fn restore(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    removal_work(opened, caller, true, move |course, actor| {
        removal::restore(course, &assignment, paper, actor)
    })
    .await
}

/// `inline_disposition` as a file to save.
pub(crate) fn attachment(name: &str) -> String {
    inline_disposition(name).replacen("inline", "attachment", 1)
}

/// `GET .../feedback`: the finished feedback PDF, to save.
async fn feedback(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let found = run(&opened, move |course| {
        let (path, name) = feedback_jobs::finished(course, &assignment, paper)?;
        let pdf = std::fs::read(path).map_err(|e| SubmissionError::Failed(e.to_string()))?;
        Ok((pdf, name))
    });
    match found.await {
        Ok((pdf, name)) => file(Body::from(pdf), "application/pdf", &attachment(&name)),
        Err(e) => failed(e),
    }
}

/// The papers asked for: `submission=1&submission=2`.
fn wanted(query: Option<&str>) -> Result<Vec<i64>, Response> {
    let given: Vec<&str> = query
        .unwrap_or_default()
        .split('&')
        .filter_map(|pair| pair.strip_prefix("submission="))
        .collect();
    if given.is_empty() {
        return Err(validation(vec![json!({
            "type": "missing", "loc": ["query", "submission"], "msg": "Field required",
            "input": null,
        })]));
    }
    given
        .iter()
        .enumerate()
        .map(|(index, text)| {
            text.parse().map_err(|_| {
                validation(vec![json!({
                    "type": "int_parsing", "loc": ["query", "submission", index],
                    "msg": "Input should be a valid integer, unable to parse string as an integer",
                    "input": text,
                })])
            })
        })
        .collect()
}

/// `GET /assignments/{id}/feedback?submission=`: the finished PDFs as a ZIP.
async fn feedback_archive(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment)): Path<(String, String)>,
    RawQuery(query): RawQuery,
) -> Response {
    let papers = match wanted(query.as_deref()) {
        Ok(papers) => papers,
        Err(response) => return response,
    };
    let made = run(&opened, move |course| {
        feedback_jobs::archive(course, &assignment, &papers)
    });
    let (archive, name) = match made.await {
        Ok(made) => made,
        Err(e) => return failed(e),
    };
    let opened = match tokio::fs::File::open(archive.path()).await {
        Ok(file) => file,
        Err(e) => return detail(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    // The archive goes with the stream: deleted when it was sent, or when
    // the reader left.
    let stream = futures_util::stream::unfold((opened, archive), |(mut file, archive)| async {
        let mut buffer = vec![0u8; 256 * 1024];
        match file.read(&mut buffer).await {
            Ok(0) => None,
            Ok(read) => {
                buffer.truncate(read);
                Some((Ok(Bytes::from(buffer)), (file, archive)))
            }
            Err(e) => Some((Err(e), (file, archive))),
        }
    });
    file(
        Body::from_stream(stream),
        "application/zip",
        &attachment(&name),
    )
}

/// `POST /jobs/{assignment_id}/{submission_id}/retry`: make the PDF again.
async fn retry(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment, paper)): PaperPath,
) -> Response {
    let paper = match number(&paper) {
        Ok(paper) => paper,
        Err(response) => return response,
    };
    let done = run(&opened, move |course| {
        feedback_jobs::retry(course, &assignment, paper)
    });
    match done.await {
        Ok(()) => {
            opened.changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => failed(e),
    }
}
