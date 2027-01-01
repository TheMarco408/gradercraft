//! An opened course under `/courses/{workspace_id}/`, the web
//! app's `workspaceBase`.
//!
//! The first request for a registered course opens it: the server takes the
//! course's service lock (so a second server cannot serve it too), upgrades
//! an older layout, checks the folder still holds that course, and keeps it
//! open until the server stops. A page request notes the course was opened,
//! for the course list's order.

use crate::feedback_worker::FeedbackWorker;
use crate::scan_worker::ScanWorker;
use crate::server_routes::detail;
use crate::session::{Caller, Who};
use crate::{AppState, assignment_routes, auth_routes, settings_routes, web};
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{OriginalUri, Path, Query, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
};
use gradercraft_core::activity::Activities;
use gradercraft_core::course::{Course, CourseError};
use gradercraft_core::course_service::{self, LockError, ServiceLock, Viewer};
use gradercraft_core::feedback_jobs;
use gradercraft_core::registry::{RegisteredCourse, RegistryError};
use gradercraft_core::scans::jobs::{self, JobContext, ScanJob};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::watch;

/// How long the change feed waits before saying it is still connected.
const HEARTBEAT: Duration = Duration::from_secs(15);

const CANNOT_OPEN: &str = "This course could not be opened. Its folder may be unavailable or another server may be using it.";

/// A course this server has open.
pub struct OpenCourse {
    pub course: Course,
    /// Held while open; taken out when the course is closed for deleting
    /// or moving, which then use it so no other server can step in.
    lock: std::sync::Mutex<Option<ServiceLock>>,
    /// Counts the course's changes made through this server, so the change
    /// feed can wake at once. Changes made elsewhere (the command line) are
    /// seen at the next heartbeat.
    changes: watch::Sender<u64>,
    /// Where its background work is listed while it runs.
    pub(crate) activities: Activities,
    /// Where this course's scan jobs go.
    worker: ScanWorker,
    /// Set when the course closes: its jobs stop at their next step.
    closing: AtomicBool,
    /// Held while a scan job works on this course.
    working: std::sync::Mutex<()>,
    /// Held while one of its feedback PDFs is made.
    making_feedback: std::sync::Mutex<()>,
    /// What is being sent to Canvas and imported from it.
    pub(crate) canvas: crate::canvas_routes::CanvasWork,
    /// Held while one of those works on this course.
    pub(crate) canvas_working: std::sync::Mutex<()>,
    pub(crate) ai_work: crate::ai_routes::AiWork,
    /// Held while answers are read or grades drafted.
    pub(crate) ai_working: std::sync::Mutex<()>,
    /// The half of the last printed draft that its other request still wants.
    pub(crate) draft_pair: crate::draft_routes::DraftPair,
}

impl OpenCourse {
    /// Start a scan job in the background, after those already waiting.
    pub fn start(self: &Arc<Self>, job: ScanJob) {
        self.worker.add(self.clone(), job);
    }

    pub(crate) fn is_closing(&self) -> bool {
        self.closing.load(Ordering::SeqCst)
    }

    /// Make one feedback PDF if one is due. Runs on the feedback thread.
    pub(crate) fn make_feedback(&self) -> Result<bool, CourseError> {
        let _making = self
            .making_feedback
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if self.is_closing() {
            return Ok(false);
        }
        let made = feedback_jobs::make_next(&self.course)?;
        if made {
            self.changed();
        }
        Ok(made)
    }

    /// Whether feedback PDFs of this course wait or are being made. A course
    /// that cannot be read makes none.
    fn feedback_unfinished(&self) -> bool {
        let Ok((waiting, running)) = feedback_jobs::unfinished(&self.course) else {
            return false;
        };
        // A PDF whose end could not be recorded stays marked as running until
        // the course is opened again; it counts only while one is being made.
        let making = || {
            matches!(
                self.making_feedback.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            )
        };
        waiting || (running && making())
    }

    /// Do one job, unless the course is closed. Runs on the worker thread.
    pub(crate) fn run_job(&self, job: &ScanJob) {
        let _working = self.working.lock().unwrap_or_else(|e| e.into_inner());
        let stopped = || self.is_closing();
        if stopped() {
            return;
        }
        let context = JobContext {
            course: &self.course,
            changed: &|| self.changed(),
            stopped: &stopped,
        };
        if let Err(e) = jobs::run(&context, job) {
            eprintln!("A scan job could not finish: {e}");
        }
        self.changed();
    }

    /// Tell the change feed this course changed. Routes that write call it
    /// after their write is committed.
    pub fn changed(&self) {
        self.changes.send_modify(|count| *count += 1);
    }

    /// Whether the course was closed: its change feeds end.
    fn is_closed(&self) -> bool {
        self.lock.lock().map_or(true, |lock| lock.is_none())
    }
}

/// The courses this server has open, by id.
pub struct OpenCourses {
    open: tokio::sync::Mutex<HashMap<String, Arc<OpenCourse>>>,
    /// Courses being deleted or moved, and which: requests for them are
    /// refused until that is done.
    busy: std::sync::Mutex<HashMap<String, Busy>>,
    activities: Activities,
    worker: ScanWorker,
    feedback: FeedbackWorker,
}

/// Why a course is closed to requests for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    Deleting,
    Moving,
}

impl Busy {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Deleting => "This course is being deleted.",
            Self::Moving => "This course is being moved.",
        }
    }
}

/// Marks a course busy until dropped.
pub struct BusyGuard<'a> {
    courses: &'a OpenCourses,
    id: String,
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut busy) = self.courses.busy.lock() {
            busy.remove(&self.id);
        }
    }
}

impl OpenCourses {
    /// No course open yet; background work is listed in `activities`.
    pub fn new(activities: Activities) -> Self {
        Self {
            open: Default::default(),
            busy: Default::default(),
            worker: ScanWorker::new(activities.clone()),
            feedback: FeedbackWorker::default(),
            activities,
        }
    }

    /// Whether feedback PDFs wait or are being made in any open course.
    pub(crate) async fn makes_feedback(&self) -> bool {
        let open: Vec<_> = self.open.lock().await.values().cloned().collect();
        let feedback = self.feedback.clone();
        tokio::task::spawn_blocking(move || {
            open.iter()
                .any(|course| !feedback.rests(course) && course.feedback_unfinished())
        })
        .await
        .unwrap_or(false)
    }

    /// Close every open course, as [`OpenCourses::close`] does one.
    pub(crate) async fn close_all(&self) {
        let open: Vec<String> = self.open.lock().await.keys().cloned().collect();
        for id in open {
            // Dropping the lock lets another program open the course.
            drop(self.close(&id).await);
        }
    }

    /// Mark a course busy, or say it already is.
    pub fn begin(&self, id: &str, why: Busy) -> Result<BusyGuard<'_>, &'static str> {
        let mut busy = self.busy.lock().map_err(|_| "This course is busy.")?;
        if busy.contains_key(id) {
            return Err("This course is already being moved or deleted.");
        }
        busy.insert(id.to_string(), why);
        Ok(BusyGuard {
            courses: self,
            id: id.to_string(),
        })
    }

    pub(crate) fn busy(&self, id: &str) -> Option<Busy> {
        self.busy.lock().ok()?.get(id).copied()
    }

    /// Close a course if it is open, and hand over its service lock. Its
    /// change feeds end and its scan jobs stop (waited for, so nothing is
    /// written to a folder being moved or deleted); requests already running
    /// finish on the old folder.
    pub async fn close(&self, id: &str) -> Option<ServiceLock> {
        let closed = self.open.lock().await.remove(id)?;
        closed.closing.store(true, Ordering::SeqCst);
        let working = closed.clone();
        let _ = tokio::task::spawn_blocking(move || {
            drop(working.working.lock().unwrap_or_else(|e| e.into_inner()));
            let making = working.making_feedback.lock();
            drop(making.unwrap_or_else(|e| e.into_inner()));
            let canvas = working.canvas_working.lock();
            drop(canvas.unwrap_or_else(|e| e.into_inner()));
            let ai = working.ai_working.lock();
            drop(ai.unwrap_or_else(|e| e.into_inner()));
        })
        .await;
        let lock = closed.lock.lock().ok()?.take();
        closed.changed();
        lock
    }

    /// The open course for `item`, opening it if needed.
    async fn open(&self, item: &RegisteredCourse) -> Result<Arc<OpenCourse>, OpenError> {
        let mut open = self.open.lock().await;
        if let Some(found) = open.get(&item.id) {
            if found.course.root() != Course::resolved_root(&item.path) {
                return Err(OpenError::Moved);
            }
            return Ok(found.clone());
        }
        // Opening can upgrade the course's database and start work left over
        // from last time, so it waits while an update is being installed.
        let _opening = self
            .activities
            .admit(Some("A course is being opened"))
            .ok_or(OpenError::Updating)?;
        let path = item.path.clone();
        let id = item.id.clone();
        let activities = self.activities.clone();
        let worker = self.worker.clone();
        let (opened, unfinished) =
            tokio::task::spawn_blocking(move || open_course(&path, &id, worker, activities))
                .await
                .map_err(|_| OpenError::Unavailable)??;
        let opened = Arc::new(opened);
        for job in unfinished {
            opened.start(job);
        }
        self.feedback.add(&opened);
        open.insert(item.id.clone(), opened.clone());
        Ok(opened)
    }
}

#[derive(Debug)]
enum OpenError {
    /// Another server holds the course.
    InUse,
    /// The folder is unreachable, holds no course, or holds another one.
    Unavailable,
    /// The course was opened from a folder it is no longer registered at.
    Moved,
    /// An update is being installed.
    Updating,
    /// Its database is in an older layout and could not be copied before the
    /// upgrade; why, in words for the person.
    NotBackedUp(String),
}

impl From<LockError> for OpenError {
    fn from(e: LockError) -> Self {
        match e {
            LockError::InUse => Self::InUse,
            LockError::Folder(..) => Self::Unavailable,
        }
    }
}

impl From<CourseError> for OpenError {
    fn from(e: CourseError) -> Self {
        match e {
            CourseError::NotBackedUp(_) => Self::NotBackedUp(e.to_string()),
            _ => Self::Unavailable,
        }
    }
}

/// Open a course, and say which of its jobs were left when it last closed.
fn open_course(
    path: &std::path::Path,
    id: &str,
    worker: ScanWorker,
    activities: Activities,
) -> Result<(OpenCourse, Vec<ScanJob>), OpenError> {
    if !path.join(gradercraft_core::course::DATABASE).is_file() {
        return Err(OpenError::Unavailable);
    }
    let lock = course_service::lock_course(path)?;
    let course = Course::open(path)?;
    if course.info()?.id != id {
        return Err(OpenError::Unavailable);
    }
    // Scans that were being processed when the server last stopped can be
    // retried.
    gradercraft_core::scans::recover(&course).map_err(|_| OpenError::Unavailable)?;
    gradercraft_core::answer_areas::fail_interrupted(&course)?;
    feedback_jobs::prepare(&course)?;
    let unfinished = jobs::unfinished(&course)?;
    let opened = OpenCourse {
        course,
        lock: std::sync::Mutex::new(Some(lock)),
        changes: watch::Sender::new(0),
        activities,
        worker,
        closing: AtomicBool::new(false),
        working: std::sync::Mutex::new(()),
        making_feedback: std::sync::Mutex::new(()),
        canvas: Default::default(),
        canvas_working: std::sync::Mutex::new(()),
        ai_work: Default::default(),
        ai_working: std::sync::Mutex::new(()),
        draft_pair: Default::default(),
    };
    Ok((opened, unfinished))
}

/// The course routes, each behind [`with_course`].
pub fn routes(state: AppState) -> Router<AppState> {
    let course = Router::new()
        .route("/api/workspace", get(workspace))
        .route("/api/me", get(me))
        .route("/api/events", get(events))
        .route("/api/assets/{name}", get(asset))
        .merge(assignment_routes::routes())
        .merge(crate::roster_routes::routes())
        .merge(crate::draft_routes::routes())
        .merge(crate::scan_routes::routes())
        .merge(crate::submission_routes::routes())
        .merge(crate::canvas_routes::routes())
        .merge(crate::ai_routes::routes())
        .merge(crate::assistant_routes::routes())
        .merge(crate::staff_routes::routes())
        .merge(crate::template_routes::routes())
        .merge(crate::outline_routes::routes())
        .merge(settings_routes::routes())
        .merge(crate::setup_routes::routes())
        .merge(auth_routes::course_routes())
        .merge(web::routes());
    Router::new()
        // `nest` does not match the course's own address with or without
        // the slash, so both are routed here.
        .route("/courses/{workspace_id}", get(web::index))
        .route("/courses/{workspace_id}/", get(web::index))
        .nest("/courses/{workspace_id}", course)
        .layer(axum::middleware::from_fn_with_state(state, with_course))
}

/// Find and open the course a `/courses/{id}/...` request is for, or refuse
/// it: a page gets the web app (which shows the error), anything else gets
/// `{"detail": "..."}`.
pub async fn with_course(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(rest) = uri.path().strip_prefix("/courses/") else {
        return next.run(request).await;
    };
    let (id, inner) = rest.split_once('/').unwrap_or((rest, ""));
    let page = is_page(request.method(), inner);
    let lookup = {
        let state = state.clone();
        let id = id.to_string();
        tokio::task::spawn_blocking(move || state.inner.registry.get(&id)).await
    };
    let item = match lookup {
        Ok(Ok(item)) => item,
        Ok(Err(e @ RegistryError::NotRegistered)) => {
            return refuse(page, StatusCode::NOT_FOUND, &e.to_string());
        }
        _ => return refuse(page, StatusCode::CONFLICT, CANNOT_OPEN),
    };
    if let Some(why) = state.inner.courses.busy(&item.id) {
        return refuse(page, StatusCode::CONFLICT, why.message());
    }
    let opened = match state.inner.courses.open(&item).await {
        Ok(opened) => opened,
        Err(OpenError::InUse) => {
            return refuse(
                page,
                StatusCode::CONFLICT,
                "Another GraderCraft server is using this course. Close it there, then try again.",
            );
        }
        Err(OpenError::Moved) => {
            return refuse(
                page,
                StatusCode::CONFLICT,
                "This course moved while it was open. Restart the server to use its new location.",
            );
        }
        Err(OpenError::Updating) => {
            return refuse(
                page,
                StatusCode::SERVICE_UNAVAILABLE,
                crate::updating::UPDATING,
            );
        }
        Err(OpenError::NotBackedUp(why)) => return refuse(page, StatusCode::CONFLICT, &why),
        Err(OpenError::Unavailable) => return refuse(page, StatusCode::CONFLICT, CANNOT_OPEN),
    };
    let caller = request.extensions().get::<Caller>().cloned();
    let who = caller.map_or(Who::Nobody, |c| c.who);
    let course_caller = if who == Who::Owner {
        // No database read for the owner: answer here.
        course_caller(&opened.course, &who, &state.inner.owner)
    } else {
        let opened = opened.clone();
        let owner = state.inner.owner.clone();
        blocking(move || course_caller(&opened.course, &who, &owner)).await
    };
    let course_caller = match course_caller {
        Ok(Some(found)) => found,
        Ok(None) => {
            return refuse(
                page,
                StatusCode::FORBIDDEN,
                "You do not have access to this course.",
            );
        }
        Err(_) => return refuse(page, StatusCode::CONFLICT, CANNOT_OPEN),
    };
    if page {
        let state = state.clone();
        let id = item.id.clone();
        // The order of the course list only; a failure here must not stop
        // the course from opening.
        let _ = tokio::task::spawn_blocking(move || state.inner.registry.opened(&id)).await;
    }
    request.extensions_mut().insert(opened);
    request.extensions_mut().insert(course_caller);
    next.run(request).await
}

/// What the API says when someone other than an instructor tries to change
/// what every paper is graded against (the key, its rubric, versions, template
/// or outline). Graders grade with the key they are given.
pub const KEY_FORBIDDEN: &str = "Only instructors can change the answer key.";

/// What the API says when someone other than an instructor tries to create an
/// assignment (new, copied, from a template or from a folder's key). Graders
/// grade the assignments instructors set up.
pub const CREATE_FORBIDDEN: &str = "Only instructors can create assignments.";

/// Who a request comes from, inside one course.
#[derive(Debug, Clone)]
pub struct CourseCaller {
    /// The contract's `Viewer`: login, role, owner.
    pub viewer: Viewer,
    /// The person at the server's own computer (the owner), not signed in.
    pub is_owner: bool,
}

impl CourseCaller {
    /// Whether they are an instructor of this course; its owner is one.
    pub fn is_instructor(&self) -> bool {
        self.viewer.role == "instructor"
    }

    /// Refuse anyone but an instructor of this course with `message`.
    pub fn require_instructor(&self, message: &str) -> Result<(), Response> {
        if self.is_instructor() {
            Ok(())
        } else {
            Err(detail(StatusCode::FORBIDDEN, message))
        }
    }

    /// Refuse anyone but the owner: "Only {owner}, who owns this course, can
    /// {what}."
    pub fn require_owner(&self, what: &str) -> Result<(), Response> {
        if self.is_owner {
            Ok(())
        } else {
            Err(detail(
                StatusCode::FORBIDDEN,
                &format!(
                    "Only {}, who owns this course, can {what}.",
                    self.viewer.owner
                ),
            ))
        }
    }
}

/// The owner is an instructor here; a signed-in person has the role the
/// staff list gives them (instructor everywhere for an admin), or no access
/// (`None`).
fn course_caller(
    course: &Course,
    who: &Who,
    owner: &str,
) -> Result<Option<CourseCaller>, CourseError> {
    Ok(match who {
        Who::Owner => Some(CourseCaller {
            viewer: course_service::viewer(course, owner, owner)?,
            is_owner: true,
        }),
        Who::User(user) => {
            course_service::signed_in_viewer(course, &user.email, owner, user.admin)?.map(
                |viewer| CourseCaller {
                    viewer,
                    is_owner: false,
                },
            )
        }
        Who::Nobody => None,
    })
}

/// A request for a page of the web app rather than for data.
fn is_page(method: &Method, inner: &str) -> bool {
    let first = inner.split('/').next().unwrap_or("");
    method == Method::GET && !["api", "auth", "assets"].contains(&first)
}

fn refuse(page: bool, status: StatusCode, message: &str) -> Response {
    if page {
        let mut response = web::index_page();
        if response.status() == StatusCode::OK {
            *response.status_mut() = status;
        }
        return response;
    }
    detail(status, message)
}

async fn workspace(Extension(opened): Extension<Arc<OpenCourse>>) -> Response {
    match blocking(move || opened.course.info()).await {
        Ok(info) => Json(info).into_response(),
        Err(e) => course_error(e),
    }
}

/// Who this caller is here: the owner, or a signed-in person with their
/// role in this course.
async fn me(Extension(caller): Extension<CourseCaller>) -> Json<Viewer> {
    Json(caller.viewer)
}

/// `GET /api/assets/{name}`: a stored picture or PDF of the course.
///
/// Only names of the shape the app gives assets are served, each with a
/// fixed `Content-Type` decided by its extension (never guessed from the
/// content) and `X-Content-Type-Options: nosniff`, which tells the browser
/// not to guess either. So a file can only ever show as a picture or a PDF,
/// never as a page that could run a script on GraderCraft's address.
async fn asset(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, name)): Path<(String, String)>,
) -> Response {
    let found = tokio::task::spawn_blocking(move || {
        let kind = course_service::asset_type(&name)?;
        let path = course_service::asset(&opened.course, &name)?;
        let bytes = std::fs::read(&path).ok()?;
        Some((kind, bytes))
    })
    .await
    .ok()
    .flatten();
    match found {
        Some((kind, bytes)) => (
            [
                (header::CONTENT_TYPE, kind),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            bytes,
        )
            .into_response(),
        None => detail(StatusCode::NOT_FOUND, "Asset not found."),
    }
}

/// The change feed, as server-sent events: each change as
/// `id: <cursor>` and `data: <event JSON>`, and `: connected` while there
/// is nothing new. `Last-Event-ID` (sent by a reconnecting browser) wins
/// over `?after=`. The feed ends when the course closes or the server stops.
async fn events(
    State(state): State<AppState>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let after = match query.get("after").map(|v| v.parse::<i64>()) {
        None => 0,
        Some(Ok(after)) => after,
        Some(Err(_)) => {
            return crate::workspace_routes::validation(vec![serde_json::json!({
                "type": "int_parsing",
                "loc": ["query", "after"],
                "msg": "Input should be a valid integer, unable to parse string as an integer",
            })]);
        }
    };
    let cursor = match headers.get("last-event-id") {
        None => after,
        Some(value) => match value.to_str().ok().and_then(|v| v.trim().parse().ok()) {
            Some(cursor) => cursor,
            None => return detail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid event cursor."),
        },
    };
    let changes = opened.changes.subscribe();
    let stopping = state.inner.stopping.subscribe();
    let stream = futures_util::stream::unfold(
        (opened, changes, stopping, cursor, false),
        |(opened, mut changes, mut stopping, cursor, waiting)| async move {
            if waiting {
                tokio::select! {
                    _ = changes.changed() => {}
                    _ = stopping.wait_for(|stop| *stop) => {}
                    _ = tokio::time::sleep(HEARTBEAT) => {}
                }
            }
            // The server waits for open connections before it stops, so a feed
            // that went on would keep GraderCraft from ever quitting.
            if opened.is_closed() || *stopping.borrow() {
                return None;
            }
            changes.borrow_and_update();
            let course = opened.clone();
            let batch = blocking(move || course_service::events(&course.course, cursor)).await;
            let (chunk, cursor, waiting) = match batch {
                Ok(batch) if !batch.is_empty() => {
                    let mut chunk = String::new();
                    let mut last = cursor;
                    for event in &batch {
                        last = event.cursor;
                        let data = serde_json::to_string(event).unwrap_or_default();
                        chunk.push_str(&format!("id: {last}\ndata: {data}\n\n"));
                    }
                    (chunk, last, false)
                }
                // A read that failed is retried at the next heartbeat.
                _ => (": connected\n\n".to_string(), cursor, true),
            };
            Some((
                Ok::<_, std::convert::Infallible>(Bytes::from(chunk)),
                (opened, changes, stopping, cursor, waiting),
            ))
        },
    );
    (
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}

/// Run course work off the async threads: it reads and writes files.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CourseError> + Send + 'static,
) -> Result<T, CourseError> {
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| {
        Err(CourseError::Corrupt(format!(
            "The server stopped this work: {e}"
        )))
    })
}

/// A course error in the shape the web app reads.
pub(crate) fn course_error(e: CourseError) -> Response {
    match e {
        CourseError::Database(e) => detail(
            StatusCode::SERVICE_UNAVAILABLE,
            &format!(
                "The course database could not be read or written ({e}), so nothing was saved. \
                 Check that the account running GraderCraft can write the course folder's \
                 .gradercraft folder and every file in it."
            ),
        ),
        other => detail(StatusCode::CONFLICT, &other.to_string()),
    }
}
