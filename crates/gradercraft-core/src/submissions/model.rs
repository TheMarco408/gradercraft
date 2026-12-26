//! What is kept of a paper and of each answer.

use super::{PaperBoxes, ScoreMode};
use crate::course::IdentityCandidate;
use crate::qa::{
    QaCode, QaImage, QaItem, QaQuestion, flatten_rubric_options, qa_question_type,
    question_types::QuestionType,
    scoring::{RubricOptionKind, RubricSelectionMode},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A choice read from the student's mark, measured against the blank page.
pub const MARKED_CHOICE: &str = "marked_choice";
/// Handwriting read by an AI model; the provider says which service.
pub const READ_BY_AI: &str = "vision-model";
/// A rough reading from an older version: never graded from, and read again.
pub const READ_ROUGHLY: &str = "tesseract";

/// A reading less sure than this, from 0 to 100, is doubted: a person is asked
/// to look at it, and the key gives it no points by its text.
pub(super) const READ_WELL_ENOUGH: f64 = 60.0;

/// Where an answer was cut from: the page of the paper's PDF (from 1) and
/// `[x, y, width, height]` as fractions of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceSegment {
    pub page_number: i64,
    pub bbox_norm: [f64; 4],
}

fn free_response() -> QuestionType {
    QuestionType::FreeResponse
}

/// One answer as it was read from the paper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubmissionQuestion {
    pub question_id: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub possible_points: Option<f64>,
    #[serde(default)]
    pub response_image_path: Option<String>,
    #[serde(default)]
    pub response_text: String,
    #[serde(default)]
    pub points_awarded: Option<f64>,
    #[serde(default)]
    pub rubric_labels: Vec<String>,
    #[serde(default)]
    pub analysis: String,
    #[serde(default = "free_response")]
    pub question_type: QuestionType,
    #[serde(default)]
    pub source_segments: Vec<SourceSegment>,
    /// 0 to 100; `None` is unverified.
    #[serde(default)]
    pub response_confidence: Option<f64>,
    #[serde(default)]
    pub response_source: Option<String>,
    #[serde(default)]
    pub response_provider: Option<String>,
}

impl SubmissionQuestion {
    /// How sure the first reading of this answer was, from 0 to 100, as long
    /// as `answer` still has that reading. `None` when nobody can say.
    pub(super) fn confidence_in(&self, answer: &Answer) -> Option<f64> {
        self.response_confidence.filter(|_| {
            self.response_text == answer.response_text
                && self.response_source == answer.response_source
        })
    }
}

impl Default for SubmissionQuestion {
    fn default() -> Self {
        Self {
            question_id: String::new(),
            prompt: String::new(),
            possible_points: None,
            response_image_path: None,
            response_text: String::new(),
            points_awarded: None,
            rubric_labels: Vec::new(),
            analysis: String::new(),
            question_type: QuestionType::FreeResponse,
            source_segments: Vec::new(),
            response_confidence: None,
            response_source: None,
            response_provider: None,
        }
    }
}

/// A paper as it was read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubmissionDocument {
    #[serde(default)]
    pub student_name: String,
    #[serde(default)]
    pub student_id: String,
    #[serde(default)]
    pub course_code: Option<String>,
    #[serde(default)]
    pub assignment_title: String,
    #[serde(default)]
    pub assignment_version: Option<String>,
    #[serde(default)]
    pub source_pdf: String,
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub student_score: String,
    #[serde(default)]
    pub name_image_path: Option<String>,
    #[serde(default)]
    pub id_image_path: Option<String>,
    /// How sure the roster match is, 0 to 100; `None` once a person chose.
    #[serde(default)]
    pub name_confidence: Option<f64>,
    #[serde(default)]
    pub id_confidence: Option<f64>,
    #[serde(default)]
    pub id_candidates: Vec<IdentityCandidate>,
    /// The name and ID were read from the page, not matched to the roster or
    /// chosen by a person: to be checked.
    #[serde(default)]
    pub identity_read: bool,
    /// Pages of the PDF (from 1) offered to every question as scratch work.
    #[serde(default)]
    pub extra_pages: Vec<i64>,
    #[serde(default)]
    pub questions: Vec<SubmissionQuestion>,
    #[serde(default)]
    pub scan_warnings: Vec<String>,
    /// The printed page of each PDF page, when they are not simply 1, 2, 3.
    #[serde(default)]
    pub printed_pages: Vec<u32>,
    /// Boxes of this paper alone, which win over the outline's: for a student
    /// who answered on their own paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_boxes: Option<PaperBoxes>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RubricOption {
    pub label: String,
    pub points_delta: f64,
    pub kind: RubricOptionKind,
    pub selection_mode: RubricSelectionMode,
    pub default_comment: Option<String>,
    /// The group this criterion is in, such as Syntax. Left out when it is in
    /// none, so saved questions and their revisions stay as they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Only one criterion of its group may be chosen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pick_one: bool,
}

/// Why chosen rubric options cannot stand in one grade together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RubricClash<'a> {
    /// Correct, Incorrect or an undivided Partially Correct, next to another.
    Exclusive,
    /// Two criteria of the named group, of which only one may be chosen.
    PickOne(&'a str),
}

/// The one rule for which options go together, for every way a grade is
/// made: on the Grade page, by the AI and by an assistant. A bonus goes with
/// anything. `None` when the options fit.
pub fn rubric_clash<'a>(chosen: &[&'a RubricOption]) -> Option<RubricClash<'a>> {
    let base: Vec<&'a RubricOption> = chosen
        .iter()
        .copied()
        .filter(|option| option.kind != RubricOptionKind::Bonus)
        .collect();
    let exclusive =
        |option: &&RubricOption| option.selection_mode == RubricSelectionMode::Exclusive;
    if base.len() > 1 && base.iter().any(exclusive) {
        return Some(RubricClash::Exclusive);
    }
    let mut picked: Vec<&'a str> = Vec::new();
    for option in base.into_iter().filter(|option| option.pick_one) {
        let Some(group) = option.group.as_deref() else {
            continue;
        };
        if picked.contains(&group) {
            return Some(RubricClash::PickOne(group));
        }
        picked.push(group);
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionImage {
    pub src: String,
    #[serde(default)]
    pub alt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionCode {
    pub text: String,
    #[serde(default)]
    pub language: String,
}

/// A graded question (or part) as it is kept with every answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub prompt: String,
    pub possible_points: f64,
    pub question_type: QuestionType,
    pub expected_answers: Vec<String>,
    pub rubric: Vec<RubricOption>,
    #[serde(default)]
    pub images: Vec<QuestionImage>,
    #[serde(default)]
    pub answer_images: Vec<QuestionImage>,
    #[serde(default)]
    pub answer_code: Option<QuestionCode>,
}

impl Question {
    /// Whether this is a choice question whose correct choice is not chosen
    /// yet. Without one no answer is right or wrong, so only a person may
    /// grade it.
    pub fn awaits_choice(&self) -> bool {
        matches!(
            self.question_type,
            QuestionType::MultipleChoice | QuestionType::MultipleAnswer
        ) && self.expected_answers.is_empty()
    }
}

/// One answer, as graders see and grade it (the contract's `Answer`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub workspace_id: String,
    pub context_revision: String,
    pub revision: String,
    pub submission_id: i64,
    pub version: Option<String>,
    pub question: Question,
    pub response_text: String,
    #[serde(default)]
    pub response_source: Option<String>,
    #[serde(default)]
    pub response_provider: Option<String>,
    pub response_image_url: Option<String>,
    pub response_image_width: Option<u32>,
    pub response_image_height: Option<u32>,
    pub score_mode: ScoreMode,
    pub points_awarded: Option<f64>,
    pub rubric_labels: Vec<String>,
    pub analysis: String,
    /// The page under this answer changed after it was graded.
    #[serde(default)]
    pub page_changed: bool,
    /// The key's points changed under a typed score.
    #[serde(default)]
    pub key_changed: bool,
}

fn images<'a>(images: impl IntoIterator<Item = &'a QaImage>) -> Vec<QuestionImage> {
    images
        .into_iter()
        .map(|image| QuestionImage {
            src: image.src.clone(),
            alt: image.alt.clone(),
        })
        .collect()
}

/// A prompt followed by the code shown with it, as Markdown blocks.
fn with_code(prompt: &str, codes: &[Option<&QaCode>]) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !prompt.is_empty() {
        parts.push(prompt.to_string());
    }
    parts.extend(
        codes
            .iter()
            .flatten()
            .map(|code| crate::qa::media::render_code(code).join("\n")),
    );
    parts.join("\n\n")
}

/// The graded questions of a key: each part of a question with parts, else
/// the question.
pub fn graded_questions(questions: &[QaQuestion]) -> Vec<Question> {
    let mut graded = Vec::new();
    for parent in questions {
        if parent.subquestions.is_empty() {
            graded.push(graded_question(
                QaItem::Question(parent),
                with_code(&parent.prompt, &[parent.code.as_ref()]),
                images(&parent.images),
                &parent.answer_images,
                parent.answer_code.as_ref(),
            ));
        }
        for part in &parent.subquestions {
            graded.push(graded_question(
                QaItem::Subquestion(part),
                with_code(&part.prompt, &[parent.code.as_ref(), part.code.as_ref()]),
                images(parent.images.iter().chain(&part.images)),
                &part.answer_images,
                part.answer_code.as_ref(),
            ));
        }
    }
    graded
}

fn graded_question(
    item: QaItem<'_>,
    prompt: String,
    images_shown: Vec<QuestionImage>,
    answer_images: &[QaImage],
    answer_code: Option<&QaCode>,
) -> Question {
    let points = item.points().value();
    let expected_answers = if !item.correct_choice_labels().is_empty() {
        item.correct_choice_labels().to_vec()
    } else if let Some(label) = item.correct_choice_label() {
        vec![label.to_string()]
    } else {
        item.answers().to_vec()
    };
    let mut rubric: Vec<RubricOption> = flatten_rubric_options(item.rubric())
        .into_iter()
        .map(|option| RubricOption {
            label: option.label,
            points_delta: option.points_delta,
            kind: option.kind,
            selection_mode: option.selection_mode,
            default_comment: option.default_comment,
            group: option.group,
            pick_one: option.pick_one,
        })
        .collect();
    if rubric.is_empty() {
        let option = |label: &str, points_delta: f64, kind| RubricOption {
            label: label.into(),
            points_delta,
            kind,
            selection_mode: RubricSelectionMode::Exclusive,
            default_comment: None,
            group: None,
            pick_one: false,
        };
        rubric = vec![
            option("Correct", 0.0, RubricOptionKind::Correct),
            option("Incorrect", -points, RubricOptionKind::Incorrect),
        ];
    }
    Question {
        id: item.id().to_string(),
        prompt,
        possible_points: points,
        question_type: qa_question_type(item),
        expected_answers,
        rubric,
        images: images_shown,
        answer_images: images(answer_images),
        answer_code: answer_code.map(|code| QuestionCode {
            text: code.text.clone(),
            language: code.language.clone(),
        }),
    }
}

/// Changes whenever what a grader is looking at does: the question or the
/// answer. A save names the one it was made against, so a grade entered
/// against an older rubric is refused instead of scored with the new one.
pub fn context_revision(question: &Question, response_text: &str) -> String {
    let mut value = serde_json::to_value(question).unwrap_or_default();
    if let Some(fields) = value.as_object_mut() {
        if question.images.is_empty() {
            fields.remove("images");
        }
        if question.answer_images.is_empty() {
            fields.remove("answer_images");
        }
        if question.answer_code.is_none() {
            fields.remove("answer_code");
        }
    }
    Sha256::new()
        .chain_update(value.to_string())
        .chain_update(response_text)
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
