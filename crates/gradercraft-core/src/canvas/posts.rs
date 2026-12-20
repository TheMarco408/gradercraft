//! What was sent to Canvas, per student and Canvas assignment. Sending the
//! same grade again would add its comment and feedback file again, so each
//! send is kept and the next one skips what is unchanged.

use super::grades::{CanvasGrade, grade_text, id_key};
use crate::course::{Course, CourseError};
use crate::registry::utc_now_iso;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// Where grades go: one assignment of one Canvas course on one host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasTarget {
    pub host: String,
    pub course_id: i64,
    pub assignment_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasPost {
    pub grade: String,
    pub comment_hash: String,
    pub feedback_attached: bool,
}

/// A grade against what was sent before (the contract's
/// `CanvasGradeRow.sent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sent {
    No,
    Same,
    /// Sent with a different grade or comment.
    Changed,
}

/// Earlier sends to one Canvas assignment, by student.
#[derive(Debug, Default)]
pub struct Posts(HashMap<String, CanvasPost>);

fn hash(comment: &str) -> String {
    Sha256::digest(comment)[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Posts {
    pub fn load(
        course: &Course,
        assignment_id: &str,
        target: &CanvasTarget,
    ) -> Result<Self, CourseError> {
        course.read(|db| {
            let mut statement = db.prepare(
                "SELECT student_id, grade, comment_hash, feedback_attached FROM canvas_posts
                 WHERE assignment_id=?1 AND canvas_host=?2 AND canvas_course=?3
                 AND canvas_assignment=?4",
            )?;
            let rows = statement.query_map(
                (
                    assignment_id,
                    &target.host,
                    target.course_id,
                    target.assignment_id,
                ),
                |row| {
                    Ok((
                        id_key(&row.get::<_, String>(0)?),
                        CanvasPost {
                            grade: row.get(1)?,
                            comment_hash: row.get(2)?,
                            feedback_attached: row.get(3)?,
                        },
                    ))
                },
            )?;
            Ok(Self(rows.collect::<Result<_, _>>()?))
        })
    }

    /// Whether Canvas already has what a send would put there. A `None`
    /// comment is a send of the score only.
    pub fn has(&self, grade: &CanvasGrade, comment: Option<&str>, with_feedback: bool) -> bool {
        self.0.get(&id_key(&grade.student_id)).is_some_and(|post| {
            post.grade == grade_text(grade.total)
                && comment.is_none_or(|comment| post.comment_hash == hash(comment))
                && (post.feedback_attached || !with_feedback)
        })
    }

    pub fn state(&self, grade: &CanvasGrade) -> Sent {
        if !self.0.contains_key(&id_key(&grade.student_id)) {
            Sent::No
        } else if self.has(grade, Some(&grade.comment), false) {
            Sent::Same
        } else {
            Sent::Changed
        }
    }
}

/// Keep a send, after Canvas accepted it. A send of the score only leaves
/// what is known of the comment and the file as it was: they are still there.
pub fn record(
    course: &Course,
    assignment_id: &str,
    target: &CanvasTarget,
    grade: &CanvasGrade,
    comment: Option<&str>,
    feedback_attached: bool,
) -> Result<(), CourseError> {
    course.write(|db| {
        db.execute(
            "INSERT INTO canvas_posts (assignment_id, student_id, canvas_host, canvas_course,
             canvas_assignment, grade, comment_hash, feedback_attached, posted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, coalesce(?7, ''), ?8, ?9)
             ON CONFLICT DO UPDATE SET grade=excluded.grade,
             comment_hash=coalesce(?7, comment_hash),
             feedback_attached=CASE WHEN ?7 IS NULL THEN feedback_attached
                               ELSE excluded.feedback_attached END,
             posted_at=excluded.posted_at",
            (
                assignment_id,
                id_key(&grade.student_id),
                &target.host,
                target.course_id,
                target.assignment_id,
                grade_text(grade.total),
                comment.map(hash),
                feedback_attached,
                utc_now_iso(),
            ),
        )?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::super::grades::tests::{paper, planned};
    use super::*;

    #[test]
    fn a_send_is_remembered_for_its_own_target() {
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
        let load = |target: &CanvasTarget| Posts::load(&course, "a", target).unwrap();
        let grade = &planned(vec![paper("A1", &[Some(4.0)])], false)[0];
        let better = &planned(vec![paper("a1", &[Some(5.0)])], false)[0];
        assert_eq!(load(&target).state(grade), Sent::No);

        let comment = Some(grade.comment.as_str());
        record(&course, "a", &target, grade, comment, false).unwrap();
        let posts = load(&target);
        assert_eq!(posts.state(grade), Sent::Same);
        assert_eq!(posts.state(better), Sent::Changed);
        assert!(posts.has(grade, None, false));
        assert!(!posts.has(grade, comment, true));
        let elsewhere = CanvasTarget {
            course_id: 8,
            ..target.clone()
        };
        assert_eq!(load(&elsewhere).state(grade), Sent::No);

        // The score alone: the first comment is still the one Canvas has.
        record(&course, "a", &target, better, None, false).unwrap();
        let posts = load(&target);
        assert!(posts.has(better, None, false));
        assert_eq!(posts.state(better), Sent::Changed);
        assert!(!posts.has(grade, None, false));
    }
}
