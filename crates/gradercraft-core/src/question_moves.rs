//! Keeping answer boxes with their questions when the questions change.
//!
//! This is about assignments printed from a PDF the teacher uploaded. The
//! outline of a PDF GraderCraft makes is made again when its questions change
//! (see `template::refresh`), so nothing has to be carried along there.
//!
//! Such an assignment has a box on the printed page for each question that
//! takes an answer. A box names its question by position (`q1`,
//! `q2a`), so after a question is added, removed or moved the same name can
//! mean another question. The question editor therefore sends the edits it
//! made along with the new answer key. They are applied again here to learn
//! where each question came from (its "origin"), and each box follows.
//!
//! The Markdown view sends no edits, so there only changes that leave every
//! question in its place are accepted.

use crate::assignments::AssignmentError;
use crate::outline::{moved_questions_in, outline_versions, question_structure, version_questions};
use crate::outline_edit::question_id;
use crate::qa::editing::{QuestionEdit, QuestionEdits, edit_qa_markdown};
use crate::qa::{QaDocument, QaQuestion, parse_qa_markdown, splitlines_keepends};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Why a save is refused when the stored key is not the one the edits were
/// made on.
pub(crate) const REOPEN: &str = "This assignment changed. Reopen it before saving.";

/// Why a save that adds or removes questions without the question editor's
/// edits is refused on an assignment printed from the teacher's own PDF.
pub const OUTLINE_MOVED: &str = "This assignment uses your own PDF. Add, remove or reorder questions \
     on the Answers & rubric page (not in the Markdown view), so their answer boxes move with \
     them.";

const UNKNOWN_ORIGIN: &str = "Could not tell which question each one came from.";

/// For each version, the origin of each graded question in order: the line of
/// the old key it was on, or `None` for a new question.
type Origins = Vec<(String, Vec<Option<usize>>)>;

/// Refuse a key that changes the number, grouping or order of the questions
/// of `versions`: for saves that cannot say where each question went. The
/// versions to name are those whose boxes stay as they are.
pub(crate) fn require_same_places(
    before: &QaDocument,
    after: &QaDocument,
    versions: &[String],
) -> Result<(), AssignmentError> {
    let structure = |document: &QaDocument| {
        let mut structure = question_structure(document);
        structure.retain(|(version, _)| versions.contains(version));
        structure
    };
    if structure(before) != structure(after) {
        return Err(AssignmentError::Conflict(OUTLINE_MOVED.into()));
    }
    // Two questions that swapped places leave the structure unchanged.
    let moved = moved_questions_in(before, after, versions);
    if moved.is_empty() {
        return Ok(());
    }
    let boxes = if moved.len() > 1 {
        "their answer boxes"
    } else {
        "its answer box"
    };
    Err(AssignmentError::Conflict(format!(
        "{} moved to another place, but {boxes} would stay behind. Add, remove or reorder \
         questions on the Answers & rubric page (not in the Markdown view), so their answer \
         boxes move with them.",
        moved.join(", ")
    )))
}

/// The region maps (the stored boxes) of each version after `edits` turned
/// the key `stored` into `source`. `regions` holds each version's map before.
/// Refused when the edits do not make exactly `source`.
pub(crate) fn carried_regions(
    stored: &str,
    source: &str,
    edits: &QuestionEdits,
    regions: &[(String, Value)],
) -> Result<Vec<(String, Value)>, AssignmentError> {
    let replayed = edit_qa_markdown(stored, &edits.edits, edits.metadata.as_ref());
    // Without this check, boxes could follow edits that are not the ones saved.
    if replayed.ok().as_deref() != Some(source) {
        return Err(AssignmentError::Conflict(REOPEN.into()));
    }
    let before = parse_qa_markdown(stored)?;
    let after = parse_qa_markdown(source)?;
    question_origins(stored, &before, &after, edits)
        .and_then(|origins| carry_boxes(&before, &after, &origins, regions))
        .map_err(AssignmentError::Conflict)
}

/// The ids of the questions that take an answer, with the line each is on:
/// the parts of a question, or the question itself when it has none.
fn graded(questions: &[QaQuestion]) -> Vec<(&str, Option<usize>)> {
    questions
        .iter()
        .flat_map(|question| {
            if question.subquestions.is_empty() {
                vec![(question.id.as_str(), question.source_line.0)]
            } else {
                let parts = question.subquestions.iter();
                parts
                    .map(|part| (part.id.as_str(), part.source_line.0))
                    .collect()
            }
        })
        .collect()
}

/// The wording of every question and part, by the line it is on.
fn prompts(document: &QaDocument) -> HashMap<usize, String> {
    let mut found = HashMap::new();
    for version in outline_versions(document) {
        for question in version_questions(document, &version) {
            let parts = question.subquestions.iter();
            let items = std::iter::once((question.source_line.0, &question.prompt))
                .chain(parts.map(|part| (part.source_line.0, &part.prompt)));
            for (line, prompt) in items {
                if let Some(line) = line {
                    found.insert(line, prompt.clone());
                }
            }
        }
    }
    found
}

/// A marker to write into a question: `⟦L5⟧` for the question on line 5 of
/// the old key, `⟦N⟧` for a new one. Nobody types these brackets.
fn marker(origin: Option<usize>) -> String {
    match origin {
        Some(line) => format!("⟦L{line}⟧"),
        None => "⟦N⟧".into(),
    }
}

/// `prompt` with `mark` at the end of its first line, because the points are
/// read from the start of that line.
fn marked_prompt(prompt: &str, mark: &str) -> String {
    match prompt.split_once('\n') {
        Some((first, rest)) => format!("{first} {mark}\n{rest}"),
        None => format!("{prompt} {mark}"),
    }
    .trim_start()
    .to_string()
}

/// The origin its one marker gives a question; the outer `None` when it has
/// no marker, or more than one.
fn read_marker(prompt: &str) -> Option<Option<usize>> {
    let mut found = prompt.split('⟦').skip(1).filter_map(|rest| {
        let (inside, _) = rest.split_once('⟧')?;
        if inside == "N" {
            return Some(None);
        }
        inside.strip_prefix('L')?.parse().ok().map(Some)
    });
    let origin = found.next()?;
    found.next().is_none().then_some(origin)
}

/// Where each question of `after` came from. The same edits are applied to a
/// copy of the old key whose questions each carry a marker, and the markers
/// are read back in the new order.
fn question_origins(
    stored: &str,
    before: &QaDocument,
    after: &QaDocument,
    edits: &QuestionEdits,
) -> Result<Origins, String> {
    let unknown = || UNKNOWN_ORIGIN.to_string();
    let originals = prompts(before);
    let mut lines: Vec<String> = splitlines_keepends(stored)
        .into_iter()
        .map(str::to_string)
        .collect();
    for &number in originals.keys() {
        let line = number
            .checked_sub(1)
            .and_then(|index| lines.get_mut(index))
            .ok_or_else(unknown)?;
        // Before the line ending, which may be `\r\n`.
        let end = line.trim_end_matches(['\r', '\n']).len();
        line.insert_str(end, &format!(" {}", marker(Some(number))));
    }
    let marked_source = lines.concat();
    let marked_prompts = prompts(&parse_qa_markdown(&marked_source).map_err(|_| unknown())?);

    let mut split = HashSet::new();
    let marked_edits: Vec<QuestionEdit> = edits
        .edits
        .iter()
        .map(|edit| {
            let saved_line = usize::try_from(edit.source_line).ok();
            let prompt = match saved_line {
                // Unchanged wording must stay unchanged, marker included, so
                // the editing code leaves the same lines alone as before.
                Some(line) if originals.get(&line) == Some(&edit.prompt) => {
                    marked_prompts.get(&line).cloned().unwrap_or_default()
                }
                Some(line) => marked_prompt(&edit.prompt, &marker(Some(line))),
                None => {
                    // The part that took over a split question's answer keeps
                    // its box. There is one box, so only one part can.
                    let parent = edit
                        .parent_source_line
                        .filter(|_| edit.from_parent && !edit.remove)
                        .and_then(|line| usize::try_from(line).ok())
                        .filter(|line| split.insert(*line));
                    marked_prompt(&edit.prompt, &marker(parent))
                }
            };
            QuestionEdit {
                prompt,
                ..edit.clone()
            }
        })
        .collect();
    let marked = edit_qa_markdown(&marked_source, &marked_edits, edits.metadata.as_ref())
        .map_err(|_| unknown())?;
    let marked = parse_qa_markdown(&marked).map_err(|_| unknown())?;
    // The markers must not have changed which questions the edits make.
    if question_structure(&marked) != question_structure(after) {
        return Err(unknown());
    }
    let found = prompts(&marked);
    outline_versions(&marked)
        .into_iter()
        .map(|version| {
            let origins = graded(version_questions(&marked, &version))
                .into_iter()
                .map(|(_, line)| read_marker(found.get(&line?)?))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(unknown)?;
            Ok((version, origins))
        })
        .collect()
}

/// Give each version's boxes the new names of their questions. The box of a
/// removed question goes, and a new question has none until one is drawn.
fn carry_boxes(
    before: &QaDocument,
    after: &QaDocument,
    origins: &Origins,
    regions: &[(String, Value)],
) -> Result<Vec<(String, Value)>, String> {
    let old_versions = outline_versions(before);
    regions
        .iter()
        .map(|(version, map)| {
            // A renamed or removed version would leave its template behind.
            let origins = origins
                .iter()
                .find(|(name, _)| name == version && old_versions.contains(name))
                .map(|(_, origins)| origins)
                .ok_or("Add or remove versions on the Outline page.")?;
            let old_ids: HashMap<usize, &str> = graded(version_questions(before, version))
                .into_iter()
                .filter_map(|(id, line)| Some((line?, id)))
                .collect();
            let boxes: HashMap<String, &Value> = map["questions"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(index, raw)| (question_id(raw, index), raw))
                .collect();
            let carried = graded(version_questions(after, version))
                .into_iter()
                .zip(origins)
                .enumerate()
                .filter_map(|(index, ((id, _), origin))| {
                    let mut moved = (*boxes.get(*old_ids.get(&(*origin)?)?)?).clone();
                    moved["id"] = id.into();
                    // Numbers count the version's graded questions from 1, as
                    // they do when the outline page saves its boxes.
                    moved["number"] = (index + 1).into();
                    Some(moved)
                })
                .collect();
            let mut map = map.clone();
            map["questions"] = Value::Array(carried);
            Ok((version.clone(), map))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qa::editing::{DocumentEdit, QuestionOrder};
    use serde_json::json;

    const KEY: &str = "---\ntitle: T\n---\n\n\
        - (1 points) A\n\
        - (2 points) B\n  - (1 points) B1\n  - (1 points) B2\n\
        - (3 points) C\n";
    // The line each question of `KEY` is on.
    const A: i64 = 5;
    const B: i64 = 6;
    const C: i64 = 9;

    /// An edit that changes nothing: the question on `line` as it is.
    fn same(source: &str, line: i64) -> QuestionEdit {
        let document = parse_qa_markdown(source).unwrap();
        for version in outline_versions(&document) {
            for q in version_questions(&document, &version) {
                if q.source_line.0 == Some(line as usize) {
                    return QuestionEdit {
                        source_line: line,
                        prompt: q.prompt.clone(),
                        points: q.points,
                        ..QuestionEdit::default()
                    };
                }
            }
        }
        panic!("no question on line {line}");
    }

    fn removed(source: &str, line: i64) -> QuestionEdit {
        QuestionEdit {
            remove: true,
            ..same(source, line)
        }
    }

    fn only(edits: Vec<QuestionEdit>) -> QuestionEdits {
        QuestionEdits {
            edits,
            metadata: None,
        }
    }

    /// A region map with one box per id; `x` tells the boxes apart.
    fn boxes(ids: &[(&str, f64)]) -> Value {
        let questions: Vec<Value> = ids
            .iter()
            .map(|(id, x)| json!({ "id": id, "page": 1, "bbox": [x, 0.1, 0.2, 0.1] }))
            .collect();
        json!({ "source": { "pages": 1 }, "questions": questions })
    }

    /// The boxes after `edits`, as `(id, x)`, for every version in `maps`.
    fn carried(
        source: &str,
        edits: &QuestionEdits,
        maps: &[(String, Value)],
    ) -> Result<Vec<Vec<(String, f64)>>, AssignmentError> {
        let after = edit_qa_markdown(source, &edits.edits, edits.metadata.as_ref()).unwrap();
        Ok(carried_regions(source, &after, edits, maps)?
            .iter()
            .map(|(_, map)| {
                let list = map["questions"].as_array().unwrap();
                list.iter()
                    .map(|q| {
                        let id = q["id"].as_str().unwrap().to_string();
                        (id, q["bbox"][0].as_f64().unwrap())
                    })
                    .collect()
            })
            .collect())
    }

    /// [`carried`] for `KEY`, whose boxes A, B1, B2 and C are at 0.1 to 0.4.
    fn after(edits: QuestionEdits) -> Vec<(String, f64)> {
        let map = boxes(&[("q1", 0.1), ("q2a", 0.2), ("q2b", 0.3), ("q3", 0.4)]);
        carried(KEY, &edits, &[(String::new(), map)])
            .unwrap()
            .remove(0)
    }

    fn expect(ids: &[(&str, f64)]) -> Vec<(String, f64)> {
        ids.iter().map(|(id, x)| (id.to_string(), *x)).collect()
    }

    #[test]
    fn boxes_follow_removed_added_reworded_and_reordered_questions() {
        let unchanged = expect(&[("q1", 0.1), ("q2a", 0.2), ("q2b", 0.3), ("q3", 0.4)]);
        assert_eq!(after(only(vec![])), unchanged);
        assert_eq!(after(only(vec![same(KEY, A), same(KEY, B)])), unchanged);
        assert_eq!(
            after(only(vec![removed(KEY, A)])),
            expect(&[("q1a", 0.2), ("q1b", 0.3), ("q2", 0.4)])
        );
        let new = QuestionEdit {
            source_line: -1,
            points: same(KEY, C).points,
            ..QuestionEdit::default()
        };
        assert_eq!(after(only(vec![new])), unchanged); // and no box for q4
        let reworded = QuestionEdit {
            prompt: "C, reworded\nwith two lines".into(),
            ..same(KEY, C)
        };
        assert_eq!(after(only(vec![reworded])), unchanged);
        let order = QuestionEdits {
            edits: vec![],
            metadata: Some(DocumentEdit {
                title: "T".into(),
                question_orders: Some(vec![QuestionOrder {
                    version: String::new(),
                    source_lines: vec![C, A, B],
                    parent_source_line: None,
                }]),
                ..DocumentEdit::default()
            }),
        };
        assert_eq!(
            after(order),
            expect(&[("q1", 0.4), ("q2", 0.1), ("q3a", 0.2), ("q3b", 0.3)])
        );
    }

    #[test]
    fn a_split_question_gives_its_box_to_the_part_with_its_answer() {
        let part = |line: i64, from_parent: bool| QuestionEdit {
            source_line: line,
            points: same(KEY, A).points,
            parent_source_line: Some(A),
            from_parent,
            ..QuestionEdit::default()
        };
        let edits = only(vec![same(KEY, A), part(-1, true), part(-2, false)]);
        assert_eq!(
            after(edits),
            expect(&[("q1a", 0.1), ("q2a", 0.2), ("q2b", 0.3), ("q3", 0.4)])
        );
    }

    #[test]
    fn each_version_keeps_its_own_boxes_and_versions_cannot_change() {
        let source = "---\ntitle: T\n---\n\n\
            ## Version A\n\n- (1 points) One\n- (1 points) Two\n\n\
            ## Version B\n\n- (1 points) One\n- (1 points) Two\n";
        let map = || boxes(&[("q1", 0.1), ("q2", 0.2)]);
        let maps = [("A".to_string(), map()), ("B".to_string(), map())];
        assert_eq!(
            carried(source, &only(vec![removed(source, 7)]), &maps).unwrap(),
            [expect(&[("q1", 0.2)]), expect(&[("q1", 0.1), ("q2", 0.2)])]
        );
        // A map stored for a version the key does not have is refused.
        let gone = [("C".to_string(), map())];
        assert!(matches!(
            carried(source, &only(vec![]), &gone),
            Err(AssignmentError::Conflict(m)) if m.contains("Outline page")
        ));
    }

    #[test]
    fn windows_line_endings_are_kept_apart_from_the_markers() {
        let source = KEY.replace('\n', "\r\n");
        let map = boxes(&[("q1", 0.1), ("q2a", 0.2), ("q2b", 0.3), ("q3", 0.4)]);
        assert_eq!(
            carried(
                &source,
                &only(vec![removed(&source, A)]),
                &[(String::new(), map)]
            )
            .unwrap(),
            [expect(&[("q1a", 0.2), ("q1b", 0.3), ("q2", 0.4)])]
        );
    }

    #[test]
    fn edits_that_do_not_make_the_saved_key_are_refused() {
        let other = format!("{KEY}- (1 points) D\n");
        let maps = [(String::new(), boxes(&[]))];
        assert!(matches!(
            carried_regions(KEY, &other, &only(vec![removed(KEY, A)]), &maps),
            Err(AssignmentError::Conflict(m)) if m == REOPEN
        ));
    }
}
