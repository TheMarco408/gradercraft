//! GraderCraft's local HTTP server: the API the web and desktop apps call,
//! and the built web app itself, served from inside the executable.
//!
//! Every route here must exist, with the same method and response shape, in
//! `contract/openapi.json`, the API the web app is built against.
//! `tests/contract.rs` checks that.

mod ai_routes;
mod answer_key_routes;
mod assignment_folder_routes;
mod assignment_routes;
mod assistant_routes;
mod auth_routes;
mod canvas_routes;
pub mod contract;
mod course_copy_routes;
mod course_routes;
mod course_storage_routes;
mod draft_routes;
mod facts;
mod feedback_worker;
mod folder_routes;
mod guard;
mod help_routes;
mod outline_routes;
mod roster_routes;
mod scan_routes;
mod scan_worker;
mod server_routes;
pub mod session;
mod settings_routes;
mod setup_routes;
mod staff_routes;
pub mod startup;
mod submission_routes;
mod template_routes;
pub mod updating;
mod web;
mod workspace_routes;

use axum::Router;
use gradercraft_core::accounts::Throttle;
use gradercraft_core::activity::Activities;
use gradercraft_core::ai_setup::{AiSetup, SystemWeb, Web};
use gradercraft_core::canvas::client::{CanvasWeb, SystemCanvasWeb};
use gradercraft_core::canvas::setup::CanvasSetup;
use gradercraft_core::key_store::KeyStore;
use gradercraft_core::owner::{self, LinkCodes, OwnerRun};
use gradercraft_core::registry::{Registry, RegistryError};
use gradercraft_core::settings::ServerSettings;
use gradercraft_core::update_install::UpdateInstaller;
use gradercraft_core::updates::Updates;
use std::sync::Arc;
use tokio::sync::Notify;

pub use facts::request_facts;
pub use folder_routes::FolderWindow;

/// What every route can reach.
#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<Inner>,
}

pub struct Inner {
    /// The registry's lasting server id.
    pub server_id: String,
    /// The list of courses this server knows.
    pub registry: Registry,
    /// The code stamp this server started with.
    pub code: String,
    /// Notified when the person at this computer presses Quit. `None` when
    /// this server cannot be stopped from the browser.
    pub shutdown: Option<Arc<Notify>>,
    /// Set to true when the server starts to stop: change feeds, which
    /// otherwise stay open for ever, then end.
    pub stopping: tokio::sync::watch::Sender<bool>,
    /// The courses opened so far, kept open until the server stops.
    pub courses: course_routes::OpenCourses,
    /// The computer account running this server: the owner of every course.
    pub owner: String,
    /// Sign-in settings. Default: sign-in off.
    pub settings: ServerSettings,
    /// The slow-down of repeated wrong passwords.
    pub throttle: Throttle,
    /// Password hashing (Argon2id, 19 MiB each) at once: every sign-in
    /// hashes, even for an unknown email, so a flood of them must queue
    /// instead of taking the computer's memory.
    pub password_checks: tokio::sync::Semaphore,
    /// Shows the folder window behind every Browse… button.
    pub folder_window: FolderWindow,
    /// This computer's password store.
    pub keys: Arc<dyn KeyStore>,
    /// Which AI may be used, and on what terms.
    pub ai: AiSetup,
    /// The connection to Canvas.
    pub canvas: CanvasSetup,
    /// Whether a newer GraderCraft is published.
    pub updates: Updates,
    /// Installs a newer GraderCraft, when the desktop app says how.
    pub installer: UpdateInstaller,
    /// What is running now, so that an update interrupts nothing.
    pub activities: Activities,
    /// Course copies being saved, and uploaded ones waiting to be opened.
    pub copies: course_copy_routes::CourseCopies,
    /// The one-time codes already used to get the owner cookie, so each
    /// works once (see `gradercraft_core::owner`).
    pub owner_links: LinkCodes,
    /// This run's owner cookies: their random run id, kept in memory only,
    /// so a cookie ends when the server stops (see `gradercraft_core::owner`).
    pub owner_run: OwnerRun,
    /// Whether an AI assistant is fenced on this system; when it is not,
    /// the teacher must confirm before a folder is made for one.
    pub assistant_fenced: bool,
}

/// What the server uses outside its own folder: tests give stand-ins, so
/// they never touch the person's password store or the network.
pub struct Outside {
    pub keys: Arc<dyn KeyStore>,
    pub web: Box<dyn Web>,
    pub canvas: Box<dyn CanvasWeb>,
    /// Asks whether a newer GraderCraft is published.
    pub releases: Box<dyn Web>,
    /// Whether an AI assistant is fenced on this system (see
    /// `gradercraft_core::assistant::assistant_is_fenced`); tests choose.
    pub assistant_fenced: bool,
}

impl Outside {
    /// This computer's own.
    pub fn system() -> Self {
        Self {
            keys: gradercraft_core::key_store::system().into(),
            web: Box::new(SystemWeb::default()),
            canvas: Box::new(SystemCanvasWeb::default()),
            releases: Box::new(SystemWeb::default()),
            assistant_fenced: gradercraft_core::assistant::assistant_is_fenced(),
        }
    }
}

/// How many passwords are hashed at once (see `Inner::password_checks`).
pub const PASSWORD_CHECKS_AT_ONCE: usize = 4;

impl AppState {
    /// A server with these sign-in settings.
    pub fn new(
        registry: Registry,
        code: String,
        shutdown: Option<Arc<Notify>>,
        settings: ServerSettings,
        outside: Outside,
    ) -> Result<Self, RegistryError> {
        let home = registry.home().to_path_buf();
        let activities = Activities::default();
        Ok(Self {
            inner: Arc::new(Inner {
                server_id: registry.id()?,
                registry,
                code,
                shutdown,
                stopping: tokio::sync::watch::Sender::new(false),
                courses: course_routes::OpenCourses::new(activities.clone()),
                activities,
                owner: gradercraft_core::course_service::current_account(),
                settings,
                throttle: Throttle::default(),
                password_checks: tokio::sync::Semaphore::new(PASSWORD_CHECKS_AT_ONCE),
                folder_window: FolderWindow::default(),
                ai: AiSetup::new(&home, outside.keys.clone(), outside.web, |name| {
                    std::env::var(name).ok()
                }),
                canvas: CanvasSetup::new(&home, outside.keys.clone(), outside.canvas),
                updates: Updates::new(outside.releases),
                installer: UpdateInstaller::default(),
                keys: outside.keys,
                copies: course_copy_routes::CourseCopies::new(&home)
                    .map_err(|e| RegistryError::Folder(home, e))?,
                // Codes made before this moment are refused: they may have
                // been used on an earlier run.
                owner_links: LinkCodes::new(owner::unix_now_ms()),
                // A new random run id: owner cookies of earlier runs fail.
                owner_run: OwnerRun::new(),
                assistant_fenced: outside.assistant_fenced,
            }),
        })
    }

    /// A new one-time link that gives the browser opening it the owner
    /// cookie, for this server at `origin` (`http://127.0.0.1:8100`). It works
    /// once, for one minute, by this server's own clock. `None` when the
    /// server has no usable key.
    pub fn owner_link(&self, origin: &str) -> Option<String> {
        let key = &self.inner.settings.session_key;
        owner::new_link_code(key, self.inner.owner_links.now_ms())
            .map(|code| owner::link(origin, &code))
    }

    /// A new owner cookie value for this run, as the one-time link gives
    /// it. `None` when the server has no usable key.
    pub fn owner_cookie_value(&self) -> Option<String> {
        let key = &self.inner.settings.session_key;
        self.inner
            .owner_run
            .seal(key, gradercraft_core::accounts::unix_now())
    }
}

/// The routes implemented so far, as `(METHOD, path)` in the contract's
/// spelling. Keep in step with [`router`].
pub const ROUTES: &[(&str, &str)] = &[
    ("GET", "/auth/me"),
    ("POST", "/auth/logout"),
    // The one-time link that gives the owner's browser the owner cookie.
    ("GET", "/auth/owner"),
    // Local accounts.
    ("POST", "/auth/login"),
    ("POST", "/auth/invite"),
    ("POST", "/api/invites"),
    ("GET", "/api/server"),
    // The proof that this server holds its home's key, for the desktop app.
    ("GET", "/api/server/proof"),
    ("POST", "/api/server/quit"),
    // Folders on this computer.
    ("POST", "/api/folder-intake/browse"),
    ("POST", "/api/folder-intake/scan"),
    ("POST", "/api/folder-intake/file"),
    // An assignment kept as a folder, and its answer key taken back.
    ("POST", "/api/assignments/{assignment_id}/folder"),
    ("GET", "/api/assignments/{assignment_id}/folder.zip"),
    (
        "POST",
        "/api/assignments/{assignment_id}/answer-import/folder/preview",
    ),
    ("GET", "/api/workspaces"),
    ("POST", "/api/workspaces"),
    ("PUT", "/api/workspaces/{workspace_id}"),
    ("DELETE", "/api/workspaces/{workspace_id}"),
    ("POST", "/api/workspaces/{workspace_id}/delete"),
    ("GET", "/api/workspaces/{workspace_id}/freed-space"),
    ("POST", "/api/workspaces/{workspace_id}/move"),
    ("POST", "/api/workspaces/{workspace_id}/next-term"),
    // Course copies: saved and downloaded, uploaded and opened.
    ("POST", "/api/workspaces/{workspace_id}/copies"),
    ("GET", "/api/course-copies/{job_id}"),
    ("GET", "/api/course-copies/{job_id}/file"),
    ("POST", "/api/course-copies/uploads"),
    ("POST", "/api/course-copies/uploads/{upload_id}/open"),
    // Where courses are kept.
    ("GET", "/api/course-storage"),
    ("PUT", "/api/course-storage"),
    ("POST", "/api/course-storage/check"),
    ("POST", "/api/course-storage/suggest"),
    // Help: this computer, and what a course takes.
    ("GET", "/api/help/computer"),
    ("GET", "/api/help/health"),
    ("GET", "/api/help/courses-folder"),
    ("POST", "/api/help/courses-folder/show"),
    ("GET", "/api/help/update"),
    ("POST", "/api/help/update"),
    ("GET", "/api/help/update/install"),
    ("POST", "/api/help/update/install"),
    ("GET", "/api/help/courses/{workspace_id}/storage"),
    ("POST", "/api/help/courses/{workspace_id}/show-folder"),
    // Under /courses/{workspace_id}/.
    ("GET", "/api/workspace"),
    ("GET", "/api/me"),
    ("GET", "/api/events"),
    ("GET", "/api/assets/{name}"),
    // Setup, under /courses/{workspace_id}/.
    ("GET", "/api/setup/health"),
    ("GET", "/api/setup/ai"),
    ("PUT", "/api/setup/ai/provider"),
    ("PUT", "/api/setup/ai/handwriting"),
    ("DELETE", "/api/setup/ai/consent"),
    ("POST", "/api/setup/ai/services"),
    ("POST", "/api/setup/ai/providers/{name}/test"),
    ("DELETE", "/api/setup/ai/providers/{name}/key"),
    ("DELETE", "/api/setup/ai/providers/{name}"),
    // Assignments, under /courses/{workspace_id}/.
    ("GET", "/api/assignments"),
    ("POST", "/api/assignments"),
    ("PUT", "/api/assignments/{assignment_id}"),
    ("DELETE", "/api/assignments/{assignment_id}"),
    ("POST", "/api/assignments/{assignment_id}/duplicate"),
    // The roster, under /courses/{workspace_id}/.
    ("GET", "/api/roster"),
    ("POST", "/api/roster/students"),
    ("PUT", "/api/roster/students/{student_id}"),
    ("DELETE", "/api/roster/students/{student_id}"),
    ("POST", "/api/roster/import/preview"),
    ("POST", "/api/roster/import"),
    // The assignment editor's drafts, under /courses/{workspace_id}/.
    ("POST", "/api/drafts/preview"),
    ("POST", "/api/drafts/edit"),
    ("POST", "/api/drafts/balance-points"),
    ("POST", "/api/drafts/layout"),
    ("POST", "/api/drafts/pdf"),
    // Printed PDFs, templates and question pictures.
    ("GET", "/api/assignments/{assignment_id}/pdf"),
    ("GET", "/api/assignments/{assignment_id}/blank-pdf"),
    ("GET", "/api/assignments/{assignment_id}/template"),
    ("PUT", "/api/assignments/{assignment_id}/template"),
    ("POST", "/api/assignments/{assignment_id}/template/generate"),
    ("POST", "/api/assignments/from-template"),
    ("POST", "/api/assignments/from-folder-key"),
    ("POST", "/api/question-images"),
    ("POST", "/api/formula-sheets"),
    // Where each question sits on its template.
    ("GET", "/api/assignments/{assignment_id}/outline"),
    ("PUT", "/api/assignments/{assignment_id}/outline"),
    (
        "POST",
        "/api/assignments/{assignment_id}/outline/area-check",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/outline/find-areas",
    ),
    ("GET", "/api/assignments/{assignment_id}/outline/overlay"),
    ("POST", "/api/assignments/{assignment_id}/outline/recut"),
    // The answer key, read and written.
    ("GET", "/api/assignment-summaries"),
    ("GET", "/api/assignments/{assignment_id}/qa"),
    ("GET", "/api/assignments/{assignment_id}/source"),
    ("GET", "/api/assignments/{assignment_id}/answer-fields"),
    ("GET", "/api/assignments/{assignment_id}/key-check"),
    ("GET", "/api/assignments/{assignment_id}/statistics"),
    ("PUT", "/api/assignments/{assignment_id}/answer-key"),
    (
        "PUT",
        "/api/assignments/{assignment_id}/questions/{question_id}/rubric",
    ),
    ("POST", "/api/assignments/{assignment_id}/versions"),
    (
        "DELETE",
        "/api/assignments/{assignment_id}/versions/{version}",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/answer-import/preview",
    ),
    // Staff, and who grades which question.
    ("GET", "/api/staff"),
    ("POST", "/api/staff"),
    ("PUT", "/api/staff/role"),
    ("POST", "/api/staff/remove"),
    (
        "GET",
        "/api/assignments/{assignment_id}/question-assignments",
    ),
    (
        "PUT",
        "/api/assignments/{assignment_id}/question-assignments",
    ),
    // What to look at before handing back.
    ("GET", "/api/assignments/{assignment_id}/needs-look"),
    // Whether the assignment can be handed back.
    ("GET", "/api/assignments/{assignment_id}/hand-back-check"),
    // Regrade requests, and changes waiting for an instructor.
    ("GET", "/api/assignments/{assignment_id}/regrade-requests"),
    (
        "POST",
        "/api/assignments/{assignment_id}/regrade-requests/{request_id}/resolve",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/regrade-requests/{request_id}/deny",
    ),
    ("GET", "/api/assignments/{assignment_id}/change-requests"),
    (
        "POST",
        "/api/assignments/{assignment_id}/change-requests/{request_id}/{decision}",
    ),
    // Another student suggested for a paper, waiting for an instructor.
    (
        "GET",
        "/api/assignments/{assignment_id}/student-suggestions",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/student-suggestions/{suggestion_id}/{decision}",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/student-suggestions",
    ),
    // Course settings and assignment styles, under /courses/{workspace_id}/.
    // Style `preview` and `pages` wait for the PDF generator.
    ("GET", "/api/course/checks"),
    ("PATCH", "/api/course/checks"),
    ("GET", "/api/course/points"),
    ("PATCH", "/api/course/points"),
    ("GET", "/api/assignment-styles"),
    ("POST", "/api/assignment-styles"),
    ("GET", "/api/assignment-styles/starter-header"),
    ("POST", "/api/assignment-styles/import"),
    ("POST", "/api/assignment-styles/pages"),
    ("POST", "/api/assignment-styles/preview"),
    ("PUT", "/api/assignment-styles/{style_id}"),
    ("DELETE", "/api/assignment-styles/{style_id}"),
    ("GET", "/api/assignment-styles/{style_id}/export"),
    // Scan intake, under /courses/{workspace_id}/.
    ("GET", "/api/assignments/{assignment_id}/scans"),
    ("POST", "/api/assignments/{assignment_id}/scans"),
    (
        "DELETE",
        "/api/assignments/{assignment_id}/scans/{batch_id}",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/scans/{batch_id}/pdf",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/scans/{batch_id}/pages/{page_number}",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/scans/{batch_id}/remove",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/scans/{batch_id}/restore",
    ),
    // Splitting a scan and making its submissions.
    (
        "POST",
        "/api/assignments/{assignment_id}/scans/{batch_id}/analyze",
    ),
    (
        "PUT",
        "/api/assignments/{assignment_id}/scans/{batch_id}/groups",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/scans/{batch_id}/process",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/scans/{batch_id}/arrange",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/scans/{batch_id}/arrange/undo",
    ),
    ("GET", "/api/jobs"),
    // Submissions, grading and feedback PDFs.
    ("GET", "/api/assignments/{assignment_id}/submissions"),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/questions",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/answers",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}",
    ),
    (
        "PUT",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}/regrade-requests",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/document",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/pdf",
    ),
    (
        "PUT",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/student",
    ),
    (
        "PUT",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/late",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/boxes",
    ),
    (
        "PUT",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/boxes",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/places",
    ),
    ("POST", "/api/assignments/{assignment_id}/submissions/match"),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/removal",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/remove",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/feedback",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/removed-submissions",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/removed-submissions/{submission_id}/restore",
    ),
    ("GET", "/api/assignments/{assignment_id}/feedback"),
    ("POST", "/api/jobs/{assignment_id}/{submission_id}/retry"),
    // Canvas, under /courses/{workspace_id}/.
    ("GET", "/api/canvas"),
    ("PUT", "/api/canvas"),
    ("DELETE", "/api/canvas"),
    ("GET", "/api/canvas/courses"),
    ("GET", "/api/canvas/courses/{course_id}/assignments"),
    ("GET", "/api/assignments/{assignment_id}/canvas/grades"),
    (
        "POST",
        "/api/assignments/{assignment_id}/canvas/gradebook/columns",
    ),
    ("POST", "/api/assignments/{assignment_id}/canvas/gradebook"),
    // The teacher's own AI assistant, and a key filled in by hand.
    (
        "POST",
        "/api/assignments/{assignment_id}/answer-import/handwritten/key-folder",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/answer-import/key-folders/{name}/preview",
    ),
    ("GET", "/api/assistant/new-assignments"),
    ("POST", "/api/assistant/new-assignments"),
    ("DELETE", "/api/assistant/new-assignments/{name}"),
    ("POST", "/api/assistant/new-assignments/{name}/review"),
    ("GET", "/api/assignments/{assignment_id}/assistant"),
    (
        "GET",
        "/api/assignments/{assignment_id}/assistant/leftovers",
    ),
    ("POST", "/api/assignments/{assignment_id}/assistant/copies"),
    (
        "DELETE",
        "/api/assignments/{assignment_id}/assistant/copies",
    ),
    (
        "DELETE",
        "/api/assignments/{assignment_id}/assistant/copies/{name}",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/assistant/copies/{name}/merge",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/assistant/copies/{name}/merge",
    ),
    (
        "GET",
        "/api/assignments/{assignment_id}/assistant/copies/{name}/suggestions",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/assistant/copies/{name}/suggestions/{suggestion_id}/accept",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/assistant/copies/{name}/suggestions/{suggestion_id}/dismiss",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/assistant/key-folders",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/assistant/key-folders/use",
    ),
    ("POST", "/api/assignments/{assignment_id}/agent-grades"),
    // Work done with AI.
    ("GET", "/api/assignments/{assignment_id}/read-answers/plan"),
    ("GET", "/api/assignments/{assignment_id}/read-answers"),
    ("POST", "/api/assignments/{assignment_id}/read-answers"),
    ("DELETE", "/api/assignments/{assignment_id}/read-answers"),
    (
        "POST",
        "/api/assignments/{assignment_id}/read-answers/cancel",
    ),
    ("GET", "/api/assignments/{assignment_id}/ai-drafts/plan"),
    ("GET", "/api/assignments/{assignment_id}/ai-drafts"),
    ("POST", "/api/assignments/{assignment_id}/ai-drafts"),
    ("DELETE", "/api/assignments/{assignment_id}/ai-drafts"),
    ("POST", "/api/assignments/{assignment_id}/ai-drafts/cancel"),
    (
        "GET",
        "/api/assignments/{assignment_id}/questions/{question_id}/rubric/draft/plan",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/questions/{question_id}/rubric/draft",
    ),
    (
        "POST",
        "/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}/ai-review",
    ),
    ("GET", "/api/assignments/{assignment_id}/canvas/post"),
    ("POST", "/api/assignments/{assignment_id}/canvas/post"),
    (
        "POST",
        "/api/assignments/{assignment_id}/canvas/post/cancel",
    ),
    ("GET", "/api/assignments/{assignment_id}/canvas/import"),
    ("POST", "/api/assignments/{assignment_id}/canvas/import"),
    ("DELETE", "/api/assignments/{assignment_id}/canvas/import"),
    // How an assignment's scans split.
    ("GET", "/api/assignments/{assignment_id}/scan-setup"),
    ("PATCH", "/api/assignments/{assignment_id}/scan-setup"),
];

/// Mark every response `X-Content-Type-Options: nosniff`, so the browser
/// takes each file as the `Content-Type` the server gives (a PDF, a PNG,
/// JSON) and never guesses another from its content. Without it, a scanned
/// "PDF" or feedback file that is really an HTML page could be shown as a
/// page on GraderCraft's own address.
async fn no_sniffing(mut response: axum::response::Response) -> axum::response::Response {
    response.headers_mut().insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        axum::http::HeaderValue::from_static("nosniff"),
    );
    response
}

/// The whole app: API routes first, then the web app as the fallback, all
/// behind the guard. Every response, the guard's refusals too, is marked
/// `nosniff` ([`no_sniffing`]).
pub fn router(state: AppState) -> Router {
    Router::new()
        .merge(auth_routes::routes())
        .merge(server_routes::routes())
        .merge(folder_routes::routes())
        .merge(workspace_routes::routes())
        .merge(course_copy_routes::routes())
        .merge(course_storage_routes::routes())
        .merge(help_routes::routes())
        .merge(course_routes::routes(state.clone()))
        .merge(web::routes())
        // Inside the guard: a request it refuses is never listed.
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            updating::track,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            guard::guard,
        ))
        .layer(axum::middleware::map_response(no_sniffing))
        .with_state(state)
}
