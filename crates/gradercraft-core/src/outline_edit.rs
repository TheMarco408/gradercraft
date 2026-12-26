//! Saving an assignment's outline, moving its boxes, and recording that the
//! teacher checked them. Finding the areas is in [`crate::answer_areas`].
//!
//! The outline is the answer key's question tree joined to the boxes drawn
//! on the template. Saving it rewrites the key's questions (titles and
//! points) and stores the boxes as the version's region map.
//!
//! Once papers are scanned, only the boxes may move: each paper's answers
//! under a moved box are queued to be cut again (`scans::jobs`).

use crate::assignment_pdf::TemplateError;
use crate::assignments::{self, AssignmentError, record_event};
use crate::course::{Course, CourseError};
use crate::outline::{
    self, AssignmentOutline, BOXES_ONLY, RegionBox, region_box, version_questions,
};
use crate::page_match::in_parallel;
use crate::pdf::{PdfDocument, PdfError, rgba_png};
use crate::qa::{
    OrderedMap, Points, QaDocument, QaQuestion, QaRubricItem, QaSubquestion, normalize_points,
    parse_qa_markdown, render_qa_markdown,
};
use crate::scans::moves::queue_recut;
use crate::submissions::asset_path;
use crate::template::{self, upsert_outline};
use gradercraft_vision::{Gray, Marks, OVERLAY_WIDTH, Rgb};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{Value, json};

/// The smallest a box may be, as a fraction of its page.
pub const MIN_BOX_SIZE: f64 = 0.005;

const NOT_FOUND_TEMPLATE: &str = "Upload a template before drawing the outline.";

/// A part of a question, as the outline editor sends it.
#[derive(Debug, Clone, Deserialize)]
pub struct OutlinePartInput {
    pub title: String,
    pub points: f64,
    #[serde(default)]
    pub boxes: Vec<RegionBox>,
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OutlineQuestionInput {
    pub title: String,
    pub points: f64,
    #[serde(default)]
    pub boxes: Vec<RegionBox>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub parts: Vec<OutlinePartInput>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OutlineInput {
    #[serde(default)]
    pub questions: Vec<OutlineQuestionInput>,
    #[serde(default)]
    pub name_box: Option<RegionBox>,
    #[serde(default)]
    pub id_box: Option<RegionBox>,
}

/// The body of `PUT .../outline`.
#[derive(Debug, Clone, Deserialize)]
pub struct OutlineUpdate {
    #[serde(default)]
    pub version: String,
    pub revision: String,
    pub outline: OutlineInput,
}

/// A graded question or part of the input: its id, title, points, boxes.
struct Leaf<'a> {
    id: Option<&'a str>,
    boxes: &'a [RegionBox],
}

fn drawn(outline: &OutlineInput) -> Vec<Leaf<'_>> {
    let mut leaves = Vec::new();
    for question in &outline.questions {
        if question.parts.is_empty() {
            leaves.push(Leaf {
                id: question.id.as_deref(),
                boxes: &question.boxes,
            });
        }
        for part in &question.parts {
            leaves.push(Leaf {
                id: part.id.as_deref(),
                boxes: &part.boxes,
            });
        }
    }
    leaves
}

/// Refuse boxes that cannot be cut out (`_check_boxes`); the error is for
/// the teacher.
pub fn check_boxes(outline: &OutlineInput, pages: i64) -> Result<(), String> {
    let mut named: Vec<(String, &RegionBox)> = Vec::new();
    if let Some(b) = &outline.name_box {
        named.push(("The name box".into(), b));
    }
    if let Some(b) = &outline.id_box {
        named.push(("The ID box".into(), b));
    }
    for (number, question) in outline.questions.iter().enumerate() {
        let number = number + 1;
        if !question.parts.is_empty() && !question.boxes.is_empty() {
            return Err(format!(
                "Question {number} has subquestions, so draw its boxes on the subquestions."
            ));
        }
        named.extend(
            question
                .boxes
                .iter()
                .map(|b| (format!("Question {number}"), b)),
        );
        for (index, part) in question.parts.iter().enumerate() {
            named.extend(
                part.boxes
                    .iter()
                    .map(|b| (format!("Question {number}.{}", index + 1), b)),
            );
        }
    }
    for (label, region) in named {
        check_box(&label, region, pages, "template")?;
    }
    Ok(())
}

/// Refuse one box that cannot be cut out of a PDF of `pages` pages. `label`
/// says whose box it is and `document` what the PDF is, for the message.
pub(crate) fn check_box(
    label: &str,
    region: &RegionBox,
    pages: i64,
    document: &str,
) -> Result<(), String> {
    let [x, y, width, height] = region.bbox;
    if !region.bbox.iter().all(|v| v.is_finite()) {
        return Err(format!("{label} has a box with an invalid position."));
    }
    if !(1..=pages).contains(&region.page) {
        return Err(format!(
            "{label} is on page {}, but the {document} has {pages}.",
            region.page
        ));
    }
    if width < MIN_BOX_SIZE || height < MIN_BOX_SIZE {
        return Err(format!("{label} has a box too small to cut out."));
    }
    if x < 0.0 || y < 0.0 || x + width > 1.0001 || y + height > 1.0001 {
        return Err(format!("{label} has a box outside its page."));
    }
    Ok(())
}

/// What a question or part of the old key carries over to its new row.
struct Carried {
    answers: Vec<String>,
    choices: Vec<crate::qa::QaChoice>,
    correct_choice_label: Option<String>,
    correct_choice_labels: Vec<String>,
    select_all: bool,
    rubric: Vec<QaRubricItem>,
    images: Vec<crate::qa::QaImage>,
    code: Option<crate::qa::QaCode>,
    answer_images: Vec<crate::qa::QaImage>,
    answer_code: Option<crate::qa::QaCode>,
    outcomes: Vec<String>,
    points: f64,
    space: Option<crate::qa::Space>,
    /// Only a question can start a page.
    new_page: bool,
    /// The old row is a question made of parts: it carries only its pictures.
    has_parts: bool,
}

fn carried_from_question(q: &QaQuestion) -> Carried {
    Carried {
        answers: q.answers.clone(),
        choices: q.choices.clone(),
        correct_choice_label: q.correct_choice_label.clone(),
        correct_choice_labels: q.correct_choice_labels.clone(),
        select_all: q.select_all,
        rubric: q.rubric.clone(),
        images: q.images.clone(),
        code: q.code.clone(),
        answer_images: q.answer_images.clone(),
        answer_code: q.answer_code.clone(),
        outcomes: q.outcomes.clone(),
        points: q.points.value(),
        space: q.space,
        new_page: q.new_page,
        has_parts: !q.subquestions.is_empty(),
    }
}

fn carried_from_part(p: &QaSubquestion) -> Carried {
    Carried {
        answers: p.answers.clone(),
        choices: p.choices.clone(),
        correct_choice_label: p.correct_choice_label.clone(),
        correct_choice_labels: p.correct_choice_labels.clone(),
        select_all: p.select_all,
        rubric: p.rubric.clone(),
        images: p.images.clone(),
        code: p.code.clone(),
        answer_images: p.answer_images.clone(),
        answer_code: p.answer_code.clone(),
        outcomes: p.outcomes.clone(),
        points: p.points.value(),
        space: p.space,
        new_page: false,
        has_parts: false,
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round_ties_even() / 100.0
}

/// Keep each rubric item's share of credit when the maximum changes; bonus
/// values stay fixed (`rescale_rubric`).
pub fn rescale_rubric(rubric: &[QaRubricItem], previous: f64, points: f64) -> Vec<QaRubricItem> {
    if previous == points {
        return rubric.to_vec();
    }
    let positive = rubric
        .iter()
        .any(|item| item.label == "Correct" && item.points_delta.unwrap_or(0.0) > 0.0);
    let scale = |value: f64| {
        if previous > 0.0 {
            round2(value * points / previous)
        } else {
            0.0
        }
    };
    rubric
        .iter()
        .cloned()
        .map(|mut item| {
            if item.label == "Bonus" {
            } else if item.label == "Correct" {
                item.points_delta = Some(if positive { points } else { 0.0 });
            } else if item.label == "Incorrect" {
                item.points_delta = Some(if positive { 0.0 } else { -points });
            } else if !item.subitems.is_empty() {
                // Each criterion keeps its own share; they need not add up to
                // the points, so no remainder goes onto the last one.
                let target = if positive { points } else { -points };
                let count = item.criteria().count() as f64;
                for child in item.criteria_mut() {
                    child.points_delta = Some(if previous > 0.0 {
                        scale(child.points_delta.unwrap_or(0.0))
                    } else {
                        round2(target / count)
                    });
                }
                item.points_delta = None;
            } else if let Some(delta) = item.points_delta {
                item.points_delta = Some(if previous > 0.0 {
                    scale(delta)
                } else {
                    -points / 2.0
                });
            }
            item
        })
        .collect()
}

fn normalized(title: &str, points: f64) -> Result<Points, String> {
    if points < 0.0 {
        return Err("Points cannot be negative.".into());
    }
    let title = title.trim();
    let context = if title.is_empty() {
        "A question"
    } else {
        title
    };
    normalize_points(points, context)
}

/// A new leaf question (or part, via the same fields) from the outline row.
fn leaf_fields(
    title: &str,
    points: f64,
    base: Option<&Carried>,
) -> Result<(String, Points, Option<Carried>), String> {
    let normal = normalized(title, points)?;
    let carried = match base {
        Some(base) if !base.has_parts => Some(Carried {
            rubric: rescale_rubric(&base.rubric, base.points, points),
            ..clone_carried(base)
        }),
        _ => None,
    };
    Ok((title.trim().to_string(), normal, carried))
}

fn clone_carried(c: &Carried) -> Carried {
    Carried {
        answers: c.answers.clone(),
        choices: c.choices.clone(),
        correct_choice_label: c.correct_choice_label.clone(),
        correct_choice_labels: c.correct_choice_labels.clone(),
        select_all: c.select_all,
        rubric: c.rubric.clone(),
        images: c.images.clone(),
        code: c.code.clone(),
        answer_images: c.answer_images.clone(),
        answer_code: c.answer_code.clone(),
        outcomes: c.outcomes.clone(),
        points: c.points,
        space: c.space,
        new_page: c.new_page,
        has_parts: c.has_parts,
    }
}

fn blank_question(prompt: String, points: Points) -> QaQuestion {
    QaQuestion {
        id: String::new(),
        prompt,
        points,
        answers: Vec::new(),
        choices: Vec::new(),
        correct_choice_label: None,
        correct_choice_labels: Vec::new(),
        select_all: false,
        rubric: Vec::new(),
        images: Vec::new(),
        code: None,
        answer_images: Vec::new(),
        answer_code: None,
        subquestions: Vec::new(),
        outcomes: Vec::new(),
        space: None,
        new_page: false,
        source_line: Default::default(),
    }
}

fn blank_part(prompt: String, points: Points) -> QaSubquestion {
    QaSubquestion {
        id: String::new(),
        prompt,
        points,
        label: None,
        answers: Vec::new(),
        choices: Vec::new(),
        correct_choice_label: None,
        correct_choice_labels: Vec::new(),
        select_all: false,
        rubric: Vec::new(),
        images: Vec::new(),
        code: None,
        answer_images: Vec::new(),
        answer_code: None,
        outcomes: Vec::new(),
        space: None,
        new_page: false,
        source_line: Default::default(),
    }
}

fn question_row(item: &OutlineQuestionInput, old: &[QaQuestion]) -> Result<QaQuestion, String> {
    let find = |id: &Option<String>| -> Option<Carried> {
        let id = id.as_deref().filter(|id| !id.is_empty())?;
        old.iter().find_map(|question| {
            if question.id == id {
                return Some(carried_from_question(question));
            }
            question
                .subquestions
                .iter()
                .find(|part| part.id == id)
                .map(carried_from_part)
        })
    };
    let base = find(&item.id);
    if item.parts.is_empty() {
        let (prompt, points, carried) = leaf_fields(&item.title, item.points, base.as_ref())?;
        let mut question = blank_question(prompt, points);
        if let Some(c) = carried {
            question.answers = c.answers;
            question.choices = c.choices;
            question.correct_choice_label = c.correct_choice_label;
            question.correct_choice_labels = c.correct_choice_labels;
            question.select_all = c.select_all;
            question.rubric = c.rubric;
            question.images = c.images;
            question.code = c.code;
            question.answer_images = c.answer_images;
            question.answer_code = c.answer_code;
            question.outcomes = c.outcomes;
            question.space = c.space;
            question.new_page = c.new_page;
        }
        return Ok(question);
    }
    let mut parts = Vec::new();
    for part in &item.parts {
        let (prompt, points, carried) =
            leaf_fields(&part.title, part.points, find(&part.id).as_ref())?;
        let mut row = blank_part(prompt, points);
        if let Some(c) = carried {
            row.answers = c.answers;
            row.choices = c.choices;
            row.correct_choice_label = c.correct_choice_label;
            row.correct_choice_labels = c.correct_choice_labels;
            row.select_all = c.select_all;
            row.rubric = c.rubric;
            row.images = c.images;
            row.code = c.code;
            row.answer_images = c.answer_images;
            row.answer_code = c.answer_code;
            row.outcomes = c.outcomes;
            row.space = c.space;
        }
        parts.push(row);
    }
    let total: f64 = parts.iter().map(|part| part.points.value()).sum();
    let mut question = blank_question(
        item.title.trim().to_string(),
        normalize_points(total, "points")?,
    );
    if let Some(base) = base {
        question.images = base.images;
        question.code = base.code;
        question.answer_images = base.answer_images;
        question.answer_code = base.answer_code;
        question.outcomes = base.outcomes;
        question.space = base.space;
        question.new_page = base.new_page;
    }
    question.subquestions = parts;
    Ok(question)
}

fn round4(value: f64) -> f64 {
    (value * 10000.0).round_ties_even() / 10000.0
}

fn box_json(region: &RegionBox) -> Value {
    json!({ "page": region.page, "bbox": region.bbox.map(round4) })
}

fn question_json(id: &str, number: usize, boxes: &[RegionBox]) -> Value {
    json!({
        "id": id,
        "number": number,
        "points": Value::Null,
        "type": "free_response",
        "page": boxes[0].page,
        "bbox": boxes[0].bbox.map(round4),
        "continuations": boxes[1..].iter().map(box_json).collect::<Vec<_>>(),
        "prompt": "",
        "confidence": Value::Null,
    })
}

/// What identifies the template a region map belongs to.
fn source_of(regions: &Value) -> (Value, i64) {
    (
        regions["source"].clone(),
        regions["source"]["pages"].as_i64().unwrap_or(0),
    )
}

/// Rewrite one version's questions from the outline and make its region map
/// (`apply_outline`). Returns the new answer key and the map.
pub fn apply_outline(
    document: &QaDocument,
    version: &str,
    outline: &OutlineInput,
    regions: &Value,
) -> Result<(String, Value), String> {
    let (source, pages) = source_of(regions);
    check_boxes(outline, pages)?;
    let old = version_questions(document, version);
    let questions = outline
        .questions
        .iter()
        .map(|item| question_row(item, old))
        .collect::<Result<Vec<_>, _>>()?;
    let mut updated = document.clone();
    if document.version_questions.is_empty() {
        updated.questions = questions;
    } else {
        let mut by_version: OrderedMap<Vec<QaQuestion>> = document.version_questions.clone();
        by_version.insert(version.to_string(), questions);
        updated.questions = updated
            .versions
            .first()
            .and_then(|first| by_version.get(first))
            .cloned()
            .unwrap_or_default();
        updated.version_questions = by_version;
    }
    let text = render_qa_markdown(&updated);
    let saved = parse_qa_markdown(&text).map_err(|e| e.message)?;
    let graded: Vec<String> = version_questions(&saved, version)
        .iter()
        .flat_map(|question| {
            if question.subquestions.is_empty() {
                vec![question.id.clone()]
            } else {
                question.subquestions.iter().map(|p| p.id.clone()).collect()
            }
        })
        .collect();
    let leaves = drawn(outline);
    if leaves.len() != graded.len() {
        return Err("The outline does not match the questions it was saved as.".into());
    }
    let mapped: Vec<Value> = leaves
        .iter()
        .zip(&graded)
        .enumerate()
        .filter(|(_, (leaf, _))| !leaf.boxes.is_empty())
        .map(|(index, (leaf, id))| question_json(id, index + 1, leaf.boxes))
        .collect();
    let map = json!({
        "format": "gradercraft-region-map",
        "version": 1,
        "created_at": "",
        "assignment_title": updated.title.clone().unwrap_or_default(),
        "source": source,
        "fields": {
            "name": outline.name_box.as_ref().map(box_json),
            "student_id": outline.id_box.as_ref().map(box_json),
            "title": Value::Null,
        },
        "questions": mapped,
    });
    Ok((text, map))
}

/// Which questions' boxes moved, and whether the name or ID box did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoxChanges {
    pub questions: Vec<String>,
    pub identity: bool,
}

impl BoxChanges {
    fn any(&self) -> bool {
        !self.questions.is_empty() || self.identity
    }
}

type Shape = Vec<(
    Option<String>,
    String,
    Option<f64>,
    Vec<(Option<String>, String, f64)>,
)>;

fn shape_of(outline: &OutlineInput) -> Shape {
    outline
        .questions
        .iter()
        .map(|q| {
            (
                q.id.clone(),
                q.title.trim().to_string(),
                q.parts.is_empty().then_some(q.points),
                q.parts
                    .iter()
                    .map(|p| (p.id.clone(), p.title.trim().to_string(), p.points))
                    .collect(),
            )
        })
        .collect()
}

fn stored_shape(questions: &[QaQuestion]) -> Shape {
    questions
        .iter()
        .map(|q| {
            (
                Some(q.id.clone()),
                q.prompt.trim().to_string(),
                q.subquestions.is_empty().then(|| q.points.value()),
                q.subquestions
                    .iter()
                    .map(|p| {
                        (
                            Some(p.id.clone()),
                            p.prompt.trim().to_string(),
                            p.points.value(),
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

pub(crate) fn segments_of(question: &Value) -> Vec<RegionBox> {
    let Some(first) = region_box(question) else {
        return Vec::new();
    };
    let mut found = vec![first];
    if let Some(more) = question["continuations"].as_array() {
        found.extend(more.iter().filter_map(region_box));
    }
    found
}

pub(crate) fn question_id(raw: &Value, index: usize) -> String {
    let number = raw["number"].as_i64().unwrap_or(index as i64 + 1);
    raw["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map_or_else(|| format!("q{number}"), str::to_string)
}

/// Move the boxes of an assignment whose questions cannot change
/// (`move_boxes`).
pub fn move_boxes(
    document: &QaDocument,
    version: &str,
    outline: &OutlineInput,
    regions: &Value,
) -> Result<(Value, BoxChanges), String> {
    let (_, pages) = source_of(regions);
    check_boxes(outline, pages)?;
    if shape_of(outline) != stored_shape(version_questions(document, version)) {
        return Err(BOXES_ONLY.into());
    }
    let saved: Vec<(String, &Value)> = regions["questions"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(index, raw)| (question_id(raw, index), raw))
        .collect();
    let mut questions: Vec<Value> = Vec::new();
    let mut moved: Vec<String> = Vec::new();
    for (index, leaf) in drawn(outline).iter().enumerate() {
        let id = leaf.id.unwrap_or_default();
        let before = saved.iter().find(|(key, _)| key == id).map(|(_, raw)| *raw);
        let before_boxes = before.map(segments_of).unwrap_or_default();
        if before_boxes == leaf.boxes {
            if let Some(before) = before {
                questions.push(before.clone());
            }
            continue;
        }
        moved.push(id.to_string());
        if !leaf.boxes.is_empty() {
            let mut row = match before {
                Some(before) => before.clone(),
                None => question_json(id, index + 1, leaf.boxes),
            };
            row["page"] = json!(leaf.boxes[0].page);
            row["bbox"] = json!(leaf.boxes[0].bbox.map(round4));
            row["continuations"] = Value::Array(leaf.boxes[1..].iter().map(box_json).collect());
            questions.push(row);
        }
    }
    let name = outline
        .name_box
        .as_ref()
        .map(box_json)
        .unwrap_or(Value::Null);
    let student_id = outline.id_box.as_ref().map(box_json).unwrap_or(Value::Null);
    let identity = (outline.name_box.clone(), outline.id_box.clone())
        != (
            region_box(&regions["fields"]["name"]),
            region_box(&regions["fields"]["student_id"]),
        );
    let mut moved_map = regions.clone();
    moved_map["fields"]["name"] = name;
    moved_map["fields"]["student_id"] = student_id;
    moved_map["questions"] = Value::Array(questions);
    Ok((
        moved_map,
        BoxChanges {
            questions: moved,
            identity,
        },
    ))
}

/// A version's outline must exist for the assignment to be saved.
pub(crate) fn stored_regions(
    course: &Course,
    assignment_id: &str,
    version: &str,
) -> Result<Option<(String, Value)>, AssignmentError> {
    template::stored_outline(course, assignment_id, version).map_err(|e| match e {
        crate::assignment_pdf::TemplateError::Course(e) => AssignmentError::Course(e),
        other => AssignmentError::Course(CourseError::Corrupt(format!("{other:?}"))),
    })
}

/// What a save read before writing: the key and the stored outline.
#[derive(Clone, Copy)]
struct Expected<'a> {
    source: &'a str,
    template: &'a str,
    regions: &'a Value,
}

/// Save the version's template and regions against the key they were drawn
/// on, and the key when it changed (`save_outline`). `moved` is what moved
/// when the assignment has papers: their answers are queued to be cut again.
fn write_outline(
    course: &Course,
    assignment_id: &str,
    version: &str,
    (template, regions): (&str, &Value),
    expected: Expected<'_>,
    new_source: Option<&str>,
    moved: Option<&BoxChanges>,
) -> Result<(), AssignmentError> {
    course.write(|db| {
        write_outline_in(
            db,
            assignment_id,
            version,
            (template, regions),
            expected,
            new_source,
            moved,
        )
    })?
}

/// [`write_outline`] inside a transaction that may write more. The inner
/// error is a refusal, found before anything is written.
fn write_outline_in(
    db: &rusqlite::Connection,
    assignment_id: &str,
    version: &str,
    (template, regions): (&str, &Value),
    expected: Expected<'_>,
    new_source: Option<&str>,
    moved: Option<&BoxChanges>,
) -> Result<Result<(), AssignmentError>, CourseError> {
    let expected_source = expected.source;
    // The boxes read before this write must still be the stored ones:
    // two saves at once must not overwrite each other.
    let row: Option<(String, String)> = db
        .query_row(
            "SELECT template, regions FROM outlines WHERE assignment_id=?1 AND version=?2",
            [assignment_id, version],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let unchanged = row.is_some_and(|(stored_template, stored_regions)| {
        stored_template == expected.template
            && serde_json::from_str::<Value>(&stored_regions).ok().as_ref()
                == Some(expected.regions)
    });
    if !unchanged {
        return Ok(Err(AssignmentError::Conflict(
            "This outline changed. Reload it before saving.".into(),
        )));
    }
    let stored: Option<String> = db
        .query_row(
            "SELECT source FROM assignments WHERE id=?1",
            [assignment_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(stored) = stored else {
        return Ok(Err(AssignmentError::NotFound));
    };
    if stored != expected_source {
        return Ok(Err(AssignmentError::Conflict(
            "This assignment changed. Reopen it before saving.".into(),
        )));
    }
    let graded = db
        .query_row(
            "SELECT 1 FROM submissions WHERE assignment_id=?1 LIMIT 1",
            [assignment_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if graded && moved.is_none() {
        return Ok(Err(AssignmentError::Conflict(
            "Assignments with submissions cannot change their outline.".into(),
        )));
    }
    if let Some(source) = new_source.filter(|source| *source != stored) {
        let document = match parse_qa_markdown(source) {
            Ok(document) => document,
            Err(e) => return Ok(Err(e.into())),
        };
        db.execute(
            "UPDATE assignments SET source=?1, title=?2 WHERE id=?3",
            [source, &assignments::title_of(&document), assignment_id],
        )?;
    }
    upsert_outline(db, assignment_id, version, template, regions)?;
    if let Some(moved) = moved.filter(|moved| moved.any()) {
        queue_recuts(db, assignment_id, version, moved)?;
    }
    record_event(db, assignment_id, "assignment")?;
    Ok(Ok(()))
}

/// Save the outline made of found answer areas, unless the key or the stored
/// outline (`template`, `regions`, `source`) changed meanwhile. `finish`
/// records the search's result in the same transaction, so nobody sees the
/// new outline while the search still seems to be running.
pub(crate) fn write_found(
    course: &Course,
    assignment_id: &str,
    version: &str,
    (template, regions, source): (&str, &Value, &str),
    (found, updated): (&Value, &str),
    finish: impl FnOnce(&rusqlite::Connection) -> Result<(), CourseError>,
) -> Result<(), AssignmentError> {
    let expected = Expected {
        source,
        template,
        regions,
    };
    course.write(|db| {
        let written = write_outline_in(
            db,
            assignment_id,
            version,
            (template, found),
            expected,
            Some(updated),
            None,
        )?;
        if written.is_ok() {
            finish(db)?;
        }
        Ok(written)
    })?
}

/// Queue every paper of the version to have its moved answers cut again.
fn queue_recuts(
    db: &rusqlite::Connection,
    assignment_id: &str,
    version: &str,
    moved: &BoxChanges,
) -> Result<(), CourseError> {
    // The progress shown counts this change only.
    db.execute(
        "DELETE FROM recuts WHERE assignment_id=?1 AND status='done'",
        [assignment_id],
    )?;
    let mut statement = db.prepare(
        "SELECT id FROM submissions WHERE assignment_id=?1 AND coalesce(version, '')=?2",
    )?;
    let papers: Vec<i64> = statement
        .query_map([assignment_id, version], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let questions = moved.questions.iter().cloned().collect();
    for paper in papers {
        queue_recut(db, assignment_id, paper, &questions, moved.identity)?;
    }
    Ok(())
}

/// `PUT .../outline`: save the boxes and questions the teacher drew. When
/// papers were already cut, the outline returned has answers waiting to be
/// cut again (`recut`): start [`crate::scans::jobs::ScanJob::recut`].
pub fn save_outline(
    course: &Course,
    assignment_id: &str,
    update: &OutlineUpdate,
) -> Result<AssignmentOutline, AssignmentError> {
    let before = outline::assignment_outline(course, assignment_id, Some(&update.version))?;
    if let Some(lock) = before.lock.as_ref().filter(|lock| lock.scope == "outline") {
        return Err(AssignmentError::Conflict(lock.reason.clone()));
    }
    if before.revision != update.revision {
        return Err(AssignmentError::Conflict(
            "This outline changed. Reload it before saving.".into(),
        ));
    }
    if before
        .area_check
        .as_ref()
        .is_some_and(|check| check.status == "finding")
    {
        return Err(AssignmentError::Conflict(
            "GraderCraft is finding the answer areas. Wait for it to finish, then change them."
                .into(),
        ));
    }
    let Some((template, regions)) = stored_regions(course, assignment_id, &before.version)? else {
        return Err(AssignmentError::Conflict(NOT_FOUND_TEMPLATE.into()));
    };
    let source = assignments::source(course, assignment_id)?;
    let document = parse_qa_markdown(&source)?;
    if before.lock.is_some() {
        let (moved, changes) = move_boxes(&document, &before.version, &update.outline, &regions)
            .map_err(AssignmentError::Invalid)?;
        write_outline(
            course,
            assignment_id,
            &before.version,
            (&template, &moved),
            Expected {
                source: &source,
                template: &template,
                regions: &regions,
            },
            None,
            Some(&changes),
        )?;
    } else {
        let (updated, map) = apply_outline(&document, &before.version, &update.outline, &regions)
            .map_err(AssignmentError::Invalid)?;
        write_outline(
            course,
            assignment_id,
            &before.version,
            (&template, &map),
            Expected {
                source: &source,
                template: &template,
                regions: &regions,
            },
            Some(&updated),
            None,
        )?;
    }
    outline::assignment_outline(course, assignment_id, Some(&before.version))
}

/// A teacher's decision on found answer areas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AreaDecisionKind {
    Confirm,
    Skip,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AreaDecision {
    pub version: String,
    pub decision: AreaDecisionKind,
}

/// `POST .../outline/area-check`: confirm or skip the check of found areas
/// (`decide_area_check`).
pub fn decide_area_check(
    course: &Course,
    assignment_id: &str,
    decision: &AreaDecision,
) -> Result<AssignmentOutline, AssignmentError> {
    let before = outline::assignment_outline(course, assignment_id, Some(&decision.version))?;
    let check = before
        .area_check
        .clone()
        .filter(|check| check.status == "unchecked")
        .ok_or_else(|| {
            AssignmentError::Conflict(
                "There are no found answer areas waiting to be checked for this version.".into(),
            )
        })?;
    if decision.decision == AreaDecisionKind::Skip && !check.reasons.is_empty() {
        return Err(AssignmentError::Invalid(
            "Check these answer areas before going on: GraderCraft flagged something to look at."
                .into(),
        ));
    }
    let status = match decision.decision {
        AreaDecisionKind::Confirm => "checked",
        AreaDecisionKind::Skip => "skipped",
    };
    let reasons =
        serde_json::to_string(&check.reasons).map_err(|e| CourseError::Corrupt(e.to_string()))?;
    course.write(|db| {
        db.execute(
            "INSERT INTO area_checks VALUES (?1, ?2, ?3, ?4, NULL)
             ON CONFLICT (assignment_id, version) DO UPDATE SET
             status=excluded.status, reasons=excluded.reasons, error=excluded.error",
            [assignment_id, &before.version, status, &reasons],
        )?;
        Ok(())
    })?;
    outline::assignment_outline(course, assignment_id, Some(&before.version))
}

/// `POST .../outline/recut`: try the answers that could not be cut again
/// once more. The outline returned says how many are waiting.
pub fn retry_recut(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
) -> Result<AssignmentOutline, AssignmentError> {
    let outline = outline::assignment_outline(course, assignment_id, version)?;
    let retried = course.write(|db| {
        Ok(db.execute(
            "UPDATE recuts SET status='pending', error=NULL WHERE assignment_id=?1 AND status='failed'",
            [assignment_id],
        )?)
    })?;
    if retried == 0 {
        return Ok(outline);
    }
    outline::assignment_outline(course, assignment_id, version)
}

/// `GET .../outline/overlay?page=&version=`: where students wrote on one
/// template page, as a PNG. Kept in the assignment's folder until its papers
/// or its template change.
pub fn writing_overlay(
    course: &Course,
    assignment_id: &str,
    page: i64,
    version: Option<&str>,
) -> Result<Vec<u8>, TemplateError> {
    let current = outline::assignment_outline(course, assignment_id, version)?;
    let no_page = || TemplateError::NotFound("This template has no such page.".into());
    let index = current
        .template
        .as_ref()
        .filter(|info| (1..=info.page_count).contains(&page))
        .map(|_| page as usize - 1)
        .ok_or_else(no_page)?;
    let no_papers = || TemplateError::NotFound("No submissions use this version yet.".into());
    let writing = current.writing.ok_or_else(no_papers)?;
    let (template, _) =
        template::stored_outline(course, assignment_id, &current.version)?.ok_or_else(no_page)?;
    let sources =
        course.read(|db| outline::submission_sources(db, assignment_id, &current.version))?;

    let folder = course
        .root()
        .join(".gradercraft/assignments")
        .join(assignment_id)
        .join("overlays");
    let prefix = template::sha256_hex(current.version.as_bytes())[..12].to_string();
    let kept = format!("{prefix}-{}-", writing.revision);
    let cached = folder.join(format!("{kept}{page}.png"));
    // One at a time: each reads every paper.
    static DRAWING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _drawing = DRAWING.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(png) = std::fs::read(&cached) {
        return Ok(png);
    }
    let png = draw_overlay(course, &template, &sources, index)?;
    let failed = |e: std::io::Error| TemplateError::Internal(e.to_string());
    std::fs::create_dir_all(&folder).map_err(failed)?;
    // Written aside first: a half-written picture is never served.
    let staging = folder.join(format!(".{}.png", uuid::Uuid::new_v4().simple()));
    std::fs::write(&staging, &png)
        .and_then(|()| std::fs::rename(&staging, &cached))
        .map_err(|e| {
            let _ = std::fs::remove_file(&staging);
            failed(e)
        })?;
    for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = old.file_name().to_string_lossy().into_owned();
        if name.starts_with(&format!("{prefix}-")) && !name.starts_with(&kept) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Ok(png)
}

fn draw_overlay(
    course: &Course,
    template: &str,
    sources: &[String],
    index: usize,
) -> Result<Vec<u8>, TemplateError> {
    let failed = |e: PdfError| TemplateError::Internal(e.to_string());
    let open = |asset: &str| -> Result<PdfDocument, TemplateError> {
        let path = asset_path(course, asset)
            .ok_or_else(|| TemplateError::NotFound("A scanned PDF is missing.".into()))?;
        let bytes = std::fs::read(path).map_err(|e| TemplateError::Internal(e.to_string()))?;
        PdfDocument::open(bytes).map_err(failed)
    };
    let darkness = |pdf: &PdfDocument, height: Option<usize>| -> Result<Gray, TemplateError> {
        let (points, _) = pdf.page_pixels(index, 72).map_err(failed)?;
        let dpi = (OVERLAY_WIDTH as u64 * 72).div_ceil(points.max(1)) as u32 + 1;
        let drawn = pdf.render_page(index, dpi).map_err(failed)?;
        let (width, tall) = (drawn.width as usize, drawn.height as usize);
        let height = height.unwrap_or((OVERLAY_WIDTH * tall + width / 2) / width);
        let page = Rgb {
            width,
            height: tall,
            data: drawn.rgb,
        };
        Ok(page.darkness().shrink(OVERLAY_WIDTH, height))
    };
    let printed = darkness(&open(template)?, None)?;
    let papers = in_parallel(sources, |source| {
        let pdf = open(source)?;
        if index >= pdf.page_count() {
            return Ok(None);
        }
        let scan = darkness(&pdf, Some(printed.height))?;
        Ok(Some(gradercraft_vision::writing(&scan, &printed)))
    });
    let papers: Vec<Marks> = papers
        .into_iter()
        .collect::<Result<Vec<_>, TemplateError>>()?
        .into_iter()
        .flatten()
        .collect();
    let pixels = gradercraft_vision::overlay(printed.width, printed.height, &papers);
    rgba_png(printed.width as u32, printed.height as u32, &pixels).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "---\ntitle: Quiz\n---\n\n- (4 points) One\n  - **Correct**\n    - a\n\n- (6 points) Two\n  - (2 points) First\n    - **Answer**\n      - x\n  - (4 points) Second\n";

    fn the_box(page: i64, x: f64) -> RegionBox {
        RegionBox {
            page,
            bbox: [x, 0.1, 0.5, 0.2],
        }
    }

    fn regions() -> Value {
        json!({
            "format": "gradercraft-region-map", "version": 1, "created_at": "",
            "assignment_title": "Quiz",
            "source": { "filename": "t.pdf", "sha256": "ab", "pages": 2, "page_size": [612.0, 792.0] },
            "fields": { "name": null, "student_id": null, "title": null },
            "questions": [],
        })
    }

    fn input() -> OutlineInput {
        let part = |id: &str, title: &str, points: f64, boxes| OutlinePartInput {
            title: title.into(),
            points,
            boxes,
            id: Some(id.into()),
        };
        OutlineInput {
            questions: vec![
                OutlineQuestionInput {
                    title: "One".into(),
                    points: 4.0,
                    boxes: vec![the_box(1, 0.1)],
                    id: Some("q1".into()),
                    parts: vec![],
                },
                OutlineQuestionInput {
                    title: "Two".into(),
                    points: 6.0,
                    boxes: vec![],
                    id: Some("q2".into()),
                    parts: vec![
                        part("q2a", "First", 2.0, vec![the_box(1, 0.2), the_box(2, 0.2)]),
                        part("q2b", "Second", 4.0, vec![]),
                    ],
                },
            ],
            name_box: Some(the_box(1, 0.3)),
            id_box: None,
        }
    }

    #[test]
    fn a_save_from_boxes_changed_meanwhile_is_refused() {
        // Two saves at once: the second read the boxes before the first wrote.
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        let key = "---\ntitle: Quiz\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n";
        let id = assignments::create(&course, key).unwrap().id;
        let read = regions();
        course
            .write(|db| Ok(upsert_outline(db, &id, "", "assets/t.pdf", &read)?))
            .unwrap();
        let expected = Expected {
            source: key,
            template: "assets/t.pdf",
            regions: &read,
        };
        let mut first = read.clone();
        first["note"] = Value::from("first save");
        write_outline(
            &course,
            &id,
            "",
            ("assets/t.pdf", &first),
            expected,
            None,
            None,
        )
        .unwrap();
        let mut second = read.clone();
        second["note"] = Value::from("second save");
        assert!(matches!(
            write_outline(&course, &id, "", ("assets/t.pdf", &second), expected, None, None),
            Err(AssignmentError::Conflict(m)) if m == "This outline changed. Reload it before saving."
        ));
        let (_, stored) = stored_regions(&course, &id, "").unwrap().unwrap();
        assert_eq!(stored["note"], "first save");
    }

    #[test]
    fn boxes_that_cannot_be_cut_are_refused_with_where_they_are() {
        let refused = |change: &dyn Fn(&mut OutlineInput)| {
            let mut outline = input();
            change(&mut outline);
            check_boxes(&outline, 2).unwrap_err()
        };
        assert_eq!(
            refused(&|o| o.questions[0].boxes[0].page = 3),
            "Question 1 is on page 3, but the template has 2."
        );
        assert_eq!(
            refused(&|o| o.questions[1].parts[0].boxes[0].bbox[2] = 0.001),
            "Question 2.1 has a box too small to cut out."
        );
        assert_eq!(
            refused(&|o| o.name_box.as_mut().unwrap().bbox[0] = 0.8),
            "The name box has a box outside its page."
        );
        assert_eq!(
            refused(&|o| o.id_box = Some(RegionBox {
                page: 1,
                bbox: [f64::NAN, 0.0, 0.1, 0.1]
            })),
            "The ID box has a box with an invalid position."
        );
        assert_eq!(
            refused(&|o| o.questions[1].boxes.push(the_box(1, 0.1))),
            "Question 2 has subquestions, so draw its boxes on the subquestions."
        );
        assert!(check_boxes(&input(), 2).is_ok());
    }

    #[test]
    fn an_outline_rewrites_the_key_and_maps_each_drawn_leaf() {
        let document = parse_qa_markdown(KEY).unwrap();
        let mut outline = input();
        outline.questions[0].title = "  Uno ".into();
        outline.questions[0].points = 2.0;
        let (text, map) = apply_outline(&document, "", &outline, &regions()).unwrap();
        let saved = parse_qa_markdown(&text).unwrap();
        assert_eq!(saved.questions[0].prompt, "Uno");
        assert_eq!(saved.questions[0].points.value(), 2.0);
        assert_eq!(saved.questions[0].answers, document.questions[0].answers);
        assert_eq!(saved.questions[1].points.value(), 6.0);
        let mapped = map["questions"].as_array().unwrap();
        let ids: Vec<&str> = mapped.iter().map(|q| q["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["q1", "q2a"]);
        assert_eq!(mapped[1]["number"], 2);
        assert_eq!(mapped[1]["page"], 1);
        assert_eq!(mapped[1]["continuations"][0]["page"], 2);
        assert_eq!(map["fields"]["name"]["bbox"], json!([0.3, 0.1, 0.5, 0.2]));
        assert_eq!(map["fields"]["student_id"], Value::Null);
        assert_eq!(map["source"]["pages"], 2);
    }

    #[test]
    fn a_new_question_and_the_sum_of_parts_are_written() {
        let document = parse_qa_markdown(KEY).unwrap();
        let mut outline = input();
        outline.questions[1].parts[1].points = 5.0;
        outline.questions.push(OutlineQuestionInput {
            title: "Three".into(),
            points: 1.5,
            boxes: vec![],
            id: None,
            parts: vec![],
        });
        let (text, _) = apply_outline(&document, "", &outline, &regions()).unwrap();
        let saved = parse_qa_markdown(&text).unwrap();
        assert_eq!(saved.questions[1].points.value(), 7.0);
        assert_eq!(saved.questions.len(), 3);
        assert_eq!(saved.questions[2].points.value(), 1.5);
        assert_eq!(saved.questions[2].id, "q3");
    }

    #[test]
    fn bad_points_are_refused_before_anything_is_written() {
        let document = parse_qa_markdown(KEY).unwrap();
        let mut outline = input();
        outline.questions[0].points = -1.0;
        assert_eq!(
            apply_outline(&document, "", &outline, &regions()).unwrap_err(),
            "Points cannot be negative."
        );
        outline.questions[0].points = 2.3;
        assert!(
            apply_outline(&document, "", &outline, &regions())
                .unwrap_err()
                .starts_with("One: points must be whole or half points")
        );
    }

    #[test]
    fn a_versioned_key_changes_only_the_version_saved() {
        let document = parse_qa_markdown(
            "---\ntitle: Quiz\n---\n\n## Version A\n\n- (4 points) One\n  - **Correct**\n    - a\n\n## B\n\n- (3 points) Other\n  - **Correct**\n    - b\n",
        )
        .unwrap();
        let outline = OutlineInput {
            questions: vec![OutlineQuestionInput {
                title: "One".into(),
                points: 5.0,
                boxes: vec![],
                id: Some("q1".into()),
                parts: vec![],
            }],
            ..Default::default()
        };
        let (text, _) = apply_outline(&document, "A", &outline, &regions()).unwrap();
        let saved = parse_qa_markdown(&text).unwrap();
        assert_eq!(version_questions(&saved, "A")[0].points.value(), 5.0);
        assert_eq!(version_questions(&saved, "B")[0].prompt, "Other");
    }

    #[test]
    fn rubric_shares_follow_the_points() {
        let item = |label: &str, delta: Option<f64>| QaRubricItem {
            label: label.into(),
            points_delta: delta,
            ..QaRubricItem::default()
        };
        let rubric = vec![
            item("Correct", Some(4.0)),
            item("Half", Some(-1.0)),
            item("Bonus", Some(1.0)),
            item("Incorrect", Some(0.0)),
        ];
        let scaled = rescale_rubric(&rubric, 4.0, 2.0);
        let deltas: Vec<_> = scaled.iter().map(|i| i.points_delta).collect();
        assert_eq!(deltas, [Some(2.0), Some(-0.5), Some(1.0), Some(0.0)]);
        assert_eq!(rescale_rubric(&rubric, 4.0, 4.0), rubric);

        // Criteria inside a group follow too; the group itself has no points.
        let group = QaRubricItem {
            group: true,
            subitems: vec![item("a", Some(-1.0)), item("b", Some(-2.0))],
            ..item("Syntax", None)
        };
        let partial = QaRubricItem {
            subitems: vec![group, item("c", Some(-1.0))],
            ..item("Partially Correct", None)
        };
        for (previous, expected) in [(3.0, [-2.0, -4.0, -2.0]), (0.0, [-2.0; 3])] {
            let scaled = rescale_rubric(std::slice::from_ref(&partial), previous, 6.0);
            let deltas: Vec<_> = scaled[0].criteria().map(|c| c.points_delta).collect();
            assert_eq!(deltas, expected.map(Some));
            assert_eq!(scaled[0].subitems[0].points_delta, None);
        }
    }

    #[test]
    fn moving_boxes_cannot_change_questions_and_reports_what_moved() {
        let document = parse_qa_markdown(KEY).unwrap();
        let (_, map) = apply_outline(&document, "", &input(), &regions()).unwrap();
        let saved = parse_qa_markdown(
            &apply_outline(&document, "", &input(), &regions())
                .unwrap()
                .0,
        )
        .unwrap();

        let mut reworded = input();
        reworded.questions[0].title = "Changed".into();
        assert_eq!(
            move_boxes(&saved, "", &reworded, &map).unwrap_err(),
            BOXES_ONLY
        );

        let (same, changes) = move_boxes(&saved, "", &input(), &map).unwrap();
        assert_eq!(changes, BoxChanges::default());
        assert_eq!(same["questions"], map["questions"]);

        let mut moved = input();
        moved.questions[0].boxes[0].bbox[1] = 0.4;
        moved.questions[1].parts[1].boxes = vec![the_box(2, 0.1)];
        moved.name_box = None;
        let (after, changes) = move_boxes(&saved, "", &moved, &map).unwrap();
        assert_eq!(changes.questions, ["q1", "q2b"]);
        assert!(changes.identity);
        let ids: Vec<&str> = after["questions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| q["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["q1", "q2a", "q2b"]);
        assert_eq!(after["questions"][0]["bbox"][1], 0.4);
        assert_eq!(after["questions"][2]["page"], 2);
        assert_eq!(after["fields"]["name"], Value::Null);

        // Taking a box away drops the question from the map.
        let mut cleared = input();
        cleared.questions[0].boxes.clear();
        let (after, changes) = move_boxes(&saved, "", &cleared, &map).unwrap();
        assert_eq!(changes.questions, ["q1"]);
        assert_eq!(after["questions"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn an_open_choice_question_stays_one_when_the_outline_is_saved() {
        let key = "---\ntitle: Quiz\n---\n\n- (4 points) One\n  - **Type**\n    - select all\n  - **Choices**\n    - A) x\n    - B) y\n";
        let old = crate::qa::parse_qa_markdown(key).unwrap().questions;
        let row = OutlineQuestionInput {
            title: "Renamed".into(),
            points: 8.0,
            boxes: vec![],
            id: Some("q1".into()),
            parts: vec![],
        };
        let kept = question_row(&row, &old).unwrap();
        assert!(kept.select_all && crate::qa::QaItem::Question(&kept).awaits_choice());
        assert_eq!(kept.choices, old[0].choices);
        // Moved under a question as its part, it is still the same question.
        let part = OutlinePartInput {
            title: "Part".into(),
            points: 4.0,
            boxes: vec![],
            id: Some("q1".into()),
        };
        let parent = OutlineQuestionInput {
            id: None,
            parts: vec![part],
            ..row
        };
        assert!(question_row(&parent, &old).unwrap().subquestions[0].select_all);
    }
}
