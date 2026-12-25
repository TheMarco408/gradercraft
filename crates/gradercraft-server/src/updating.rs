//! What an update must wait for, and holding everything still while the
//! desktop app replaces itself. The list of what runs is
//! `gradercraft_core::activity`; how far an update is, is
//! `gradercraft_core::update_install`.

use crate::AppState;
use crate::server_routes::detail;
use axum::{
    body::{Body, HttpBody},
    extract::{Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use gradercraft_core::activity::Closed;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;
use std::time::Duration;
use tokio::task::JoinHandle;

/// How long the requests being answered may take to finish before an update.
/// Most take milliseconds; one that takes longer (a large upload) is work
/// the person should not lose, so the update is put off instead.
const FINISH_WITHIN: Duration = Duration::from_secs(10);
/// How long open courses may take to close, once nothing works on them.
const CLOSE_WITHIN: Duration = Duration::from_secs(10);

/// What a refused request is told while an update is being installed.
pub(crate) const UPDATING: &str =
    "GraderCraft is being updated and opens again in a moment. Nothing was changed.";

/// The update's own address: it changes no course, and has to answer while
/// an update runs.
const INSTALL: &str = "/api/help/update/install";

/// Requests that can take long, by how their address ends, and what they are
/// called while they run. Only requests that may change something are here.
const SLOW: &[(&str, &str)] = &[
    ("/scans", "A scan is being uploaded"),
    (
        "/canvas/import",
        "Submissions are being imported from Canvas",
    ),
    ("/course-copies/uploads", "A course copy is being opened"),
    ("/open", "A course copy is being opened"),
    ("/move", "A course is being moved"),
    ("/delete", "A course is being deleted"),
    ("/next-term", "A course is being made for the next term"),
    ("/rubric/draft", "The AI is drafting a rubric"),
    ("/assistant/copies", MAKING_COPY),
    (
        "/folder-intake/browse",
        "A window to choose a folder is open",
    ),
];

/// What making an AI assistant's folder is called while it runs.
pub(crate) const MAKING_COPY: &str = "A folder for an AI assistant is being made";

/// What a request to `path` is called while it runs, when it can take long.
fn slow(path: &str) -> Option<&'static str> {
    SLOW.iter()
        .find(|(end, _)| path.ends_with(end))
        .map(|(_, what)| *what)
}

/// List each request that may change something while it is answered, and
/// refuse it (503) while an update is being installed.
///
/// Such a request also runs as a task of its own. Without that, a browser
/// that goes away stops the route halfway, while the file work it started
/// goes on with nobody knowing. Once a request has arrived completely, it is
/// therefore finished and stays listed until then; one that was still
/// arriving (an upload given up) is stopped, as it always was.
pub(crate) async fn track(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    if reads || path == INSTALL {
        return next.run(request).await;
    }
    let Some(doing) = state.inner.activities.admit(slow(path)) else {
        return detail(StatusCode::SERVICE_UNAVAILABLE, UPDATING);
    };
    let arrived = Arc::new(AtomicBool::new(request.body().is_end_stream()));
    let request = note_arrival(request, arrived.clone());
    let mut answering = Answering {
        arrived,
        task: tokio::spawn(async move {
            let _doing = doing;
            next.run(request).await
        }),
    };
    (&mut answering.task)
        .await
        .unwrap_or_else(|e| match e.try_into_panic() {
            // As if the route had not run in a task: the connection ends.
            Ok(panic) => std::panic::resume_unwind(panic),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        })
}

/// Set `arrived` once the request's body has been read to its end.
fn note_arrival(request: Request, arrived: Arc<AtomicBool>) -> Request {
    if arrived.load(Ordering::SeqCst) {
        return request;
    }
    request.map(|body| {
        let end = futures_util::stream::poll_fn(move |_| {
            arrived.store(true, Ordering::SeqCst);
            Poll::Ready(None)
        });
        Body::from_stream(body.into_data_stream().chain(end))
    })
}

/// A request being answered in a task of its own. Dropped when the browser
/// goes away: the task is then stopped only if its request never arrived
/// completely.
struct Answering {
    arrived: Arc<AtomicBool>,
    task: JoinHandle<Response>,
}

impl Drop for Answering {
    fn drop(&mut self) {
        if !self.arrived.load(Ordering::SeqCst) {
            self.task.abort();
        }
    }
}

/// While this is kept, no request can change anything and no course is open.
/// Dropping it lets everything go on: courses open again when asked for.
pub struct Paused {
    _closed: Closed,
}

impl AppState {
    /// What is running now and an update would interrupt, in words for the
    /// person. Only open courses are looked at: nothing runs in others.
    pub async fn busy(&self) -> Vec<String> {
        let mut found = self.inner.activities.running();
        if self.inner.courses.makes_feedback().await {
            found.push("Feedback PDFs are being made".into());
        }
        found
    }

    /// Hold everything still for an update, or say what is still running.
    ///
    /// New changes are refused first, then the requests being answered
    /// finish, and only then is it checked that nothing else runs: so no
    /// work can start between the check and the update. When something does
    /// run, or a request takes too long, everything goes on as before.
    pub async fn pause_for_update(&self) -> Result<Paused, Vec<String>> {
        self.pause_within(FINISH_WITHIN, CLOSE_WITHIN).await
    }

    /// [`AppState::pause_for_update`], with its longest waits.
    async fn pause_within(&self, finish: Duration, close: Duration) -> Result<Paused, Vec<String>> {
        let other = |what: &str| vec![what.to_string()];
        let closed = self
            .inner
            .activities
            .close()
            .ok_or_else(|| other("Another update"))?;
        let waited = tokio::task::spawn_blocking(move || {
            let finished = closed.wait_for_requests(finish);
            (closed, finished)
        })
        .await;
        let Ok((closed, finished)) = waited else {
            return Err(other("A change is being saved"));
        };
        let mut busy = self.busy().await;
        if !finished && busy.is_empty() {
            busy = other("A change is being saved");
        }
        if !busy.is_empty() {
            return Err(busy);
        }
        // Lets go of each course's files and lock, once nothing works on it.
        match tokio::time::timeout(close, self.inner.courses.close_all()).await {
            Ok(()) => Ok(Paused { _closed: closed }),
            Err(_) => Err(other("A course is still being closed")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_requests_are_named() {
        for (path, what) in [
            (
                "/courses/c/api/assignments/a/scans",
                Some("A scan is being uploaded"),
            ),
            ("/api/workspaces/c/move", Some("A course is being moved")),
            (
                "/api/course-copies/uploads/u/open",
                Some("A course copy is being opened"),
            ),
            ("/courses/c/api/assignments/a/scans/b/process", None),
            ("/courses/c/api/assignments/a", None),
        ] {
            assert_eq!(slow(path), what, "{path}");
        }
    }
}
