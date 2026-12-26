//! Carrying saved answers and grades over to a changed answer key.
//!
//! Every saved answer keeps its own copy of its question (wording, points,
//! accepted answers and rubric), so a grade can be shown and scored without
//! reading the answer key again. When a teacher changes the key of an
//! assignment that already has papers, those copies have to change with it.
//!
//! What happens to a grade depends on how it was given:
//!
//! - **By choosing rubric items:** the same items stay chosen and the points
//!   are worked out again. "Correct" on a question raised from 6 to 8 points
//!   becomes 8. A criterion put into a group, taken out of one or left in a
//!   renamed group is still the same item, though its label changed.
//! - **By the key alone** (a circled choice, or text that matched the key): the
//!   new key scores it again. Text that no longer matches is ungraded, because
//!   the key never says that a written answer is wrong. So is every answer to a
//!   choice question whose correct choice was taken away.
//! - **Not at all, because the choice question had no correct choice:** once
//!   the key names one, it scores the answers nobody graded meanwhile.
//! - **By typing a score:** the score stays. If the question's points changed,
//!   the answer is marked `key_changed` so a person looks at it again.

use super::grading::{ACTOR_BY_KEY, TrueFalse, doubtful, key_grade, record};
use super::{
    Answer, Question, RubricOption, ScoreMode, SubmissionError, actor_or_owner, context_revision,
    corrupt, graded_questions, is_graded, points_for, queue_feedback, refresh_feedback, to_json,
};
use crate::answer_key::AnswerKeyReplaced;
use crate::identity::longest_run;
use crate::qa::QaDocument;
use crate::qa::scoring::RubricOptionKind;
use rusqlite::Connection;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What to do with a grade the new rubric cannot hold, because an item it uses
/// is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnusableGrade {
    /// Refuse the new key: someone is editing it now and can change the edit.
    Refuse,
    /// Leave the answer ungraded, to be graded again: the key changed while the
    /// paper was off the assignment, and the paper has to be able to come back.
    Clear,
}

/// One answer before and after the new key.
struct Change {
    before: Answer,
    after: Answer,
    /// The key scored it, so the history names the key and not the teacher.
    by_key: bool,
}

impl Change {
    /// Whether the grade itself changed, not only the question beside it.
    fn regraded(&self) -> bool {
        self.before.rubric_labels != self.after.rubric_labels
            || self.before.points_awarded != self.after.points_awarded
    }
}

/// The graded questions of every version, looked up by version and question id.
struct KeyQuestions {
    by_place: HashMap<(String, String), Question>,
    /// The version used for a paper whose own version could not be told; empty
    /// for a key without versions.
    first_version: String,
}

impl KeyQuestions {
    fn of(document: &QaDocument) -> Self {
        let mut by_place = HashMap::new();
        let mut add = |version: &str, questions: Vec<Question>| {
            for question in questions {
                by_place.insert((version.to_string(), question.id.clone()), question);
            }
        };
        if document.version_questions.is_empty() {
            add("", graded_questions(&document.questions));
        }
        for (version, questions) in document.version_questions.iter() {
            add(version, graded_questions(questions));
        }
        Self {
            by_place,
            first_version: document
                .version_questions
                .keys()
                .next()
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// The version a paper (or an edit) without a version is treated as.
    fn version_or_first<'a>(&'a self, version: Option<&'a str>) -> &'a str {
        version.unwrap_or(&self.first_version)
    }

    fn find(&self, version: &str, question_id: &str) -> Option<&Question> {
        self.by_place
            .get(&(version.to_string(), question_id.to_string()))
    }
}

/// Old label to new label, for the rubric items that were reworded.
///
/// The two lists are lined up around the items that did not change. Between
/// those, when as many items were taken out as were put in, each new item is
/// taken to be the old one in the same place, reworded. When the numbers
/// differ nobody can tell which became which, so nothing is guessed.
fn reworded_items(before: &[RubricOption], after: &[RubricOption]) -> HashMap<String, String> {
    fn pair_up(
        before: &[(&str, f64)],
        after: &[(&str, f64)],
        renames: &mut HashMap<String, String>,
    ) {
        let (i, j, run) = longest_run(before, after);
        if run == 0 {
            if before.len() == after.len() {
                for ((old, _), (new, _)) in before.iter().zip(after) {
                    if old != new {
                        renames.insert((*old).to_string(), (*new).to_string());
                    }
                }
            }
            return;
        }
        // The unchanged run splits both lists; compare what is on each side.
        pair_up(&before[..i], &after[..j], renames);
        pair_up(&before[i + run..], &after[j + run..], renames);
    }
    fn items(rubric: &[RubricOption]) -> Vec<(&str, f64)> {
        rubric
            .iter()
            .map(|option| (option.label.as_str(), option.points_delta))
            .collect()
    }
    let mut renames = HashMap::new();
    pair_up(&items(before), &items(after), &mut renames);
    renames
}

/// A criterion's own name: its label without Partially Correct and without
/// its group. `None` for an item that is no partial credit.
fn criterion_name(option: &RubricOption) -> Option<&str> {
    if option.kind != RubricOptionKind::Partial {
        return None;
    }
    let label = option.label.strip_prefix("Partially Correct - ")?;
    match &option.group {
        None => Some(label),
        Some(group) => label.strip_prefix(group.as_str())?.strip_prefix(" - "),
    }
}

/// Old label to new label, for the criteria that only moved: into a group,
/// out of one, or with their group's name. A criterion counts as moved when
/// its label is gone, exactly one new label has its name, and no other label
/// that is gone had that name. Otherwise nothing is guessed.
fn moved_items(before: &[RubricOption], after: &[RubricOption]) -> HashMap<String, String> {
    // The criteria of `rubric` whose label the `other` rubric does not have.
    fn only_in<'a>(
        rubric: &'a [RubricOption],
        other: &[RubricOption],
    ) -> Vec<(&'a str, &'a RubricOption)> {
        rubric
            .iter()
            .filter(|option| !other.iter().any(|item| item.label == option.label))
            .filter_map(|option| Some((criterion_name(option)?, option)))
            .collect()
    }
    let (gone, new) = (only_in(before, after), only_in(after, before));
    let mut moves = HashMap::new();
    for (name, old) in &gone {
        let mut named = new.iter().filter(|(other, _)| other == name);
        let alone = gone.iter().filter(|(other, _)| other == name).count() == 1;
        if let (Some((_, option)), None, true) = (named.next(), named.next(), alone)
            // Without a group on either side it did not move.
            && (old.group.is_some() || option.group.is_some())
        {
            moves.insert(old.label.clone(), option.label.clone());
        }
    }
    moves
}

/// The answers whose latest grade the key gave, as (paper, question id).
pub(super) fn graded_by_key(
    db: &Connection,
    assignment_id: &str,
) -> Result<HashSet<(i64, String)>, SubmissionError> {
    // An entry where the answer's text or its reader changed is a new reading,
    // not a grade, so it does not count. SQLite fills `actor` from the row that
    // has the highest id, which is the latest one.
    let mut statement = db.prepare(
        "SELECT submission_id, question_id, actor, max(id) FROM history
         WHERE assignment_id=?1
         AND before->>'$.response_text' IS after->>'$.response_text'
         AND before->>'$.response_source' IS after->>'$.response_source'
         GROUP BY submission_id, question_id",
    )?;
    let rows = statement.query_map([assignment_id], |row| {
        Ok(((row.get(0)?, row.get(1)?), row.get::<_, String>(2)?))
    })?;
    let mut found = HashSet::new();
    for row in rows {
        let (place, actor) = row?;
        if actor == ACTOR_BY_KEY {
            found.insert(place);
        }
    }
    Ok(found)
}

/// The answers whose grade was ever changed by anyone but the key, as (paper,
/// question id). One of these without a grade had it taken back on purpose.
fn graded_by_others(
    db: &Connection,
    assignment_id: &str,
) -> Result<HashSet<(i64, String)>, SubmissionError> {
    let mut statement = db.prepare(
        "SELECT DISTINCT submission_id, question_id FROM history
         WHERE assignment_id=?1 AND actor<>?2
         AND (before->>'$.points_awarded' IS NOT after->>'$.points_awarded'
              OR before->>'$.rubric_labels' IS NOT after->>'$.rubric_labels')",
    )?;
    let rows = statement.query_map([assignment_id, ACTOR_BY_KEY], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Every saved answer of an assignment with its paper's version, paper by paper.
pub(super) fn saved_answers(
    db: &Connection,
    assignment_id: &str,
) -> Result<Vec<(Option<String>, Answer)>, SubmissionError> {
    let mut statement = db.prepare(
        "SELECT s.version, a.value FROM answers a
         JOIN submissions s ON s.assignment_id = a.assignment_id AND s.id = a.submission_id
         WHERE a.assignment_id=?1 ORDER BY a.submission_id, a.rowid",
    )?;
    let rows = statement.query_map([assignment_id], |row| {
        Ok((row.get(0)?, row.get::<_, String>(1)?))
    })?;
    let mut found = Vec::new();
    for row in rows {
        let (version, value) = row?;
        found.push((version, serde_json::from_str(&value).map_err(corrupt)?));
    }
    Ok(found)
}

/// Give `before` its new question and work its grade out again. `labels` are
/// its chosen rubric items under their new names, all of them in the new rubric.
/// `scored_by_key` is given when the key scored it, with the new key's
/// true/false questions.
fn carried(
    before: Answer,
    question: &Question,
    labels: Vec<String>,
    scored_by_key: Option<&TrueFalse>,
) -> Result<Change, SubmissionError> {
    let revision: i64 = before.revision.parse().map_err(corrupt)?;
    let points_changed = before.question.possible_points != question.possible_points;
    let mut after = Answer {
        context_revision: context_revision(question, &before.response_text),
        // Raised even when the grade stays, so a grader who has this answer
        // open is shown the new question instead of saving against the old one.
        revision: (revision + 1).to_string(),
        question: question.clone(),
        ..before.clone()
    };

    if let Some(true_false) = scored_by_key {
        // Scored as if nobody had graded it yet, which is when the key scores.
        let ungraded = Answer {
            points_awarded: None,
            rubric_labels: Vec::new(),
            ..after.clone()
        };
        if let Some(grade) = key_grade(&ungraded, true_false) {
            after.points_awarded = match grade.score_mode {
                ScoreMode::Rubric => points_for(question, &grade.rubric_labels)?,
                ScoreMode::Manual => grade.points_awarded,
            };
            after.rubric_labels = grade.rubric_labels;
            after.score_mode = grade.score_mode;
            return Ok(Change {
                before,
                after,
                by_key: true,
            });
        }
        // Text that matched the old key but not this one, or a circled choice
        // of a question that now has no correct choice, or several: the key
        // can no longer say what it is worth, so a person grades it. Recorded
        // as the key's change, so that undoing it scores the answer again.
        after.points_awarded = None;
        after.rubric_labels = Vec::new();
        after.score_mode = ScoreMode::Rubric;
        return Ok(Change {
            before,
            after,
            by_key: true,
        });
    }

    match before.score_mode {
        // With no item left (see `UnusableGrade::Clear`) this gives no points.
        ScoreMode::Rubric if !before.rubric_labels.is_empty() => {
            after.points_awarded = points_for(question, &labels).map_err(|why| {
                SubmissionError::Invalid(format!(
                    "Submission {} has a grade on question {} that the new rubric does not \
                     allow: {why}",
                    before.submission_id, question.id
                ))
            })?;
            after.rubric_labels = labels;
        }
        // Only a person knows what a typed score should be now.
        ScoreMode::Manual if before.points_awarded.is_some() && points_changed => {
            after.key_changed = true;
        }
        _ => {}
    }
    Ok(Change {
        before,
        after,
        by_key: false,
    })
}

/// Bring every saved answer of an assignment up to the answer key `document`.
///
/// `edited` is the (version, question id) whose rubric was edited on its own:
/// grades follow the items reworded there. `actor` is the signed-in person who
/// changed the key, `None` for the course's owner.
///
/// Everything is checked before anything is written. `unusable` says what
/// happens to a grade that uses a rubric item the new key no longer has. Call it inside the
/// transaction that stores the key, so both are saved or neither is.
pub(crate) fn carry_to_key(
    db: &Connection,
    assignment_id: &str,
    document: &QaDocument,
    edited: Option<(Option<&str>, &str)>,
    unusable: UnusableGrade,
    actor: Option<&str>,
) -> Result<AnswerKeyReplaced, SubmissionError> {
    let key = KeyQuestions::of(document);
    let edited = edited.map(|(version, id)| (key.version_or_first(version), id));
    let by_key = graded_by_key(db, assignment_id)?;
    let by_others = graded_by_others(db, assignment_id)?;
    let true_false = TrueFalse::of(document);
    let mut changes = Vec::new();
    // How many saved grades use each rubric item that is gone.
    let mut gone: BTreeMap<String, usize> = BTreeMap::new();

    for (version, before) in saved_answers(db, assignment_id)? {
        let version = key.version_or_first(version.as_deref());
        let Some(question) = key.find(version, &before.question.id) else {
            continue;
        };
        if before.question == *question {
            continue;
        }
        let (old, new) = (&before.question.rubric, &question.rubric);
        let mut renames = moved_items(old, new);
        if edited == Some((version, question.id.as_str())) {
            // What moved is settled, so only the rest can be reworded.
            let rest = |rubric: &[RubricOption], moved: &dyn Fn(&String) -> bool| {
                let mut rest = rubric.to_vec();
                rest.retain(|option| !moved(&option.label));
                rest
            };
            let old = rest(old, &|label| renames.contains_key(label));
            let new = rest(new, &|label| renames.values().any(|moved| moved == label));
            renames.extend(reworded_items(&old, &new));
        }
        let mut labels: Vec<String> = before
            .rubric_labels
            .iter()
            .map(|label| renames.get(label).unwrap_or(label).clone())
            .collect();
        let missing: Vec<&String> = labels
            .iter()
            .filter(|label| !question.rubric.iter().any(|item| item.label == **label))
            .collect();
        if unusable == UnusableGrade::Clear {
            // Part of a grade would be a wrong grade, so all of it goes.
            if !missing.is_empty() || points_for(question, &labels).is_err() {
                labels.clear();
            }
        } else if !missing.is_empty() {
            for label in missing {
                *gone.entry(label.clone()).or_default() += 1;
            }
            continue;
        }
        let place = (before.submission_id, before.question.id.clone());
        let key_scores = if before.question.awaits_choice() {
            // The first correct choice of this question: score what a new paper
            // would be scored for, and leave what a person decided or what was
            // read too poorly.
            !is_graded(&before)
                && !by_others.contains(&place)
                && !doubtful(db, assignment_id, &before)?
        } else {
            by_key.contains(&place)
        };
        let scored_by_key = key_scores.then_some(&true_false);
        changes.push(carried(before, question, labels, scored_by_key)?);
    }

    if let Some((label, count)) = gone.into_iter().max_by_key(|(_, count)| *count) {
        let grades = if count == 1 {
            "grade uses"
        } else {
            "grades use"
        };
        return Err(SubmissionError::Invalid(format!(
            "{count} saved {grades} the rubric item “{label}”, so it cannot be removed. Rename \
             it on the grading page instead, or change those grades first."
        )));
    }
    store(db, assignment_id, &changes, actor)
}

/// Write the changed answers, the history of changed grades, and the feedback
/// PDFs that have to be made again.
fn store(
    db: &Connection,
    assignment_id: &str,
    changes: &[Change],
    actor: Option<&str>,
) -> Result<AnswerKeyReplaced, SubmissionError> {
    let actor = actor_or_owner(db, actor)?;
    let mut done = AnswerKeyReplaced::default();
    // Papers with a changed grade, and papers where only the points a question
    // is out of changed. A paper's PDF is queued once, however many answers did.
    let (mut regraded, mut reprinted) = (HashSet::new(), HashSet::new());
    for change in changes {
        let (before, after) = (&change.before, &change.after);
        done.refreshed += 1;
        if change.regraded() {
            done.regraded += 1;
            let by = if change.by_key { ACTOR_BY_KEY } else { &actor };
            record(db, assignment_id, before, after, by)?;
            regraded.insert(after.submission_id);
            continue;
        }
        db.execute(
            "UPDATE answers SET value=?4
             WHERE assignment_id=?1 AND submission_id=?2 AND question_id=?3",
            (
                assignment_id,
                after.submission_id,
                &after.question.id,
                to_json(after)?,
            ),
        )?;
        if before.question.possible_points != after.question.possible_points {
            reprinted.insert(after.submission_id);
        }
    }
    for paper in &regraded {
        queue_feedback(db, assignment_id, *paper)?;
    }
    for paper in reprinted.difference(&regraded) {
        refresh_feedback(db, assignment_id, *paper)?;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qa::scoring::RubricSelectionMode;

    fn rubric(items: &[(&str, f64)]) -> Vec<RubricOption> {
        items
            .iter()
            .map(|(label, points_delta)| RubricOption {
                label: (*label).into(),
                points_delta: *points_delta,
                kind: RubricOptionKind::Partial,
                selection_mode: RubricSelectionMode::Checklist,
                default_comment: None,
                group: None,
                pick_one: false,
            })
            .collect()
    }

    /// Partial credit as (group, criterion, points); no group for "".
    fn partial(items: &[(&str, &str, f64)]) -> Vec<RubricOption> {
        items
            .iter()
            .flat_map(|(group, name, points)| {
                let inside = if group.is_empty() {
                    String::new()
                } else {
                    format!("{group} - ")
                };
                let mut options =
                    rubric(&[(&format!("Partially Correct - {inside}{name}"), *points)]);
                options[0].group = Some(group.to_string()).filter(|group| !group.is_empty());
                options
            })
            .collect()
    }

    #[test]
    fn a_criterion_moved_into_a_group_or_with_a_renamed_group_is_the_same_item() {
        let moved = |before: &[(&str, &str, f64)], after: &[(&str, &str, f64)]| {
            let mut found: Vec<_> = moved_items(&partial(before), &partial(after))
                .into_iter()
                .map(|(old, new)| format!("{old} > {new}").replace("Partially Correct - ", ""))
                .collect();
            found.sort();
            found
        };
        let flat = [("", "Semicolon", -1.0), ("", "Loop", -2.0)];
        let grouped = [("Syntax", "Semicolon", -1.0), ("Logic", "Loop", -2.0)];
        assert_eq!(
            moved(&flat, &grouped),
            ["Loop > Logic - Loop", "Semicolon > Syntax - Semicolon"]
        );
        assert_eq!(moved(&grouped, &flat).len(), 2);
        // The group was renamed, though another group has the same criterion.
        assert_eq!(
            moved(
                &[("Syntax", "Minor", -1.0), ("Logic", "Minor", -2.0)],
                &[("Form", "Minor", -1.0), ("Logic", "Minor", -2.0)],
            ),
            ["Syntax - Minor > Form - Minor"]
        );
        // Two of one name: nobody can tell which became which.
        assert!(
            moved(
                &[("Syntax", "Minor", -1.0), ("Logic", "Minor", -2.0)],
                &[("Form", "Minor", -1.0), ("Thought", "Minor", -2.0)],
            )
            .is_empty()
        );
        assert!(moved(&flat, &[("Syntax", "Colon", -1.0)]).is_empty());
    }

    #[test]
    fn an_item_edited_in_place_is_the_same_item_reworded() {
        let before = rubric(&[("Correct", 0.0), ("Sloppy", -2.0), ("Incorrect", -10.0)]);
        let after = rubric(&[("Correct", 0.0), ("Untidy", -3.0), ("Incorrect", -10.0)]);
        assert_eq!(
            reworded_items(&before, &after),
            HashMap::from([("Sloppy".into(), "Untidy".into())])
        );
    }

    #[test]
    fn removed_added_and_repointed_items_are_not_renames() {
        let long = rubric(&[("Correct", 0.0), ("Sloppy", -2.0), ("Incorrect", -10.0)]);
        let short = rubric(&[("Correct", 0.0), ("Incorrect", -10.0)]);
        let repointed = rubric(&[("Correct", 0.0), ("Sloppy", -4.0), ("Incorrect", -10.0)]);
        for (before, after) in [(&long, &short), (&short, &long), (&long, &repointed)] {
            assert!(reworded_items(before, after).is_empty());
        }
    }
}
