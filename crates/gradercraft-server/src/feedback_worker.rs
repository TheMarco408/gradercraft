//! The background thread that makes feedback PDFs, one at a time for the
//! whole server, taking turns between the open courses.

use crate::course_routes::OpenCourse;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

/// How often a course is asked for work: a PDF waits a few seconds after the
/// last grade change anyway.
const PAUSE: Duration = Duration::from_millis(500);
/// How long a course that could not be read is left alone.
const REST: Duration = Duration::from_secs(30);

struct Served {
    course: Weak<OpenCourse>,
    rest_until: Option<Instant>,
}

#[derive(Clone, Default)]
pub struct FeedbackWorker {
    courses: Arc<Mutex<Vec<Served>>>,
    started: Arc<OnceLock<()>>,
}

impl FeedbackWorker {
    /// Make this course's PDFs until it is closed.
    pub fn add(&self, course: &Arc<OpenCourse>) {
        self.courses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Served {
                course: Arc::downgrade(course),
                rest_until: None,
            });
        self.started.get_or_init(|| {
            // Ends with the server, which holds the other reference.
            let courses = Arc::downgrade(&self.courses);
            std::thread::spawn(move || {
                while let Some(courses) = courses.upgrade() {
                    let worked = pass(&courses);
                    drop(courses);
                    if !worked {
                        std::thread::sleep(PAUSE);
                    }
                }
            });
        });
    }
}

impl FeedbackWorker {
    /// Whether this course is left alone for now, because it could not be
    /// read: its PDFs then wait, and nothing should wait for them.
    pub fn rests(&self, course: &Arc<OpenCourse>) -> bool {
        let courses = self.courses.lock().unwrap_or_else(|e| e.into_inner());
        courses
            .iter()
            .filter(|served| std::ptr::eq(served.course.as_ptr(), Arc::as_ptr(course)))
            .any(|served| {
                served
                    .rest_until
                    .is_some_and(|until| until > Instant::now())
            })
    }
}

/// One PDF for each course that has one due. Returns whether any was made.
fn pass(courses: &Mutex<Vec<Served>>) -> bool {
    let now = Instant::now();
    let open: Vec<Arc<OpenCourse>> = {
        let mut courses = courses.lock().unwrap_or_else(|e| e.into_inner());
        courses.retain(|served| served.course.upgrade().is_some_and(|c| !c.is_closing()));
        courses
            .iter()
            .filter(|served| served.rest_until.is_none_or(|until| until <= now))
            .filter_map(|served| served.course.upgrade())
            .collect()
    };
    let mut worked = false;
    for course in open {
        match course.make_feedback() {
            Ok(made) => worked |= made,
            Err(e) => {
                eprintln!("Feedback PDFs wait, a course could not be read: {e}");
                let mut courses = courses.lock().unwrap_or_else(|e| e.into_inner());
                for served in courses.iter_mut() {
                    if std::ptr::eq(served.course.as_ptr(), Arc::as_ptr(&course)) {
                        served.rest_until = Some(now + REST);
                    }
                }
            }
        }
    }
    worked
}
