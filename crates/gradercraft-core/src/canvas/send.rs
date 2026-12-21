//! Sending an assignment's grades to Canvas, one student after the other.

use super::client::{CanvasClient, CanvasError, Place};
use super::grades::{CanvasGrade, grade_text};
use super::posts::{self, CanvasTarget, Posts};
use crate::course::Course;
use crate::feedback_jobs;
use serde::Serialize;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    #[default]
    Starting,
    Running,
    Cancelling,
    Done,
    Failed,
    Cancelled,
}

impl JobStatus {
    pub fn active(self) -> bool {
        matches!(self, Self::Starting | Self::Running | Self::Cancelling)
    }
}

/// The contract's `CanvasPostFailure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PostFailure {
    pub student: String,
    pub error: String,
}

/// How far a send is (the contract's `CanvasPostJob`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PostJob {
    pub status: JobStatus,
    pub message: String,
    pub total: usize,
    pub done: usize,
    pub posted: usize,
    pub not_ready: usize,
    /// Left alone: Canvas already has this grade and comment.
    pub skipped_unchanged: usize,
    pub failures: Vec<PostFailure>,
}

/// What to send with each score.
#[derive(Debug, Clone, Copy, Default)]
pub struct SendOptions {
    pub attach_feedback: bool,
    /// No comment and no feedback PDF.
    pub grades_only: bool,
    /// Send again what Canvas already has.
    pub resend_unchanged: bool,
}

/// The Canvas assignment grades go to, and how to reach it.
#[derive(Clone, Copy)]
pub struct Destination<'a> {
    pub client: &'a CanvasClient<'a>,
    pub target: &'a CanvasTarget,
}

pub fn held<T>(job: &Mutex<T>) -> MutexGuard<'_, T> {
    job.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send one grade, and keep that it was sent.
fn send_one(
    course: &Course,
    assignment_id: &str,
    client: &CanvasClient<'_>,
    target: &CanvasTarget,
    grade: &CanvasGrade,
    comment: Option<&str>,
    attach: bool,
) -> Result<(), CanvasError> {
    let refused = |message: String| CanvasError::Refused(message);
    let place = Place {
        course_id: target.course_id,
        assignment_id: target.assignment_id,
        student_id: &grade.student_id,
    };
    let file = if attach {
        // The PDF shows every comment as it is, so a draft would go with it.
        if grade.held_back > 0 {
            return Err(refused(format!(
                "Not sent: the feedback PDF has AI feedback nobody has reviewed \
                 ({} question(s)). Review it first, or send without feedback PDFs.",
                grade.held_back
            )));
        }
        let (path, _) = feedback_jobs::finished(course, assignment_id, grade.submission_id)
            .map_err(|e| refused(e.to_string()))?;
        let content = std::fs::read(path)
            .map_err(|e| refused(format!("The feedback PDF could not be read: {e}")))?;
        Some(client.upload(place, "feedback.pdf", content)?)
    } else {
        None
    };
    client.post_grade(place, &grade_text(grade.total), comment, file)?;
    posts::record(course, assignment_id, target, grade, comment, attach).map_err(|e| {
        refused(format!(
            "Canvas has this grade, but GraderCraft could not note that it was sent ({e}). \
             Sending again would repeat its comment."
        ))
    })
}

/// Send the ready ones of `grades`, writing each step to `job`, until done
/// or `stopped`. One student's failure does not stop the others.
pub fn send(
    course: &Course,
    assignment_id: &str,
    to: Destination<'_>,
    grades: &[CanvasGrade],
    options: SendOptions,
    job: &Mutex<PostJob>,
    stopped: &dyn Fn() -> bool,
) {
    let ready: Vec<&CanvasGrade> = grades.iter().filter(|grade| grade.ready()).collect();
    {
        let mut job = held(job);
        job.total = ready.len();
        job.not_ready = grades.len() - ready.len();
        if job.status == JobStatus::Starting {
            job.status = JobStatus::Running;
        }
    }
    let earlier = match Posts::load(course, assignment_id, to.target) {
        Ok(earlier) => earlier,
        Err(e) => {
            let mut job = held(job);
            job.status = JobStatus::Failed;
            job.message = e.to_string();
            return;
        }
    };
    let attach = options.attach_feedback && !options.grades_only;
    for grade in ready {
        if stopped() {
            break;
        }
        let comment = (!options.grades_only).then_some(grade.comment.as_str());
        if !options.resend_unchanged && earlier.has(grade, comment, attach) {
            let mut job = held(job);
            job.skipped_unchanged += 1;
            job.done += 1;
            continue;
        }
        let sent = send_one(
            course,
            assignment_id,
            to.client,
            to.target,
            grade,
            comment,
            attach,
        );
        let mut job = held(job);
        job.done += 1;
        match sent {
            Ok(()) => job.posted += 1,
            Err(e) => job.failures.push(PostFailure {
                student: grade.who().to_string(),
                error: e.to_string(),
            }),
        }
    }
    let mut job = held(job);
    job.status = if stopped() && job.done < job.total {
        JobStatus::Cancelled
    } else {
        JobStatus::Done
    };
}

#[cfg(test)]
mod tests {
    use super::super::client::tests::{Scripted, reply};
    use super::super::grades::tests::{paper, planned};
    use super::*;

    #[test]
    fn a_pdf_with_unreviewed_ai_text_is_not_sent_and_stopping_stops() {
        let folder = tempfile::tempdir().unwrap();
        let course = Course::create(folder.path(), None).unwrap();
        course
            .write(|db| {
                db.execute(
                    "INSERT INTO assignments (id, title, source) VALUES ('a', 'Quiz', '')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let target = CanvasTarget {
            host: "school.test".into(),
            course_id: 7,
            assignment_id: 70,
        };
        let mut grades = planned(
            vec![paper("1", &[Some(4.0)]), paper("2", &[Some(5.0)])],
            false,
        );
        grades[0].held_back = 1;
        let web = Scripted::new(vec![reply(200, "{}"), reply(200, "{}")]);
        let client = CanvasClient::new(&web, "https://school.test", "t", &|_| true);
        let run = |options: SendOptions, stopped: &dyn Fn() -> bool| {
            let job = Mutex::new(PostJob::default());
            let to = Destination {
                client: &client,
                target: &target,
            };
            send(&course, "a", to, &grades, options, &job, stopped);
            job.into_inner().unwrap()
        };

        let stopped = run(SendOptions::default(), &|| true);
        assert_eq!((stopped.status, stopped.done), (JobStatus::Cancelled, 0));
        // Neither PDF may go: one has a draft in it, the other is not made.
        let attach = SendOptions {
            attach_feedback: true,
            ..SendOptions::default()
        };
        let held_back = run(attach, &|| false);
        assert_eq!((held_back.posted, held_back.failures.len()), (0, 2));
        assert!(held_back.failures[0].error.contains("nobody has reviewed"));
        assert!(web.asked.lock().unwrap().is_empty());

        let sent = run(SendOptions::default(), &|| false);
        assert_eq!((sent.status, sent.posted), (JobStatus::Done, 2));
        let again = run(SendOptions::default(), &|| false);
        assert_eq!((again.posted, again.skipped_unchanged), (0, 2));
    }

    #[test]
    fn an_ai_score_nobody_confirmed_is_not_sent() {
        let folder = tempfile::tempdir().unwrap();
        let course = Course::create(folder.path(), None).unwrap();
        course
            .write(|db| {
                db.execute(
                    "INSERT INTO assignments (id, title, source) VALUES ('a', 'Quiz', '')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let target = CanvasTarget {
            host: "school.test".into(),
            course_id: 7,
            assignment_id: 70,
        };
        let mut drafted = paper("1", &[Some(5.0)]);
        drafted.questions[0].analysis = "[AI · 99% · some-model] Full marks.".into();
        let mut confirmed = paper("2", &[Some(5.0)]);
        confirmed.questions[0].analysis = "[AI · 99% · some-model · confirmed] Good.".into();
        let grades = planned(vec![drafted, confirmed], true);
        let web = Scripted::new(vec![reply(200, "{}")]);
        let client = CanvasClient::new(&web, "https://school.test", "t", &|_| true);
        let job = Mutex::new(PostJob::default());
        let to = Destination {
            client: &client,
            target: &target,
        };
        send(
            &course,
            "a",
            to,
            &grades,
            SendOptions::default(),
            &job,
            &|| false,
        );
        let job = job.into_inner().unwrap();
        assert_eq!((job.total, job.not_ready, job.posted), (1, 1, 1));
        // Only the confirmed paper reached Canvas.
        let asked = web.asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].url.ends_with("/submissions/sis_user_id:2"));
    }
}
