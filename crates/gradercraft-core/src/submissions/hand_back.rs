//! The "Ready to hand back?" check: whether an assignment can go back to its
//! students, and what stands in the way.
//!
//! It is built on the list of [`needs_look`](super::needs_look), so the rules
//! about what is doubtful live in one place. This module only chooses the
//! entries that matter before handing back, groups them by reason, counts them
//! and adds the one check the list does not make: two papers with the same
//! student ID.
//!
//! The check warns and never forbids; whether to hand back anyway is the
//! teacher's choice. Its text never holds a student's name or ID. Examples
//! carry them separately so an interface can leave them out while grading is
//! anonymous.

use super::SubmissionError;
use super::needs_look::{LookReason, LookReport, NeedsLook, look_report};
use crate::canvas::grades::id_key;
use crate::course::Course;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// How many examples a problem names.
const EXAMPLES: usize = 3;

/// Whether a problem should stop a teacher from handing back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProblemKind {
    /// Handing back now would give a wrong or missing result.
    Blocking,
    /// Worth knowing; handing back is reasonable.
    Warning,
}

/// What is wrong, in the order problems are listed: blocking ones first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HandBackReason {
    Ungraded,
    NoStudentId,
    OddStudentId,
    OffRoster,
    DuplicateStudentId,
    IdentityUnsure,
    Unreadable,
    AiUnconfirmed,
    KeyChanged,
    NoPaper,
    RegradeOpen,
}

impl HandBackReason {
    /// Whether this reason blocks handing back.
    pub fn kind(self) -> ProblemKind {
        match self {
            Self::Ungraded
            | Self::NoStudentId
            | Self::OddStudentId
            | Self::OffRoster
            | Self::DuplicateStudentId => ProblemKind::Blocking,
            _ => ProblemKind::Warning,
        }
    }

    /// The reason of [`needs_look`](super::needs_look) this one comes from;
    /// `None` for a check made here.
    fn from_look(reason: LookReason) -> Option<Self> {
        Some(match reason {
            LookReason::Ungraded => Self::Ungraded,
            LookReason::NoStudentId => Self::NoStudentId,
            LookReason::OddStudentId => Self::OddStudentId,
            LookReason::OffRoster => Self::OffRoster,
            LookReason::IdentityUnsure => Self::IdentityUnsure,
            LookReason::Unreadable => Self::Unreadable,
            LookReason::AiUnconfirmed => Self::AiUnconfirmed,
            LookReason::KeyChanged => Self::KeyChanged,
            LookReason::NoPaper => Self::NoPaper,
            LookReason::RegradeOpen => Self::RegradeOpen,
            _ => return None,
        })
    }
}

/// One paper, answers or student that shows a problem (the contract's
/// `HandBackExample`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HandBackExample {
    /// The paper; `None` for a student on the roster who has none.
    pub submission_id: Option<i64>,
    /// The answers it is about; empty when it is about the whole paper.
    pub question_ids: Vec<String>,
    pub student_name: String,
    pub student_id: String,
}

/// One kind of problem with how much of it there is (the contract's
/// `HandBackProblem`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HandBackProblem {
    pub kind: ProblemKind,
    pub reason: HandBackReason,
    /// How many answers, papers or students have it, as the text says.
    pub count: usize,
    /// How many different students it affects.
    pub students: usize,
    /// In plain words, without any name or ID.
    pub detail: String,
    /// The questions involved, in the order they were found; empty when the
    /// problem is not about answers.
    pub question_ids: Vec<String>,
    /// Up to three, the lowest paper numbers first, so that a choice never
    /// depends on names while grading is anonymous.
    pub examples: Vec<HandBackExample>,
    /// How many papers (or students without one) have it beyond the
    /// examples. Not `count` minus the examples: one example paper can stand
    /// for several answers.
    pub more: usize,
}

/// Whether an assignment can be handed back (the contract's `HandBackCheck`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HandBackCheck {
    /// No blocking problem, and there is a paper to hand back.
    pub ready: bool,
    pub papers: usize,
    pub graded_answers: usize,
    pub total_answers: usize,
    /// Blocking problems first, then warnings.
    pub problems: Vec<HandBackProblem>,
}

/// "1 answer", "3 answers".
fn count_of(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// What a problem says, from its reason and numbers.
fn detail(reason: HandBackReason, count: usize, students: usize) -> String {
    let answers = count_of(count, "answer", "answers");
    let papers = count_of(count, "paper", "papers");
    let people = count_of(students, "student", "students");
    let (is, has) = if count == 1 {
        ("is", "has")
    } else {
        ("are", "have")
    };
    match reason {
        HandBackReason::Ungraded => format!("{answers} {is} not graded yet ({people})."),
        HandBackReason::NoStudentId => format!("{papers} {has} no student ID."),
        HandBackReason::OddStudentId => {
            format!("{papers} {has} a student ID that cannot be right.")
        }
        HandBackReason::OffRoster => format!("{papers} {has} a student ID not on the roster."),
        HandBackReason::DuplicateStudentId => {
            format!(
                "{papers} have a student ID that another paper also has ({}).",
                count_of(students, "ID", "IDs")
            )
        }
        HandBackReason::IdentityUnsure => format!(
            "{papers} may have a wrong name or student ID, which would return a grade to the wrong person."
        ),
        HandBackReason::Unreadable => format!("{answers} could not be read."),
        HandBackReason::AiUnconfirmed => {
            format!("{answers} {has} an AI grade that nobody confirmed.")
        }
        HandBackReason::KeyChanged => {
            format!("{answers} {has} a grade given before the answer key changed.")
        }
        HandBackReason::NoPaper => {
            format!("{people} on the roster {has} no paper. They count as absent, not scored zero.")
        }
        HandBackReason::RegradeOpen => format!("{answers} {has} an open regrade request."),
    }
}

/// How many answers or papers an entry stands for.
fn weight(entry: &NeedsLook) -> usize {
    entry.question_ids.len().max(1)
}

/// Checks whether an assignment is ready to be handed back.
///
/// Fails when the assignment does not exist. An assignment without papers is
/// not ready, because there is nothing to hand back.
pub fn ready_to_hand_back(
    course: &Course,
    assignment_id: &str,
) -> Result<HandBackCheck, SubmissionError> {
    let LookReport {
        entries,
        answers,
        papers,
    } = look_report(course, assignment_id)?;

    // Entries by reason, each in the order the list had them.
    let mut found: BTreeMap<HandBackReason, Vec<NeedsLook>> = BTreeMap::new();
    for entry in entries {
        if let Some(reason) = HandBackReason::from_look(entry.reason) {
            found.entry(reason).or_default().push(entry);
        }
    }
    let ungraded: usize = found
        .get(&HandBackReason::Ungraded)
        .map_or(0, |list| list.iter().map(weight).sum());

    // The same student ID on more than one paper.
    let mut by_id: BTreeMap<String, Vec<NeedsLook>> = BTreeMap::new();
    for (id, name, student_id) in &papers {
        let key = id_key(student_id);
        if !key.is_empty() {
            // Only the paper and its student are used below; the reason is a
            // stand-in, because the list has none for a repeated ID.
            by_id.entry(key).or_default().push(NeedsLook {
                reason: LookReason::OffRoster,
                severity: LookReason::OffRoster.severity(),
                detail: String::new(),
                submission_id: Some(*id),
                question_ids: Vec::new(),
                student_name: name.clone(),
                student_id: student_id.clone(),
            });
        }
    }
    let mut repeated = 0;
    let duplicates: Vec<NeedsLook> = by_id
        .into_values()
        .filter(|group| group.len() > 1)
        .inspect(|_| repeated += 1)
        .flatten()
        .collect();
    if !duplicates.is_empty() {
        found.insert(HandBackReason::DuplicateStudentId, duplicates);
    }

    let problems: Vec<HandBackProblem> = found
        .into_iter()
        .map(|(reason, mut list)| {
            // Papers by number, students without a paper after them.
            list.sort_by_key(|entry| entry.submission_id.unwrap_or(i64::MAX));
            let count: usize = list.iter().map(weight).sum();
            let students = match reason {
                HandBackReason::DuplicateStudentId => repeated,
                _ => list
                    .iter()
                    .map(|entry| {
                        entry.submission_id.map_or_else(
                            || (None, entry.student_id.clone()),
                            |id| (Some(id), String::new()),
                        )
                    })
                    .collect::<BTreeSet<_>>()
                    .len(),
            };
            let mut question_ids = Vec::new();
            for question in list.iter().flat_map(|entry| &entry.question_ids) {
                if !question_ids.contains(question) {
                    question_ids.push(question.clone());
                }
            }
            let more = list.len().saturating_sub(EXAMPLES);
            HandBackProblem {
                more,
                kind: reason.kind(),
                reason,
                count,
                students,
                detail: detail(reason, count, students),
                question_ids,
                examples: list
                    .into_iter()
                    .take(EXAMPLES)
                    .map(|entry| HandBackExample {
                        submission_id: entry.submission_id,
                        question_ids: entry.question_ids,
                        student_name: entry.student_name,
                        student_id: entry.student_id,
                    })
                    .collect(),
            }
        })
        .collect();

    Ok(HandBackCheck {
        ready: !papers.is_empty()
            && problems
                .iter()
                .all(|problem| problem.kind == ProblemKind::Warning),
        papers: papers.len(),
        graded_answers: answers.saturating_sub(ungraded),
        total_answers: answers,
        problems,
    })
}

#[cfg(test)]
#[path = "hand_back_tests.rs"]
mod tests;
