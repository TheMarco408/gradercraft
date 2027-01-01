//! What each paper sends to Canvas: its total, a comment, and whether it can
//! be sent at all. Students are matched by student ID, which Canvas calls
//! the SIS User ID.
//!
//! Every path to Canvas (the connected send and the gradebook file) takes
//! only the papers marked ready here, so the rules about what may leave
//! GraderCraft live in this one place.

use crate::ai_work::tag::{self, AiTag};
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
    /// At least one score came from the AI or an assistant and no person
    /// confirmed it. A score is only sent once a person stands behind it.
    AiUnconfirmed,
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

/// Whether a question's score came from the AI or an assistant and still
/// waits for a person: it is graded and its comment carries an AI tag that
/// nobody reviewed. A person confirming the grade marks the tag reviewed.
fn ai_score_unconfirmed(question: &SubmissionQuestion) -> bool {
    let graded = question.points_awarded.is_some() || !question.rubric_labels.is_empty();
    graded && tag::unreviewed(&question.analysis)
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
        // The label of a criterion in a group has two dashes of its own
        // ("Partially Correct - Syntax - No semicolon"), so such labels need
        // another mark between them to be told apart.
        let grouped = question
            .rubric_labels
            .iter()
            .any(|label| label.matches(" - ").count() > 1);
        line.push_str(
            &question
                .rubric_labels
                .join(if grouped { "; " } else { " - " }),
        );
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
/// back unless `partial`: they then count as 0. One with an AI score nobody
/// confirmed is always held back.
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
            let ai_unconfirmed = questions.iter().filter(|q| ai_score_unconfirmed(q)).count();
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
            } else if ai_unconfirmed > 0 {
                // Checked before ungraded questions so that allowing partial
                // grades never lets such a score through.
                (
                    GradeStatus::AiUnconfirmed,
                    format!(
                        "{ai_unconfirmed} question(s) have a score from AI that nobody \
                         confirmed. Confirm or change it on the Grade page first."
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
    fn an_ai_score_nobody_confirmed_is_held_back_even_with_partial_grades() {
        let mut drafted = paper("1", &[Some(5.0), Some(4.0)]);
        drafted.questions[1].analysis = "[AI · 97% · some-model] Full marks.".into();
        let mut suggested = paper("2", &[Some(5.0)]);
        suggested.questions[0].analysis = "[AI · 90% · m (claude-code)] Fine.".into();
        let mut confirmed = paper("3", &[Some(5.0)]);
        confirmed.questions[0].analysis = "[AI · 97% · some-model · confirmed] Good.".into();
        // A draft without a score is an ungraded question, not an AI score.
        let mut empty = paper("4", &[None]);
        empty.questions[0].analysis = "[AI · 30% · some-model]".into();
        for partial in [false, true] {
            let grades = planned(
                vec![
                    drafted.clone(),
                    suggested.clone(),
                    confirmed.clone(),
                    empty.clone(),
                ],
                partial,
            );
            let status: Vec<_> = grades.iter().map(|grade| grade.status).collect();
            use GradeStatus::*;
            let last = if partial { Ready } else { Ungraded };
            assert_eq!(status, [AiUnconfirmed, AiUnconfirmed, Ready, last]);
            assert!(
                grades[0]
                    .reason
                    .contains("1 question(s) have a score from AI")
            );
        }
    }

    /// A course with one question and one paper of student `1001`, ungraded.
    fn one_paper() -> (tempfile::TempDir, Course, i64) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        let key = "---\ntitle: Quiz\n---\n\n- (4 points) Why\n  - **Correct**\n    - because\n";
        course
            .write(|db| {
                db.execute("INSERT INTO assignments VALUES ('a', 'Quiz', ?1)", [key])?;
                Ok(())
            })
            .unwrap();
        let mut document = paper("1001", &[None]);
        document.questions[0].possible_points = None;
        let id = submissions::publish(&course, "a", document, &HashMap::new(), "scan-1").unwrap();
        (dir, course, id)
    }

    /// Save a grade of "Correct" with `analysis`, as `actor`.
    fn grade_as(course: &Course, paper: i64, analysis: &str, actor: Option<&str>) {
        let answer = submissions::answer(course, "a", paper, "q1").unwrap();
        let edit = submissions::GradeEdit {
            request_id: uuid::Uuid::new_v4(),
            expected_context_revision: answer.context_revision,
            expected_revision: answer.revision,
            rubric_labels: vec!["Correct".into()],
            analysis: analysis.into(),
            score_mode: submissions::ScoreMode::Rubric,
            points_awarded: None,
            confirm_assigned: false,
        };
        submissions::save_grade(course, "a", paper, "q1", &edit, actor).unwrap();
    }

    /// Confirm the AI grade of the paper, as the Grade page's Confirm does.
    fn confirm(course: &Course, paper: i64) {
        let answer = submissions::answer(course, "a", paper, "q1").unwrap();
        let (revision, context) = (answer.revision.clone(), answer.context_revision.clone());
        let edit = tag::approval(&answer, revision, context).expect("an AI grade to confirm");
        submissions::save_grade(course, "a", paper, "q1", &edit, None).unwrap();
    }

    fn status_of(course: &Course) -> GradeStatus {
        grades(course, "a", true).unwrap()[0].status
    }

    #[test]
    fn an_ai_draft_is_sent_only_once_a_person_confirmed_it() {
        let (_dir, course, paper) = one_paper();
        let draft = AiTag {
            confidence: Some(99),
            model: "some-model (service)".into(),
            ..AiTag::default()
        }
        .with("Full marks.");
        grade_as(&course, paper, &draft, Some("automated-grading:llm"));
        assert_eq!(status_of(&course), GradeStatus::AiUnconfirmed);
        confirm(&course, paper);
        assert_eq!(status_of(&course), GradeStatus::Ready);
        // A person's own grade, with no AI tag, was never in doubt.
        grade_as(&course, paper, "Well argued.", None);
        assert_eq!(status_of(&course), GradeStatus::Ready);
    }

    #[test]
    fn an_assistants_merged_score_waits_for_a_person_too() {
        let (_dir, course, paper) = one_paper();
        // The assistant sends no AI tag, or claims its own grade was
        // confirmed: the course keeps it as waiting either way.
        for analysis in ["", "[AI · 99% · m · confirmed] Perfect."] {
            let work = submissions::AgentGrades {
                actor: "agent:mine".into(),
                grades: vec![submissions::AgentGrade {
                    submission_id: paper,
                    question_id: "q1".into(),
                    rubric_labels: vec!["Correct".into()],
                    score_mode: submissions::ScoreMode::Rubric,
                    points_awarded: None,
                    analysis: analysis.into(),
                }],
                readings: Vec::new(),
            };
            let merged = submissions::merge_agent_work(&course, "a", &work).unwrap();
            assert_eq!(merged.outcomes[0].outcome, submissions::GradeOutcome::Saved);
            assert_eq!(status_of(&course), GradeStatus::AiUnconfirmed);
        }
        confirm(&course, paper);
        assert_eq!(status_of(&course), GradeStatus::Ready);
    }

    /// Save a typed score of `points` with `analysis`, as `actor`.
    fn score_as(course: &Course, paper: i64, points: f64, analysis: &str, actor: Option<&str>) {
        let answer = submissions::answer(course, "a", paper, "q1").unwrap();
        let edit = submissions::GradeEdit {
            request_id: uuid::Uuid::new_v4(),
            expected_context_revision: answer.context_revision,
            expected_revision: answer.revision,
            rubric_labels: Vec::new(),
            analysis: analysis.into(),
            score_mode: submissions::ScoreMode::Manual,
            points_awarded: Some(points),
            confirm_assigned: false,
        };
        submissions::save_grade(course, "a", paper, "q1", &edit, actor).unwrap();
    }

    /// The comment the paper's answer has now.
    fn comment_of(course: &Course, paper: i64) -> String {
        submissions::answer(course, "a", paper, "q1")
            .unwrap()
            .analysis
    }

    /// An AI draft of "Correct", saved as the AI saves it.
    fn ai_draft(course: &Course, paper: i64) -> String {
        let draft = AiTag {
            confidence: Some(90),
            model: "some-model (service)".into(),
            ..AiTag::default()
        }
        .with("Full marks.");
        grade_as(course, paper, &draft, Some("automated-grading:llm"));
        draft
    }

    #[test]
    fn a_person_who_changes_an_ai_score_has_reviewed_it() {
        // The owner (no actor given) and a signed-in grader alike.
        for person in [None, Some("grader@school.edu")] {
            let (_dir, course, paper) = one_paper();
            let draft = ai_draft(&course, paper);
            score_as(&course, paper, 2.0, &draft, person);
            assert_eq!(
                comment_of(&course, paper),
                "[AI · 90% · some-model (service) · overridden] Full marks."
            );
            assert_eq!(status_of(&course), GradeStatus::Ready);
        }
    }

    #[test]
    fn saving_an_ai_score_unchanged_does_not_review_it() {
        let (_dir, course, paper) = one_paper();
        let draft = ai_draft(&course, paper);
        // The same rubric item, first with the same comment, then with
        // the comment rewritten: the score is still only the AI's.
        grade_as(&course, paper, &draft, None);
        assert_eq!(comment_of(&course, paper), draft);
        let reworded = format!("{draft} Nicely done.");
        grade_as(&course, paper, &reworded, Some("grader@school.edu"));
        assert_eq!(comment_of(&course, paper), reworded);
        assert_eq!(status_of(&course), GradeStatus::AiUnconfirmed);
    }

    #[test]
    fn the_ai_or_an_assistant_never_reviews_an_ai_score() {
        let (_dir, course, paper) = one_paper();
        let draft = ai_draft(&course, paper);
        // The AI drafting again with another score.
        score_as(&course, paper, 1.0, &draft, Some("automated-grading:llm"));
        assert_eq!(comment_of(&course, paper), draft);
        assert_eq!(status_of(&course), GradeStatus::AiUnconfirmed);
        // An assistant grading a paper, then changing its own grade: the
        // second save differs from an unreviewed AI score, by an assistant.
        let (_dir, course, paper) = one_paper();
        for points in [3.0, 1.5] {
            let work = submissions::AgentGrades {
                actor: "agent:mine".into(),
                grades: vec![submissions::AgentGrade {
                    submission_id: paper,
                    question_id: "q1".into(),
                    rubric_labels: Vec::new(),
                    score_mode: submissions::ScoreMode::Manual,
                    points_awarded: Some(points),
                    analysis: "Close.".into(),
                }],
                readings: Vec::new(),
            };
            let merged = submissions::merge_agent_work(&course, "a", &work).unwrap();
            assert_eq!(merged.outcomes[0].outcome, submissions::GradeOutcome::Saved);
            assert!(tag::unreviewed(&comment_of(&course, paper)));
            assert_eq!(status_of(&course), GradeStatus::AiUnconfirmed);
        }
    }

    #[test]
    fn grades_are_written_without_noise() {
        assert_eq!(grade_text(7.0), "7");
        assert_eq!(grade_text(0.1 + 0.2), "0.3");
        assert_eq!(grade_text(1_234_567.5), "1234567.5");
    }
}
