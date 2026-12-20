//! The background thread that does the slow work on scans, one job at a time
//! for the whole server: each job already uses every processor core.

use crate::course_routes::OpenCourse;
use gradercraft_core::scans::jobs::ScanJob;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

type Work = (Arc<OpenCourse>, ScanJob);

/// The worker's queue. Its thread starts with the first job and ends with
/// the server; jobs it left are found again when their course is opened.
#[derive(Clone, Default)]
pub struct ScanWorker {
    queue: Arc<OnceLock<Mutex<Sender<Work>>>>,
}

impl ScanWorker {
    pub fn add(&self, course: Arc<OpenCourse>, job: ScanJob) {
        let queue = self.queue.get_or_init(|| {
            let (sender, receiver) = channel();
            std::thread::spawn(move || work(&receiver));
            Mutex::new(sender)
        });
        let queue = queue.lock().unwrap_or_else(|e| e.into_inner());
        if queue.send((course, job)).is_err() {
            eprintln!("The scan worker stopped. Restart GraderCraft to go on.");
        }
    }
}

fn work(jobs: &Receiver<Work>) {
    for (course, job) in jobs {
        // A crash in one job must not end the others.
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| course.run_job(&job)));
        if done.is_err() {
            eprintln!("A scan job stopped unexpectedly.");
        }
    }
}
