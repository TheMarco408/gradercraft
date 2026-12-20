//! Work done with AI: reading handwritten answers, and drafting grades and
//! rubrics.
//!
//! Nothing about who a student is reaches a cloud service: pictures go
//! through [`redaction`], text through [`identities`], and what was sent is
//! noted by [`sent`].

pub mod grades;
pub mod identities;
pub(crate) mod pictures;
pub mod reading;
pub mod redaction;
pub mod rubric;
mod sent;
pub mod tag;

#[cfg(test)]
mod tests;

use crate::ai_setup::{AiError, ReadyAi};
use crate::course::Course;
use crate::crop;
use crate::page_match::in_parallel;
use crate::submissions::{self, Answer, SubmissionError};
use identities::Identity;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Why AI work could not be done.
#[derive(Debug, thiserror::Error)]
pub enum WorkError {
    /// 409: the AI is not ready, or what was asked does not apply now.
    #[error("{0}")]
    Refused(String),
    /// 422.
    #[error("{0}")]
    Invalid(String),
    /// 502: the AI service failed.
    #[error("{0}")]
    Service(String),
    #[error(transparent)]
    Course(#[from] SubmissionError),
}

impl From<AiError> for WorkError {
    fn from(e: AiError) -> Self {
        Self::Refused(e.to_string())
    }
}

impl From<crate::course::CourseError> for WorkError {
    fn from(e: crate::course::CourseError) -> Self {
        Self::Course(e.into())
    }
}

/// When to stop, asked between requests and while waiting for a busy service.
pub struct Stop<'a> {
    asked: &'a (dyn Fn() -> bool + Sync),
    /// Why nothing more can be done, found by one of the requests.
    failed: Mutex<Option<String>>,
    over: AtomicBool,
}

impl<'a> Stop<'a> {
    pub fn when(asked: &'a (dyn Fn() -> bool + Sync)) -> Self {
        Self {
            asked,
            failed: Mutex::new(None),
            over: AtomicBool::new(false),
        }
    }

    fn now(&self) -> bool {
        self.over.load(Ordering::Relaxed) || (self.asked)()
    }

    fn fail(&self, why: impl std::fmt::Display) {
        self.over.store(true, Ordering::Relaxed);
        self.failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(|| why.to_string());
    }

    fn failure(&self) -> Option<String> {
        self.failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Wait, unless stopped meanwhile (`false`).
    fn pause(&self, time: Duration) -> bool {
        let until = std::time::Instant::now() + time;
        loop {
            if self.now() {
                return false;
            }
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(Duration::from_millis(200)));
        }
    }
}

/// Do `work` for every item until stopped: several at a time for a cloud
/// service, one by one for a model on this computer.
fn each<T: Sync>(ai: &ReadyAi<'_>, items: &[T], stop: &Stop<'_>, work: impl Fn(&T) + Sync) {
    let work = |item: &T| {
        if !stop.now() {
            work(item);
        }
    };
    if ai.cloud() {
        in_parallel(items, work);
    } else {
        items.iter().for_each(work);
    }
}

/// Who is in the course, and who wrote each paper of an assignment.
pub(crate) struct Class {
    pub everyone: Vec<Identity>,
    pub writers: HashMap<i64, Identity>,
}

impl Class {
    pub fn of(course: &Course, assignment_id: &str) -> Result<Self, SubmissionError> {
        let mut everyone: Vec<Identity> = crop::roster(course)?
            .iter()
            .map(|student| Identity::new(&student.name, &student.student_id))
            .collect();
        let writers: HashMap<i64, Identity> = course
            .submissions(assignment_id)?
            .iter()
            .map(|paper| {
                let writer = Identity::new(&paper.student_name, &paper.student_id);
                (paper.id, writer)
            })
            .collect();
        // A paper may be from someone not on the roster.
        everyone.extend(writers.values().cloned());
        everyone.retain(|student| !(student.name.is_empty() && student.id.is_empty()));
        everyone.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        everyone.dedup();
        Ok(Self { everyone, writers })
    }
}

/// Every answer of an assignment.
pub(crate) fn all_answers(
    course: &Course,
    assignment_id: &str,
) -> Result<Vec<Answer>, SubmissionError> {
    let mut all = Vec::new();
    for paper in course.submissions(assignment_id)? {
        all.extend(submissions::answers(course, assignment_id, paper.id)?);
    }
    Ok(all)
}

/// How many students these answers are from.
fn students<'a>(answers: impl IntoIterator<Item = &'a Answer>) -> usize {
    answers
        .into_iter()
        .map(|answer| answer.submission_id)
        .collect::<std::collections::HashSet<_>>()
        .len()
}
