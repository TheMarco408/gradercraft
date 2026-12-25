//! The background thread that does the slow work on scans, one job at a time
//! for the whole server: each job already uses every processor core.

use crate::course_routes::OpenCourse;
use gradercraft_core::activity::{Activities, Doing};
use gradercraft_core::scans::jobs::ScanJob;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

/// A job, its course, and its place on the list of what is running, which it
/// keeps from when it is queued until it is done.
type Work = (Arc<OpenCourse>, ScanJob, Doing);

/// The worker's queue. Its thread starts with the first job and ends with
/// the server; jobs it left are found again when their course is opened.
#[derive(Clone)]
pub struct ScanWorker {
    activities: Activities,
    queue: Arc<OnceLock<Mutex<Sender<Work>>>>,
}

/// What a job is called while it waits or runs.
fn name(job: &ScanJob) -> &'static str {
    match job {
        ScanJob::Analyze { .. } | ScanJob::Process { .. } => "Scans are being processed",
        ScanJob::Recut { .. } => "Answers are being cut out of the scans again",
        ScanJob::FindAreas { .. } => "Answer areas are being found",
    }
}

impl ScanWorker {
    /// A worker that lists its jobs in `activities`.
    pub fn new(activities: Activities) -> Self {
        Self {
            activities,
            queue: Arc::default(),
        }
    }

    pub fn add(&self, course: Arc<OpenCourse>, job: ScanJob) {
        let doing = self.activities.begin(name(&job));
        let queue = self.queue.get_or_init(|| {
            let (sender, receiver) = channel();
            std::thread::spawn(move || work(&receiver));
            Mutex::new(sender)
        });
        let queue = queue.lock().unwrap_or_else(|e| e.into_inner());
        if queue.send((course, job, doing)).is_err() {
            eprintln!("The scan worker stopped. Restart GraderCraft to go on.");
        }
    }
}

fn work(jobs: &Receiver<Work>) {
    for (course, job, doing) in jobs {
        // A crash in one job must not end the others.
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| course.run_job(&job)));
        if done.is_err() {
            eprintln!("A scan job stopped unexpectedly.");
        }
        drop(doing);
    }
}
