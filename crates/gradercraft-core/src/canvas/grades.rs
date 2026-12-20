//! What each paper sends to Canvas: its total, a comment, and whether it can
//! be sent at all. Students are matched by student ID, which Canvas calls
//! the SIS User ID.

use crate::ai_work::tag::AiTag;
use crate::assignments;
use crate::course::Course;
use crate::feedback_pdf::added;
use crate::qa::format_g_digits;
use crate::submissions::{self, SubmissionDocument, SubmissionError, SubmissionQuestion};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// Whether a grade can be sent (the contract's `CanvasGradeRow.status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GradeStatus {
    Ready,
    Ungraded,
    NoId,
    /// The student was read from the page or matched to the roster, and
    /// nobody confirmed it.
    Unconfirmed,
    OffRoster,
    /// Another paper has the same student ID.
    SameStudent,
}

/// One paper, as it would reach Canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasGrade {
    pub submission_id: i64,
    pub student_id: String,
    pub student_name: String,
    pub total: f64,
    pub possible: f64,
    pub comment: String,
    pub status: GradeStatus,
    /// Why it is held back, for the teacher.
    pub reason: String,
    /// Questions whose unreviewed AI feedback was left out of the comment.
    pub held_back: usize,
}

impl CanvasGrade {
    pub fn ready(&self) -> bool {
        self.status == GradeStatus::Ready
    }

    /// The student, for a message: the name, else the ID.
    pub fn who(&self) -> &str {
        if self.student_name.is_empty() {
            &self.student_id
        } else {
            &self.student_name
        }
    }
}

/// A grade as Canvas is sent it.
pub fn grade_text(value: f64) -> String {
    format_g_digits(value, 10)
}

/// A student ID as IDs are compared.
pub(crate) fn id_key(student_id: &str) -> String {
    student_id.trim().to_lowercase()
}

/// The feedback of one answer, split from the tag an AI draft starts with.
enum Feedback<'a> {
    /// Written by a person, or approved by one.
    Approved(&'a str),
    /// An AI draft nobody has reviewed.
    Unreviewed,
}

/// The tag is never shown to a student, and the text after it only once a
/// person confirmed or changed the grade.
fn feedback(analysis: &str) -> Feedback<'_> {
    match AiTag::find(analysis) {
        None => Feedback::Approved(analysis.trim()),
        Some((tag, text)) if tag.reviewed() => Feedback::Approved(text),
        Some((_, "")) => Feedback::Approved(""),
        Some(_) => Feedback::Unreviewed,
    }
}

fn question_line(question: &SubmissionQuestion) -> String {
    let points = |value: Option<f64>| value.map_or("?".to_string(), grade_text);
    let possible = points(question.possible_points);
    let mut line = format!(
        "{} ({possible} pts): {}/{possible}",
        question.question_id,
        points(question.points_awarded),
    );
    if !question.rubric_labels.is_empty() {
        line.push_str(" — ");
        line.push_str(&question.rubric_labels.join(" - "));
    }
    if let Feedback::Approved(text) = feedback(&question.analysis)
        && !text.is_empty()
    {
        line.push_str("\n  Feedback: ");
        line.push_str(text);
    }
    line
}

/// The papers as they would be sent. One with ungraded questions is held
/// back unless `partial`: they then count as 0.
fn plan(
    papers: &[(i64, SubmissionDocument)],
    roster: &HashSet<String>,
    partial: bool,
) -> Vec<CanvasGrade> {
    let mut papers_of: HashMap<String, usize> = HashMap::new();
    for (_, paper) in papers {
        *papers_of.entry(id_key(&paper.student_id)).or_default() += 1;
    }
    papers
        .iter()
        .map(|(submission_id, paper)| {
            let questions = &paper.questions;
            let total = added(questions.iter().filter_map(|q| q.points_awarded));
            let possible = added(questions.iter().filter_map(|q| q.possible_points));
            let ungraded = questions
                .iter()
                .filter(|q| q.points_awarded.is_none())
                .count();
            let student_id = paper.student_id.trim().to_string();
            let key = id_key(&student_id);
            let (status, reason) = if student_id.is_empty() {
                (
                    GradeStatus::NoId,
                    "This paper has no student ID.".to_string(),
                )
            } else if !roster.is_empty() && !roster.contains(&key) {
                (
                    GradeStatus::OffRoster,
                    format!(
                        "Student ID \"{student_id}\" is not on the class roster. \
                         Match the paper to a student first."
                    ),
                )
            } else if papers_of.get(&key).is_some_and(|&count| count > 1) {
                (
                    GradeStatus::SameStudent,
                    format!(
                        "More than one paper has the student ID \"{student_id}\". \
                         Correct or remove one on the Submissions page first."
                    ),
                )
            } else if paper.identity_read || paper.name_confidence.is_some() {
                // A person's choice clears both. A wrong match would give
                // one student another's grade.
                let how = if paper.identity_read {
                    "read from the page"
                } else {
                    "matched automatically"
                };
                (
                    GradeStatus::Unconfirmed,
                    format!(
                        "The student (ID \"{student_id}\") was {how}. \
                         Confirm the student on the Submissions page first."
                    ),
                )
            } else if ungraded > 0 && !partial {
                (
                    GradeStatus::Ungraded,
                    format!("{ungraded} question(s) not graded yet."),
                )
            } else {
                (GradeStatus::Ready, String::new())
            };
            let mut comment: Vec<String> = questions.iter().map(question_line).collect();
            comment.push(format!(
                "\nTotal: {}/{}",
                grade_text(total),
                grade_text(possible)
            ));
            CanvasGrade {
                submission_id: *submission_id,
                student_id,
                student_name: paper.student_name.trim().to_string(),
                total,
                possible,
                comment: comment.join("\n"),
                status,
                reason,
                held_back: questions
                    .iter()
                    .filter(|q| matches!(feedback(&q.analysis), Feedback::Unreviewed))
                    .count(),
            }
        })
        .collect()
}

/// What every paper of the assignment would send.
pub fn grades(
    course: &Course,
    assignment_id: &str,
    partial: bool,
) -> Result<Vec<CanvasGrade>, SubmissionError> {
    assignments::source(course, assignment_id)?;
    let papers = course
        .submissions(assignment_id)?
        .iter()
        .map(|paper| {
            Ok((
                paper.id,
                submissions::document(course, assignment_id, paper.id)?,
            ))
        })
        .collect::<Result<Vec<_>, SubmissionError>>()?;
    let roster = course
        .students()?
        .iter()
        .map(|student| id_key(&student.sid))
        .filter(|key| !key.is_empty())
        .collect();
    Ok(plan(&papers, &roster, partial))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn paper(id: &str, points: &[Option<f64>]) -> SubmissionDocument {
        SubmissionDocument {
            student_name: format!("Student {id}"),
            student_id: id.into(),
            questions: points
                .iter()
                .enumerate()
                .map(|(index, points)| SubmissionQuestion {
                    question_id: format!("q{}", index + 1),
                    possible_points: Some(5.0),
                    points_awarded: *points,
                    ..SubmissionQuestion::default()
                })
                .collect(),
            ..SubmissionDocument::default()
        }
    }

    pub(crate) fn planned(papers: Vec<SubmissionDocument>, partial: bool) -> Vec<CanvasGrade> {
        let papers: Vec<_> = (1..).zip(papers).collect();
        plan(&papers, &HashSet::new(), partial)
    }

    #[test]
    fn only_a_graded_paper_of_one_known_student_is_ready() {
        let mut read = paper("4", &[Some(5.0)]);
        read.identity_read = true;
        let papers = [
            paper("1", &[Some(2.5), Some(5.0)]),
            paper("2", &[Some(2.0), None]),
            paper(" ", &[Some(5.0)]),
            read,
            paper("99", &[Some(5.0)]),
            paper("A5", &[Some(5.0)]),
            paper("a5 ", &[Some(1.0)]),
        ];
        let papers: Vec<_> = (1..).zip(papers).collect();
        let roster = ["1", "2", "4", "a5"].map(String::from).into();
        let status = |partial| -> Vec<GradeStatus> {
            plan(&papers, &roster, partial)
                .iter()
                .map(|grade| grade.status)
                .collect()
        };
        use GradeStatus::*;
        let expected = [
            Ready,
            Ungraded,
            NoId,
            Unconfirmed,
            OffRoster,
            SameStudent,
            SameStudent,
        ];
        assert_eq!(status(false), expected);
        assert_eq!(status(true)[1], Ready);
        let grades = plan(&papers, &roster, true);
        assert_eq!((grades[0].total, grades[0].possible), (7.5, 10.0));
        assert_eq!(grades[1].total, 2.0);
        // Without a roster any ID is taken as it is.
        assert_eq!(plan(&papers, &HashSet::new(), false)[4].status, Ready);
    }

    #[test]
    fn a_comment_holds_only_what_a_person_wrote_or_approved() {
        let mut one = paper("1", &[Some(2.5), Some(5.0), Some(0.0), None]);
        one.questions[0].rubric_labels = vec!["Correct".into(), "Sign error".into()];
        one.questions[0].analysis = " Check the sign. ".into();
        one.questions[1].analysis = "[AI · 92% · some-model · confirmed] Well done.".into();
        one.questions[2].analysis = "[AI · 41% · some-model] Perhaps wrong.".into();
        one.questions[3].analysis = "[AI · 41% · some-model]".into();
        let grade = &planned(vec![one], true)[0];
        assert_eq!(
            grade.comment,
            "q1 (5 pts): 2.5/5 — Correct - Sign error\n  Feedback: Check the sign.\n\
             q2 (5 pts): 5/5\n  Feedback: Well done.\n\
             q3 (5 pts): 0/5\n\
             q4 (5 pts): ?/5\n\
             \nTotal: 7.5/20"
        );
        assert_eq!(grade.held_back, 1);
    }

    #[test]
    fn a_match_nobody_confirmed_is_held_back() {
        let mut matched = paper("1", &[Some(5.0)]);
        matched.name_confidence = Some(100.0);
        let held = &planned(vec![matched.clone()], false)[0];
        assert_eq!(held.status, GradeStatus::Unconfirmed);
        assert!(held.reason.contains("matched automatically"));
        // Allowing partial grades is not a confirmation.
        assert!(!planned(vec![matched], true)[0].ready());
    }

    #[test]
    fn a_paper_without_a_score_counts_as_a_plain_zero() {
        let none = &planned(vec![paper("1", &[None])], true)[0];
        assert!(none.ready());
        assert_eq!(grade_text(none.total), "0");
    }

    #[test]
    fn grades_are_written_without_noise() {
        assert_eq!(grade_text(7.0), "7");
        assert_eq!(grade_text(0.1 + 0.2), "0.3");
        assert_eq!(grade_text(1_234_567.5), "1234567.5");
    }
}
