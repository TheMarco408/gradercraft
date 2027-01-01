//! Saving a grade: checked against the rubric, recorded in the history, and
//! refused when the answer changed meanwhile.

use super::{
    Answer, MARKED_CHOICE, Question, READ_ROUGHLY, RubricClash, RubricOption, SubmissionError,
    actor_or_owner, context_revision, model::READ_WELL_ENOUGH, queue_feedback, rubric_clash,
    stored_answer, to_json, transact,
};
use crate::ai_work::tag;
use crate::course::Course;
use crate::qa::numeric::{parse_numeric_answer, parse_numeric_answers};
use crate::qa::question_types::{QuestionType, normalize_boolean};
use crate::qa::scoring::{RubricOptionKind, awarded_points_for_rubric_selection};
use crate::qa::{QaChoice, QaDocument, parse_qa_markdown};
use crate::registry::utc_now_iso;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Who a grade given by the answer key alone is recorded as.
pub(super) const ACTOR_BY_KEY: &str = "automated-grading";

const ANALYSIS_LIMIT: usize = 50_000;

/// Why a program may not grade a choice question without a correct choice.
pub(crate) const NO_CORRECT_CHOICE: &str = "This question has no correct choice yet, so only a person can grade it. Choose the correct \
     choice in Answers & rubric first.";

/// Whether `actor` is a person rather than a program. Programs save under
/// fixed names: the answer key as `automated-grading`, the AI as
/// `automated-grading:` and a role (for example `automated-grading:llm`),
/// and an assistant as `agent:` and a name. A person is a signed-in
/// account's email or the course's owner, which cannot take those forms.
fn by_a_person(actor: &str) -> bool {
    let automated = actor
        .strip_prefix(ACTOR_BY_KEY)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'));
    !automated && !super::agent::is_agent(actor)
}

/// Whether two versions of an answer give the same grade: the same points
/// and the same rubric items, in any order. The comment does not count.
fn same_grade(before: &Answer, after: &Answer) -> bool {
    let items = |answer: &Answer| {
        let mut labels = answer.rubric_labels.clone();
        labels.sort();
        labels
    };
    before.points_awarded == after.points_awarded && items(before) == items(after)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScoreMode {
    #[default]
    Rubric,
    Manual,
}

/// The contract's `GradeEdit`: a grade, and the answer it was made against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradeEdit {
    /// Made once per edit: the same save sent twice is one save.
    pub request_id: uuid::Uuid,
    pub expected_context_revision: String,
    pub expected_revision: String,
    pub rubric_labels: Vec<String>,
    pub analysis: String,
    #[serde(default)]
    pub score_mode: ScoreMode,
    #[serde(default)]
    pub points_awarded: Option<f64>,
    /// The person confirmed grading a question assigned to someone else.
    #[serde(default, skip_serializing)]
    pub confirm_assigned: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradeSaveResult {
    pub answer: Answer,
}

/// The points an edit gives; `None` is ungraded.
fn grade_points(question: &Question, edit: &GradeEdit) -> Result<Option<f64>, SubmissionError> {
    let refuse = |message: &str| Err(SubmissionError::Invalid(message.into()));
    let labels: HashSet<&String> = edit.rubric_labels.iter().collect();
    let options = &question.rubric;
    if labels.len() != edit.rubric_labels.len()
        || labels
            .iter()
            .any(|label| !options.iter().any(|option| option.label == **label))
    {
        return refuse("Choose rubric items from the current question.");
    }
    let chosen: Vec<&RubricOption> = options
        .iter()
        .filter(|option| labels.contains(&option.label))
        .collect();
    // Every saved grade passes here, whoever or whatever made it.
    match rubric_clash(&chosen) {
        Some(RubricClash::Exclusive) => {
            return refuse("An exclusive rubric item cannot be combined with other base items.");
        }
        Some(RubricClash::PickOne(group)) => {
            return refuse(&format!("Choose only one rubric item under “{group}”."));
        }
        None => {}
    }
    let (bonus, base): (Vec<_>, Vec<_>) = chosen
        .into_iter()
        .partition(|option| option.kind == RubricOptionKind::Bonus);
    if edit.score_mode == ScoreMode::Manual {
        if !labels.is_empty() {
            return refuse("Clear rubric selections before entering a manual score.");
        }
        if edit.points_awarded.is_some_and(|points| points < 0.0) {
            return refuse("Enter a score of zero or more.");
        }
        return Ok(edit.points_awarded);
    }
    if base.is_empty() && bonus.is_empty() {
        return Ok(None);
    }
    let points = |options: &[&super::RubricOption]| -> Vec<f64> {
        options.iter().map(|option| option.points_delta).collect()
    };
    let every_base: Vec<f64> = options
        .iter()
        .filter(|option| option.kind != RubricOptionKind::Bonus)
        .map(|option| option.points_delta)
        .collect();
    Ok(Some(awarded_points_for_rubric_selection(
        question.possible_points,
        &points(&base),
        &every_base,
        &points(&bonus),
    )))
}

/// What choosing these rubric options gives.
pub(crate) fn points_for(
    question: &Question,
    labels: &[String],
) -> Result<Option<f64>, SubmissionError> {
    let edit = GradeEdit {
        request_id: uuid::Uuid::nil(),
        expected_context_revision: String::new(),
        expected_revision: String::new(),
        rubric_labels: labels.to_vec(),
        analysis: String::new(),
        score_mode: ScoreMode::Rubric,
        points_awarded: None,
        confirm_assigned: false,
    };
    grade_points(question, &edit)
}

/// Store a changed answer, with its history and its place in the change feed.
pub(super) fn record(
    db: &Connection,
    assignment_id: &str,
    before: &Answer,
    after: &Answer,
    actor: &str,
) -> Result<(), SubmissionError> {
    let (submission_id, question_id) = (after.submission_id, &after.question.id);
    let stored = to_json(after)?;
    db.execute(
        "UPDATE answers SET value=?4 WHERE assignment_id=?1 AND submission_id=?2 AND question_id=?3",
        (assignment_id, submission_id, question_id, &stored),
    )?;
    db.execute(
        "INSERT INTO history (assignment_id, submission_id, question_id, actor, timestamp, before, after)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        (
            assignment_id,
            submission_id,
            question_id,
            actor,
            utc_now_iso(),
            to_json(before)?,
            &stored,
        ),
    )?;
    db.execute(
        "INSERT INTO events (assignment_id, submission_id, question_id, revision)
         VALUES (?1, ?2, ?3, ?4)",
        (assignment_id, submission_id, question_id, &after.revision),
    )?;
    Ok(())
}

/// Save a grade, its history, its receipt and its feedback work together.
/// `actor` is the signed-in person, `None` for the course's owner.
pub fn save_grade(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
    edit: &GradeEdit,
    actor: Option<&str>,
) -> Result<GradeSaveResult, SubmissionError> {
    if edit.analysis.chars().count() > ANALYSIS_LIMIT {
        return Err(SubmissionError::Invalid(
            "Write a comment of at most 50,000 characters.".into(),
        ));
    }
    let request_id = edit.request_id.to_string();
    let command = json!([assignment_id, submission_id, question_id, edit]).to_string();
    transact(course, |db| {
        let actor = actor_or_owner(db, actor)?;
        let receipt: Option<(String, String, String)> = db
            .query_row(
                "SELECT command, actor, result FROM receipts WHERE request_id=?1",
                [&request_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        if let Some((earlier, by, result)) = receipt {
            if earlier != command || by != actor {
                return Err(SubmissionError::Conflict(
                    "This save request ID was already used for a different edit.".into(),
                ));
            }
            return Ok(serde_json::from_str(&result).map_err(super::corrupt)?);
        }
        let before = stored_answer(db, assignment_id, submission_id, question_id)?;
        if before.revision != edit.expected_revision
            || before.context_revision != edit.expected_context_revision
        {
            return Err(SubmissionError::Changed {
                message: "This answer changed. Your draft is preserved; review the saved answer before retrying.".into(),
                current: Box::new(before),
            });
        }
        let revision: i64 = before.revision.parse().map_err(super::corrupt)?;
        let mut after = Answer {
            revision: (revision + 1).to_string(),
            points_awarded: grade_points(&before.question, edit)?,
            score_mode: edit.score_mode,
            rubric_labels: edit.rubric_labels.clone(),
            analysis: edit.analysis.clone(),
            page_changed: false,
            key_changed: false,
            ..before.clone()
        };
        // Whatever the key's scoring, an AI or an assistant believes, nothing
        // says which choice is right, so only a person may give this grade.
        if after.points_awarded.is_some() && before.question.awaits_choice() && !by_a_person(&actor)
        {
            return Err(SubmissionError::Invalid(NO_CORRECT_CHOICE.into()));
        }
        // A person who saves another score or other rubric items than an
        // unreviewed AI grade had has made the grade their own: the AI tag
        // is marked `overridden`, so the paper may go to Canvas. Saving the
        // same grade, with only the comment changed or nothing at all, is
        // not a review, and the tag keeps waiting for Confirm. The AI and
        // an assistant never review their own grades this way.
        if by_a_person(&actor)
            && tag::unreviewed(&before.analysis)
            && !same_grade(&before, &after)
            && let Some(marked) = tag::overridden(&after.analysis)
        {
            after.analysis = marked;
        }
        record(db, assignment_id, &before, &after, &actor)?;
        queue_feedback(db, assignment_id, submission_id)?;
        let result = GradeSaveResult { answer: after };
        db.execute(
            "INSERT INTO receipts VALUES (?1, ?2, ?3, ?4)",
            (&request_id, &actor, &command, to_json(&result)?),
        )?;
        Ok(result)
    })
}

/// What was read in an answer's picture, and by what.
#[derive(Debug, Clone, Copy)]
pub struct Reading<'a> {
    pub text: &'a str,
    pub source: &'a str,
    /// The service that read it.
    pub provider: &'a str,
}

/// Keep what was read in an answer's picture, unless the answer changed
/// since `expected_revision`. Its grade stays as it is.
pub fn save_reading(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
    reading: Reading<'_>,
    expected_revision: &str,
    actor: &str,
) -> Result<Answer, SubmissionError> {
    transact(course, |db| {
        let before = stored_answer(db, assignment_id, submission_id, question_id)?;
        if before.revision != expected_revision {
            return Err(SubmissionError::Changed {
                message: "This answer changed while it was being read.".into(),
                current: Box::new(before),
            });
        }
        let revision: i64 = before.revision.parse().map_err(super::corrupt)?;
        let after = Answer {
            revision: (revision + 1).to_string(),
            context_revision: context_revision(&before.question, reading.text),
            response_text: reading.text.to_string(),
            response_source: Some(reading.source.to_string()),
            response_provider: Some(reading.provider.to_string()),
            ..before.clone()
        };
        record(db, assignment_id, &before, &after, actor)?;
        Ok(after)
    })
}

/// Which choice means True and which means False, for each question whose
/// choices say only that. Answers keep the choice's letter, so without this
/// nobody could tell that a written "true" is choice A.
pub(super) struct TrueFalse {
    /// The letters, by version (empty for a key without versions) and question.
    letters: HashMap<(String, String), Vec<(bool, String)>>,
    first_version: String,
}

impl TrueFalse {
    /// Collect them from a whole answer key.
    pub(super) fn of(key: &QaDocument) -> Self {
        let mut letters = HashMap::new();
        let mut add = |version: &str, id: &str, choices: &[QaChoice]| {
            let meanings: Option<Vec<_>> = choices
                .iter()
                .map(|choice| Some((normalize_boolean(&choice.text)?, choice.label.clone())))
                .collect();
            if let Some(meanings) = meanings.filter(|meanings| meanings.len() == 2) {
                letters.insert((version.to_string(), id.to_string()), meanings);
            }
        };
        let unversioned = std::iter::once(("", &key.questions));
        let versions = key
            .version_questions
            .iter()
            .map(|(version, questions)| (version.as_str(), questions));
        for (version, questions) in unversioned.chain(versions) {
            for question in questions {
                add(version, &question.id, &question.choices);
                for part in &question.subquestions {
                    add(version, &part.id, &part.choices);
                }
            }
        }
        Self {
            letters,
            first_version: key
                .version_questions
                .keys()
                .next()
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// The letter a written "true", "f", "yes" or "0" stands for, if `answer`
    /// is to a true/false question.
    fn letter(&self, answer: &Answer) -> Option<&str> {
        let meant = normalize_boolean(&answer.response_text)?;
        // A paper of an unknown version is treated as the first version's.
        let version = answer.version.as_ref().unwrap_or(&self.first_version);
        self.letters
            .get(&(version.clone(), answer.question.id.clone()))?
            .iter()
            .find(|(meaning, _)| *meaning == meant)
            .map(|(_, letter)| letter.as_str())
    }
}

/// A choice as people write it: "b)", " B. " and "B" are one.
fn normal_choice(text: &str) -> String {
    text.trim()
        .trim_end_matches(['.', ')', ':'])
        .trim()
        .to_uppercase()
}

/// The set of choices in "A, C", "c a" or "AC".
fn choice_set(text: &str) -> BTreeSet<String> {
    let text = text.to_uppercase();
    let parts: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect();
    match parts[..] {
        // Letters written together, without anything between them.
        [together] => together.chars().map(String::from).collect(),
        _ => parts.into_iter().map(String::from).collect(),
    }
}

/// Whether a written number is one the key accepts. The whole answer has to
/// be that number: "3/4" or "5 or 6" only start with one. A unit must be the
/// key's; leaving it out is fine, because the question often prints it.
fn number_matches(text: &str, expected: &[String]) -> bool {
    let text = text.trim().trim_start_matches(['≈', '~', '=']);
    let Some(given) = parse_numeric_answer(text) else {
        return false;
    };
    // "5 ± 1" and "4 to 6" are not one number.
    let (Some(value), None) = (given.value, given.tolerance) else {
        return false;
    };
    parse_numeric_answers(expected).is_some_and(|accepted| {
        accepted
            .iter()
            .any(|spec| spec.matches(value) && (given.units.is_none() || given.units == spec.units))
    })
}

/// Text in which capitals and extra spaces don't count.
fn normal_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Whether what the student gave is what the key asks for.
fn matches_key(answer: &Answer, true_false: &TrueFalse) -> bool {
    let (question, given) = (&answer.question, answer.response_text.as_str());
    let expected = &question.expected_answers;
    match question.question_type {
        QuestionType::MultipleChoice => {
            let accepts = |choice: &str| {
                expected
                    .iter()
                    .any(|expected| normal_choice(expected) == normal_choice(choice))
            };
            accepts(given) || true_false.letter(answer).is_some_and(accepts)
        }
        QuestionType::MultipleAnswer => {
            choice_set(given)
                == expected
                    .iter()
                    .map(|expected| normal_choice(expected))
                    .collect()
        }
        QuestionType::Numeric => number_matches(given, expected),
        QuestionType::FreeResponse => {
            // With a picture or code in the key, its text is only part of the
            // answer it wants.
            question.answer_images.is_empty()
                && question.answer_code.is_none()
                && expected
                    .iter()
                    .any(|expected| normal_text(expected) == normal_text(given))
        }
    }
}

/// The grade the key gives an answer nobody has graded, if any.
///
/// A choice read from the student's mark is right or wrong. Anything else is
/// only ever right: text that differs from the key may still deserve points,
/// so it is left for a person and never scored zero.
pub(super) fn key_grade(answer: &Answer, true_false: &TrueFalse) -> Option<GradeEdit> {
    let question = &answer.question;
    let marked = answer.response_source.as_deref() == Some(MARKED_CHOICE)
        && question.question_type == QuestionType::MultipleChoice;
    if question.expected_answers.is_empty()
        || answer.response_text.trim().is_empty()
        || answer.response_source.as_deref() == Some(READ_ROUGHLY)
        || super::is_graded(answer)
    {
        return None;
    }
    let correct = matches_key(answer, true_false);
    if !correct && !marked {
        return None;
    }
    let kind = if correct {
        RubricOptionKind::Correct
    } else {
        RubricOptionKind::Incorrect
    };
    let option = question.rubric.iter().find(|option| option.kind == kind);
    Some(GradeEdit {
        request_id: uuid::Uuid::new_v4(),
        expected_context_revision: answer.context_revision.clone(),
        expected_revision: answer.revision.clone(),
        rubric_labels: option.iter().map(|option| option.label.clone()).collect(),
        analysis: String::new(),
        score_mode: if option.is_some() {
            ScoreMode::Rubric
        } else {
            ScoreMode::Manual
        },
        points_awarded: option.is_none().then_some(if correct {
            question.possible_points
        } else {
            0.0
        }),
        confirm_assigned: false,
    })
}

/// Score a new paper by the key: its circled choices, and the typed answers
/// that match. Returns how many were scored. A grader changes such a grade
/// like any other.
pub fn score_by_key(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<usize, SubmissionError> {
    let answers = super::answers(course, assignment_id, submission_id)?;
    score_answers_by_key(course, assignment_id, &answers)
}

/// Score these answers by the key, as they are after a reading. Only they are
/// looked at, so a grade someone took back on another answer stays away.
pub(crate) fn score_answers_by_key(
    course: &Course,
    assignment_id: &str,
    answers: &[Answer],
) -> Result<usize, SubmissionError> {
    let source = crate::assignments::source(course, assignment_id)?;
    let key = parse_qa_markdown(&source).map_err(|e| SubmissionError::Invalid(e.message))?;
    let true_false = TrueFalse::of(&key);
    let mut scored = 0;
    for answer in answers {
        let Some(edit) = key_grade(answer, &true_false) else {
            continue;
        };
        if super::read(course, |db| doubtful(db, assignment_id, answer))? {
            continue;
        }
        match save_grade(
            course,
            assignment_id,
            answer.submission_id,
            &answer.question.id,
            &edit,
            Some(ACTOR_BY_KEY),
        ) {
            Ok(_) => scored += 1,
            // Someone graded it meanwhile: theirs stands.
            Err(SubmissionError::Changed { .. } | SubmissionError::Conflict(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(scored)
}

/// Whether an answer's text was read too poorly to give points for. A circled
/// choice is scored all the same, and listed under "Needs a look".
pub(super) fn doubtful(
    db: &Connection,
    assignment_id: &str,
    answer: &Answer,
) -> Result<bool, SubmissionError> {
    if answer.response_source.as_deref() == Some(MARKED_CHOICE) {
        return Ok(false);
    }
    let paper = super::stored_document(db, assignment_id, answer.submission_id)?;
    Ok(paper
        .questions
        .iter()
        .find(|first| first.question_id == answer.question.id)
        .and_then(|first| first.confidence_in(answer))
        .is_some_and(|percent| percent < READ_WELL_ENOUGH))
}
