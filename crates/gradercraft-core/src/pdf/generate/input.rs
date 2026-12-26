//! The questions as the generator takes them: the answer key's questions with
//! their images found and read.

use crate::qa::model::MAX_SPACE_LINES;
use crate::qa::numeric::parse_numeric_answers;
use crate::qa::{
    Points, QaDocument, QaQuestion, QaSubquestion, Space, default_subquestion_label,
    questions_for_version,
};

use super::GenerateError;
use super::canvas::Picture;
use super::media::LoadedImage;

/// Finds an image of the answer key: from its path in the key (such as
/// `assets/graph.png`) to its file's bytes, or a message for the teacher.
pub type ImageResolver<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, String>;

#[derive(Debug, Clone, Default)]
pub struct Media {
    pub code: String,
    pub images: Vec<LoadedImage>,
}

#[derive(Debug, Clone)]
pub struct ChoiceInput {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct PartInput {
    pub id: String,
    pub label: String,
    pub points: Points,
    pub prompt: String,
    pub choices: Vec<ChoiceInput>,
    /// Print "Select all that apply." under the question's text.
    pub select_all: bool,
    pub media: Media,
    /// Writing space in ruled lines.
    pub space: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct QuestionInput {
    pub id: String,
    pub points: Points,
    pub prompt: String,
    pub choices: Vec<ChoiceInput>,
    /// Print "Select all that apply." under the question's text.
    pub select_all: bool,
    pub answer_hint: String,
    pub subquestions: Vec<PartInput>,
    pub media: Media,
    pub space: Option<Space>,
    pub new_page: bool,
}

impl QuestionInput {
    /// A plain question: only an ID, points and a prompt.
    pub fn plain(id: &str, points: Points, prompt: &str) -> QuestionInput {
        QuestionInput {
            id: id.to_string(),
            points,
            prompt: prompt.trim().to_string(),
            choices: Vec::new(),
            select_all: false,
            answer_hint: String::new(),
            subquestions: Vec::new(),
            media: Media::default(),
            space: None,
            new_page: false,
        }
    }
}

fn check_lines(context: &str, lines: u32) -> Result<(), GenerateError> {
    if (1..=MAX_SPACE_LINES).contains(&lines) {
        Ok(())
    } else {
        Err(GenerateError::Invalid(format!(
            "{context}.space must be 1 to {MAX_SPACE_LINES} lines, got {lines}"
        )))
    }
}

/// Finds and opens one picture of the answer key.
pub(super) fn load_image(
    image: &crate::qa::QaImage,
    resolve: Option<ImageResolver<'_>>,
) -> Result<LoadedImage, GenerateError> {
    let resolve = resolve.ok_or_else(|| {
        GenerateError::Invalid(
            "This answer key has images, but no folder to find them in.".to_string(),
        )
    })?;
    let bytes = resolve(&image.src).map_err(GenerateError::Invalid)?;
    let name = image.src.rsplit(['/', '\\']).next().unwrap_or(&image.src);
    let (picture, aspect) = Picture::load(name, bytes).map_err(GenerateError::Invalid)?;
    Ok(LoadedImage {
        picture,
        aspect,
        width_percent: f64::from(image.width),
        draw: image.draw,
    })
}

/// A question's or part's code and pictures.
fn load_media(
    item_code: Option<&str>,
    images: &[crate::qa::QaImage],
    resolve: Option<ImageResolver<'_>>,
) -> Result<Media, GenerateError> {
    Ok(Media {
        code: item_code.unwrap_or_default().to_string(),
        images: images
            .iter()
            .map(|image| load_image(image, resolve))
            .collect::<Result<_, _>>()?,
    })
}

fn choices(source: &[crate::qa::QaChoice]) -> Result<Vec<ChoiceInput>, GenerateError> {
    source
        .iter()
        .map(|choice| {
            let (label, text) = (choice.label.trim(), choice.text.trim());
            if label.is_empty() || text.is_empty() {
                return Err(GenerateError::Invalid(
                    "an answer choice needs a label and text".to_string(),
                ));
            }
            Ok(ChoiceInput {
                label: label.to_string(),
                text: text.to_string(),
            })
        })
        .collect()
}

/// Whether to print "Select all that apply.": for a question marked so whose
/// text does not already say it.
fn asks_for_all(select_all: bool, prompt: &str) -> bool {
    select_all && !prompt.to_lowercase().contains("select all that apply")
}

/// The hint printed in a free-response question whose answer is a number.
fn numeric_answer_hint(answers: &[String]) -> String {
    let Some(specs) = parse_numeric_answers(answers) else {
        return String::new();
    };
    match specs
        .iter()
        .find_map(|spec| spec.units.as_deref().filter(|u| !u.is_empty()))
    {
        Some(units) => format!("Answer in {units}"),
        None => "Numeric answer".to_string(),
    }
}

fn part(
    index: usize,
    parent: &QaQuestion,
    sub: &QaSubquestion,
    resolve: Option<ImageResolver<'_>>,
) -> Result<PartInput, GenerateError> {
    let context = format!("question[{:?}].subquestions[{index}]", parent.id);
    let space = match sub.space {
        None => None,
        Some(Space::Lines(lines)) => {
            check_lines(&context, lines)?;
            Some(lines)
        }
        Some(Space::RestOfPage) => {
            return Err(GenerateError::Invalid(format!(
                "{context}.space must be 1 to {MAX_SPACE_LINES} lines, got \"rest\""
            )));
        }
    };
    let default_label = default_subquestion_label(index);
    let label = sub
        .label
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map_or(default_label, str::to_string);
    Ok(PartInput {
        id: sub.id.trim().to_string(),
        label,
        points: sub.points,
        prompt: sub.prompt.trim().to_string(),
        choices: choices(&sub.choices)?,
        select_all: asks_for_all(sub.select_all, &sub.prompt),
        media: load_media(
            sub.code.as_ref().map(|c| c.text.as_str()),
            &sub.images,
            resolve,
        )?,
        space,
    })
}

/// The questions of `version` as the generator takes them. `resolve` finds the
/// image files; without it an answer key with images is refused.
pub fn template_questions(
    document: &QaDocument,
    version: Option<&str>,
    resolve: Option<ImageResolver<'_>>,
) -> Result<Vec<QuestionInput>, GenerateError> {
    let questions = questions_for_version(document, version)
        .map_err(|e| GenerateError::Invalid(e.to_string()))?;
    let mut out: Vec<QuestionInput> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (i, question) in questions.iter().enumerate() {
        let id = question.id.trim().to_string();
        if id.is_empty() {
            return Err(GenerateError::Invalid(format!(
                "questions[{i}]: empty 'id'"
            )));
        }
        let context = format!("question[{i}]");
        if let Some(Space::Lines(lines)) = question.space {
            check_lines(&context, lines)?;
        }
        let answer_hint = if question.subquestions.is_empty() && question.choices.is_empty() {
            numeric_answer_hint(&question.answers)
        } else {
            String::new()
        };
        let mut subquestions = Vec::new();
        for (index, sub) in question.subquestions.iter().enumerate() {
            let part = part(index, question, sub, resolve)?;
            if part.id.is_empty() {
                return Err(GenerateError::Invalid(format!(
                    "question[{:?}].subquestions[{index}]: empty 'id'",
                    question.id
                )));
            }
            subquestions.push(part);
        }
        for part_id in std::iter::once(&id).chain(subquestions.iter().map(|p| &p.id)) {
            if seen.contains(part_id) {
                return Err(GenerateError::Invalid(format!(
                    "duplicate question/subquestion id detected: {part_id:?}"
                )));
            }
            seen.push(part_id.clone());
        }
        out.push(QuestionInput {
            id,
            points: question.points,
            prompt: question.prompt.trim().to_string(),
            choices: choices(&question.choices)?,
            select_all: asks_for_all(question.select_all, &question.prompt),
            answer_hint,
            subquestions,
            media: load_media(
                question.code.as_ref().map(|c| c.text.as_str()),
                &question.images,
                resolve,
            )?,
            space: question.space,
            new_page: question.new_page,
        });
    }
    Ok(out)
}
