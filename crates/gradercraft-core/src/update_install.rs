//! Installing an update from inside GraderCraft: whether this GraderCraft
//! can, whether it may now, and how far it is.
//!
//! Only the desktop app can replace itself. It says how with
//! [`UpdateInstaller::set`]; without that (`gradercraft serve`, or an app
//! that cannot be replaced) updating is unavailable. The downloading, the
//! signature check and the installing are the desktop app's; it reports each
//! step through the [`InstallRun`] it is given.

use serde::Serialize;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// Where an update is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallStatus {
    /// None was started.
    #[default]
    Idle,
    Downloading,
    /// Downloaded and checked; GraderCraft closes and opens again.
    Installing,
    /// The last one failed; another may be started.
    Failed,
}

/// How far an update is.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
struct Progress {
    status: InstallStatus,
    /// The version being installed, once known.
    version: Option<String>,
    downloaded: u64,
    total: Option<u64>,
    /// Why the last update failed; empty otherwise.
    message: String,
}

/// The contract's `UpdateInstall`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateInstall {
    /// Whether this GraderCraft can replace itself.
    pub available: bool,
    #[serde(flatten)]
    progress: Progress,
    /// What is running now and would be interrupted.
    pub busy: Vec<String>,
}

impl UpdateInstall {
    pub fn status(&self) -> InstallStatus {
        self.progress.status
    }

    /// Why the last update failed; empty otherwise.
    pub fn message(&self) -> &str {
        &self.progress.message
    }
}

/// Why an update was not started, in words for the person.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum InstallRefused {
    #[error(
        "This GraderCraft cannot update itself. Download the new version and install it by hand."
    )]
    Unavailable,
    #[error("An update is already being installed.")]
    Running,
    #[error("{}", still_busy(.0))]
    Busy(Vec<String>),
}

/// Says that an update has to wait for `busy`.
pub fn still_busy(busy: &[String]) -> String {
    format!(
        "GraderCraft can update when this is finished: {}.",
        busy.join("; ")
    )
}

/// Starts an update and returns at once, leaving the work to a task or thread.
type Start = dyn Fn(InstallRun) + Send + Sync;

/// The update of this running GraderCraft: at most one at a time.
#[derive(Default)]
pub struct UpdateInstaller {
    start: OnceLock<Box<Start>>,
    progress: Arc<Mutex<Progress>>,
}

fn held(progress: &Mutex<Progress>) -> MutexGuard<'_, Progress> {
    progress.lock().unwrap_or_else(|e| e.into_inner())
}

impl UpdateInstaller {
    /// Install updates with `start`, which must return at once and do its
    /// work in the background. Only the first call counts.
    pub fn set(&self, start: impl Fn(InstallRun) + Send + Sync + 'static) {
        let _ = self.start.set(Box::new(start));
    }

    /// How far an update is, beside what is running now.
    pub fn state(&self, busy: Vec<String>) -> UpdateInstall {
        UpdateInstall {
            available: self.start.get().is_some(),
            progress: held(&self.progress).clone(),
            busy,
        }
    }

    /// Start an update, unless one runs or `busy` names work it would
    /// interrupt. Of two callers at the same moment, one starts it.
    pub fn begin(&self, busy: Vec<String>) -> Result<UpdateInstall, InstallRefused> {
        let start = self.start.get().ok_or(InstallRefused::Unavailable)?;
        {
            // Checked and marked under one lock, so two cannot both start.
            let mut progress = held(&self.progress);
            if matches!(
                progress.status,
                InstallStatus::Downloading | InstallStatus::Installing
            ) {
                return Err(InstallRefused::Running);
            }
            if !busy.is_empty() {
                return Err(InstallRefused::Busy(busy));
            }
            *progress = Progress {
                status: InstallStatus::Downloading,
                ..Progress::default()
            };
        }
        start(InstallRun {
            progress: self.progress.clone(),
        });
        Ok(self.state(busy))
    }
}

/// One update under way, for the program that does it. When it is dropped
/// before it failed or the program closed, the update counts as failed, so a
/// crash in it never leaves an update that seems to run for ever.
pub struct InstallRun {
    progress: Arc<Mutex<Progress>>,
}

impl InstallRun {
    /// The version to be installed is known.
    pub fn found(&self, version: &str) {
        held(&self.progress).version = Some(version.into());
    }

    /// `more` bytes arrived, of `total` when that is known.
    pub fn received(&self, more: u64, total: Option<u64>) {
        let mut progress = held(&self.progress);
        progress.downloaded += more;
        progress.total = total;
    }

    /// The download is complete and its signature is right.
    pub fn installing(&self) {
        held(&self.progress).status = InstallStatus::Installing;
    }

    /// It ended without installing anything, and why, for the person.
    pub fn failed(self, why: impl Into<String>) {
        self.fail(why.into());
    }

    fn fail(&self, why: String) {
        let mut progress = held(&self.progress);
        progress.status = InstallStatus::Failed;
        progress.message = why;
    }
}

impl Drop for InstallRun {
    fn drop(&mut self) {
        if held(&self.progress).status != InstallStatus::Failed {
            self.fail("The update stopped unexpectedly. Try again.".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// An installer that keeps each run it is given, as if it went on.
    fn installer() -> (Arc<UpdateInstaller>, Arc<Mutex<Vec<InstallRun>>>) {
        let installer = Arc::new(UpdateInstaller::default());
        let runs = Arc::new(Mutex::new(Vec::new()));
        let kept = runs.clone();
        installer.set(move |run| kept.lock().unwrap().push(run));
        (installer, runs)
    }

    #[test]
    fn without_an_installer_updating_is_unavailable() {
        let none = UpdateInstaller::default();
        assert!(!none.state(Vec::new()).available);
        assert_eq!(none.begin(Vec::new()), Err(InstallRefused::Unavailable));
        assert_eq!(none.state(Vec::new()).status(), InstallStatus::Idle);
    }

    #[test]
    fn many_at_once_start_one_update() {
        let started = Arc::new(AtomicUsize::new(0));
        let (installer, _runs) = installer();
        std::thread::scope(|scope| {
            for _ in 0..16 {
                scope.spawn(|| {
                    if installer.begin(Vec::new()).is_ok() {
                        started.fetch_add(1, Ordering::SeqCst);
                    }
                });
            }
        });
        assert_eq!(started.load(Ordering::SeqCst), 1);
        assert_eq!(installer.begin(Vec::new()), Err(InstallRefused::Running));
    }

    #[test]
    fn progress_is_shown_and_a_failed_update_may_be_tried_again() {
        let (installer, runs) = installer();
        let begun = installer.begin(Vec::new()).unwrap();
        assert_eq!(begun.status(), InstallStatus::Downloading);
        let run = runs.lock().unwrap().pop().unwrap();
        run.found("1.2.3");
        run.received(10, Some(30));
        run.received(5, Some(30));
        assert_eq!(
            serde_json::to_value(installer.state(vec!["Busy".into()])).unwrap(),
            serde_json::json!({
                "available": true, "status": "downloading", "version": "1.2.3",
                "downloaded": 15, "total": 30, "message": "", "busy": ["Busy"],
            })
        );
        run.installing();
        assert_eq!(installer.begin(Vec::new()), Err(InstallRefused::Running));
        run.failed("No internet.");
        let state = installer.state(Vec::new());
        assert_eq!(
            (state.status(), state.message()),
            (InstallStatus::Failed, "No internet.")
        );
        // The next one starts from nothing.
        let again = installer.begin(Vec::new()).unwrap();
        assert_eq!(again.message(), "");
        assert_eq!(again.progress.downloaded, 0);
        // Its work panicked or was dropped.
        runs.lock().unwrap().clear();
        assert_eq!(installer.state(Vec::new()).status(), InstallStatus::Failed);
    }

    #[test]
    fn running_work_is_named_in_the_refusal_and_nothing_starts() {
        let (installer, runs) = installer();
        let refused = installer
            .begin(vec![
                "Scans are being processed".into(),
                "Grades are being sent to Canvas".into(),
            ])
            .unwrap_err();
        assert_eq!(
            refused.to_string(),
            "GraderCraft can update when this is finished: Scans are being processed; \
             Grades are being sent to Canvas."
        );
        assert!(runs.lock().unwrap().is_empty());
        assert_eq!(installer.state(Vec::new()).status(), InstallStatus::Idle);
    }
}
