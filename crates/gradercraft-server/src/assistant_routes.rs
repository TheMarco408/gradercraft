//! The teacher's own AI assistant under `/courses/{id}/api`: the copies and
//! answer-key folders it works in, taking its work into the course, and the
//! folders in which it copies a PDF into a new assignment. The rules live in `gradercraft_core::assistant`; these routes only translate
//! HTTP. Folders are made on the computer GraderCraft runs on, so everything
//! here is for the course's owner.

use crate::answer_key_routes::parse_body;
use crate::course_routes::{CourseCaller, OpenCourse};
use crate::server_routes::detail;
use crate::submission_routes::{failed, run};
use crate::template_routes::upload;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use gradercraft_core::assistant::copies::{self, MakeCopy};
use gradercraft_core::assistant::{AssistantError, Program, key_folder, new_assignment};
use gradercraft_core::course::Course;
use gradercraft_core::key_file::MAX_KEY_FILE_BYTES;
use gradercraft_core::submissions::{AgentGrades, merge_agent_work};
use gradercraft_core::template::MAX_TEMPLATE_BYTES;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub fn routes() -> Router<crate::AppState> {
    let one = |rest: &str| format!("/api/assignments/{{assignment_id}}/{rest}");
    let new = |rest: &str| format!("/api/assistant/new-assignments{rest}");
    let copy = |rest: &str| one(&format!("assistant/copies/{{name}}{rest}"));
    Router::new()
        .route(
            &new(""),
            get(new_assignments)
                .post(make_new_assignment)
                .layer(DefaultBodyLimit::disable()),
        )
        .route(&new("/{name}"), delete(delete_new_assignment))
        .route(&new("/{name}/review"), post(review_new_assignment))
        .route(&one("assistant"), get(overview))
        .route(&one("assistant/leftovers"), get(leftovers))
        .route(
            &one("assistant/copies"),
            post(make_copy).delete(delete_copies),
        )
        .route(&copy(""), delete(delete_copy))
        .route(&copy("/merge"), get(preview_merge).post(merge))
        .route(&copy("/suggestions"), get(suggestions))
        .route(&copy("/suggestions/{suggestion_id}/accept"), post(accept))
        .route(&copy("/suggestions/{suggestion_id}/dismiss"), post(dismiss))
        .route(&one("assistant/key-folders"), post(make_key_folder))
        .route(&one("assistant/key-folders/use"), post(use_key))
        .route(
            &one("answer-import/handwritten/key-folder"),
            post(handwritten).layer(DefaultBodyLimit::disable()),
        )
        .route(
            &one("answer-import/key-folders/{name}/preview"),
            post(review_key),
        )
        .route(&one("agent-grades"), post(agent_grades))
}

type Opened = Extension<Arc<OpenCourse>>;

/// The command an assistant runs, from this server: the folder made for it
/// is kept out of this server's folder too. It knows whether the assistant
/// is fenced on this system; `confirmed` is the teacher's answer to the
/// warning given where it is not.
fn program(state: &crate::AppState, confirmed: bool) -> Program {
    Program::this()
        .serving(state.inner.registry.home())
        .fenced(state.inner.assistant_fenced)
        .unfenced_confirmed(confirmed)
}

/// The body of `POST .../assistant/key-folders`, which may be empty.
#[derive(Deserialize, Default)]
struct MakeKeyFolder {
    #[serde(default)]
    confirm_unfenced: bool,
}
type Caller = Extension<CourseCaller>;
type OnePath = Path<(String, String)>;
type CopyPath = Path<(String, String, String)>;
type SuggestionPath = Path<(String, String, String, String)>;

const GIVE: &str = "give its work to an AI assistant";

/// Run work for the owner, and answer with what it gives.
async fn owner<T: Serialize + Send + 'static>(
    opened: &Arc<OpenCourse>,
    caller: &CourseCaller,
    status: StatusCode,
    work: impl FnOnce(&Course) -> Result<T, AssistantError> + Send + 'static,
) -> Response {
    if let Err(refusal) = caller.require_owner(GIVE) {
        return refusal;
    }
    match run(opened, move |course| Ok(work(course))).await {
        Ok(Ok(done)) => (status, Json(done)).into_response(),
        Ok(Err(AssistantError::Refused(why))) => detail(StatusCode::UNPROCESSABLE_ENTITY, &why),
        Ok(Err(AssistantError::NotFound(why))) => detail(StatusCode::NOT_FOUND, &why),
        Ok(Err(AssistantError::Course(e))) | Err(e) => failed(e),
    }
}

async fn overview(
    State(state): State<crate::AppState>,
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id)): OnePath,
) -> Response {
    let program = program(&state, false);
    let shown = move |course: &Course| copies::overview(course, &id, &program);
    owner(&opened, &caller, StatusCode::OK, shown).await
}

async fn leftovers(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id)): OnePath,
) -> Response {
    let left = move |course: &Course| copies::leftovers(course, &id);
    owner(&opened, &caller, StatusCode::OK, left).await
}

// ----- Copies -----

async fn make_copy(
    State(state): State<crate::AppState>,
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id)): OnePath,
    body: Bytes,
) -> Response {
    let asked: MakeCopy = match parse_body(&body) {
        Ok(asked) => asked,
        Err(refusal) => return refusal,
    };
    let program = program(&state, asked.confirm_unfenced);
    let make = move |course: &Course| copies::make(course, &id, &asked, &program);
    // Listed on its own: the work can outlast the start of its answer.
    let doing = opened.activities.begin(crate::updating::MAKING_COPY);
    patient(PATIENCE, async move {
        let _doing = doing;
        owner(&opened, &caller, StatusCode::CREATED, make).await
    })
    .await
}

/// Browsers give up on an answer of which nothing comes for a minute.
const PATIENCE: Duration = Duration::from_secs(15);

/// Answer with what `work` gives. When that takes longer than `patience`, the
/// answer begins as a success with blanks, which JSON allows, so that the
/// browser keeps waiting; work that fails after that breaks the answer off.
/// What can be refused is refused first. The work goes on when nobody waits.
async fn patient(
    patience: Duration,
    work: impl Future<Output = Response> + Send + 'static,
) -> Response {
    let mut work = tokio::spawn(work);
    if let Ok(done) = tokio::time::timeout(patience, &mut work).await {
        return done.unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }
    let stream = futures_util::stream::unfold(Some(work), move |work| async move {
        let mut work = work?;
        let Ok(done) = tokio::time::timeout(patience, &mut work).await else {
            return Some((Ok(Bytes::from_static(b" ")), Some(work)));
        };
        let body = match done {
            Ok(done) if done.status().is_success() => {
                let body = axum::body::to_bytes(done.into_body(), usize::MAX).await;
                body.map_err(std::io::Error::other)
            }
            _ => Err(std::io::Error::other("the work failed")),
        };
        Some((body, None))
    });
    let json = [(header::CONTENT_TYPE, "application/json")];
    (StatusCode::CREATED, json, Body::from_stream(stream)).into_response()
}

async fn delete_copy(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id, name)): CopyPath,
) -> Response {
    let gone = move |course: &Course| copies::delete(course, &id, &name);
    emptied(owner(&opened, &caller, StatusCode::OK, gone).await)
}

/// The answer to a deletion: nothing when it worked, else why it did not.
fn emptied(done: Response) -> Response {
    if done.status().is_success() {
        return StatusCode::NO_CONTENT.into_response();
    }
    done
}

async fn delete_copies(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id)): OnePath,
) -> Response {
    let gone = move |course: &Course| copies::delete_all(course, &id);
    owner(&opened, &caller, StatusCode::OK, gone).await
}

async fn preview_merge(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id, name)): CopyPath,
) -> Response {
    let preview = move |course: &Course| copies::merge_preview(course, &id, &name);
    owner(&opened, &caller, StatusCode::OK, preview).await
}

async fn merge(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id, name)): CopyPath,
) -> Response {
    let merge = move |course: &Course| copies::merge(course, &id, &name);
    let done = owner(&opened, &caller, StatusCode::OK, merge).await;
    opened.changed();
    done
}

async fn suggestions(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id, name)): CopyPath,
) -> Response {
    let listed = move |course: &Course| copies::suggestions(course, &id, &name);
    owner(&opened, &caller, StatusCode::OK, listed).await
}

async fn accept(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id, name, suggestion)): SuggestionPath,
) -> Response {
    // The body says whether a `qa.md` beside the course follows; there is
    // none, so it changes nothing.
    let accept = move |course: &Course| copies::accept(course, &id, &name, &suggestion);
    let done = owner(&opened, &caller, StatusCode::OK, accept).await;
    opened.changed();
    done
}

async fn dismiss(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id, name, suggestion)): SuggestionPath,
) -> Response {
    let dismiss = move |course: &Course| copies::dismiss(course, &id, &name, &suggestion);
    owner(&opened, &caller, StatusCode::OK, dismiss).await
}

// ----- The answer key -----

async fn make_key_folder(
    State(state): State<crate::AppState>,
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id)): OnePath,
    body: Bytes,
) -> Response {
    let asked: MakeKeyFolder = if body.is_empty() {
        MakeKeyFolder::default()
    } else {
        match parse_body(&body) {
            Ok(asked) => asked,
            Err(refusal) => return refusal,
        }
    };
    let program = program(&state, asked.confirm_unfenced);
    let make = move |course: &Course| key_folder::make(course, &id, None, &program);
    owner(&opened, &caller, StatusCode::CREATED, make).await
}

#[derive(Deserialize)]
struct UseKey {
    name: String,
    #[serde(default)]
    replace: bool,
}

async fn use_key(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id)): OnePath,
    body: Bytes,
) -> Response {
    let asked: UseKey = match parse_body(&body) {
        Ok(asked) => asked,
        Err(refusal) => return refusal,
    };
    let adopt = move |course: &Course| key_folder::adopt(course, &id, &asked.name, asked.replace);
    let done = owner(&opened, &caller, StatusCode::OK, adopt).await;
    opened.changed();
    done
}

/// The `filename` an upload must come with.
fn filename(query: &mut HashMap<String, String>) -> Result<String, Response> {
    query.remove("filename").ok_or_else(|| {
        validation(vec![json!({
            "type": "missing", "loc": ["query", "filename"], "msg": "Field required",
            "input": null,
        })])
    })
}

/// `confirm_unfenced=true`: the teacher's answer to the warning given where
/// the assistant is not fenced.
fn confirmed(query: &HashMap<String, String>) -> bool {
    query.get("confirm_unfenced").is_some_and(|v| v == "true")
}

/// A folder with the assignment and the copy the teacher filled in by hand.
async fn handwritten(
    State(state): State<crate::AppState>,
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id)): OnePath,
    Query(mut query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    if let Err(refusal) = caller.require_owner(GIVE) {
        return refusal;
    }
    let filename = match filename(&mut query) {
        Ok(filename) => filename,
        Err(refusal) => return refusal,
    };
    if !filename.to_lowercase().ends_with(".pdf") {
        return detail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose the filled-in assignment as a PDF.",
        );
    }
    let too_large = "An answer file can be at most 10 MB.";
    let pdf = match upload(body, MAX_KEY_FILE_BYTES, too_large).await {
        Ok(pdf) => pdf,
        Err(refusal) => return refusal,
    };
    let program = program(&state, confirmed(&query));
    let make = move |course: &Course| key_folder::make(course, &id, Some(&pdf), &program);
    owner(&opened, &caller, StatusCode::CREATED, make).await
}

/// What the key the assistant wrote would change. Nothing is saved.
async fn review_key(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id, name)): CopyPath,
) -> Response {
    let review = move |course: &Course| key_folder::review(course, &id, &name);
    owner(&opened, &caller, StatusCode::OK, review).await
}

// ----- A new assignment from a PDF -----

const COPY_PDF: &str = "have an AI assistant copy a PDF into a new assignment";

/// The folders made for new assignments of this course.
async fn new_assignments(
    State(state): State<crate::AppState>,
    Extension(opened): Opened,
    Extension(caller): Caller,
) -> Response {
    let program = program(&state, false);
    let list = move |course: &Course| Ok(new_assignment::list(course, &program));
    owner(&opened, &caller, StatusCode::OK, list).await
}

/// Make a folder for the PDF in the body.
async fn make_new_assignment(
    State(state): State<crate::AppState>,
    Extension(opened): Opened,
    Extension(caller): Caller,
    Query(mut query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    // Before the upload is read.
    if let Err(refusal) = caller.require_owner(COPY_PDF) {
        return refusal;
    }
    let filename = match filename(&mut query) {
        Ok(filename) => filename,
        Err(refusal) => return refusal,
    };
    let pdf = match upload(body, MAX_TEMPLATE_BYTES, new_assignment::TOO_LARGE).await {
        Ok(pdf) => pdf,
        Err(refusal) => return refusal,
    };
    let program = program(&state, confirmed(&query));
    let make = move |course: &Course| new_assignment::make(course, &filename, &pdf, &program);
    owner(&opened, &caller, StatusCode::CREATED, make).await
}

/// The path of one folder: the course and the folder's name.
type NewPath = Path<(String, String)>;

async fn delete_new_assignment(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, name)): NewPath,
) -> Response {
    let gone = move |course: &Course| new_assignment::delete(course, &name);
    emptied(owner(&opened, &caller, StatusCode::OK, gone).await)
}

/// The key the assistant wrote, ready for the editor. Only its pictures are
/// kept in the course, so this is a POST although it creates no assignment.
async fn review_new_assignment(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, name)): NewPath,
) -> Response {
    let review = move |course: &Course| new_assignment::review(course, &name);
    owner(&opened, &caller, StatusCode::OK, review).await
}

// ----- Grades sent directly -----

async fn agent_grades(
    Extension(opened): Opened,
    Extension(caller): Caller,
    Path((_, id)): OnePath,
    body: Bytes,
) -> Response {
    let work: AgentGrades = match parse_body(&body) {
        Ok(work) => work,
        Err(refusal) => return refusal,
    };
    let merge = move |course: &Course| {
        gradercraft_core::assignments::source(course, &id)?;
        Ok(merge_agent_work(course, &id, &work)?)
    };
    let done = owner(&opened, &caller, StatusCode::OK, merge).await;
    opened.changed();
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn answered(takes: u64, status: StatusCode) -> (StatusCode, Option<Vec<u8>>) {
        let work = async move {
            tokio::time::sleep(Duration::from_millis(takes)).await;
            (status, Json(json!({"a": 1}))).into_response()
        };
        let answer = patient(Duration::from_millis(200), work).await;
        let status = answer.status();
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
        (status, body.ok().map(|body| body.to_vec()))
    }

    #[tokio::test]
    async fn a_long_answer_keeps_the_browser_waiting() {
        let quick = answered(0, StatusCode::CREATED).await;
        assert_eq!(quick, (StatusCode::CREATED, Some(b"{\"a\":1}".to_vec())));
        let (status, _) = answered(0, StatusCode::NOT_FOUND).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, body) = answered(900, StatusCode::CREATED).await;
        let body = body.unwrap();
        assert!(status == StatusCode::CREATED && body.starts_with(b" "));
        let read: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(read, json!({"a": 1}));
        // Too late for a status: the browser sees the answer break off.
        assert_eq!(answered(500, StatusCode::NOT_FOUND).await.1, None);
    }
}
