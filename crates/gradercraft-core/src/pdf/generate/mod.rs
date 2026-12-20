//! Printable assignment PDFs from an answer key, written with
//! the `krilla` library.
//!
//! | Module | What it does |
//! |--------|--------------|
//! | `constants` | page sizes, margins and colours |
//! | `fonts` | the bundled fonts and text widths |
//! | `rich_text` | bold, italic, underlined and coloured text |
//! | `answer_boxes` | each question's label, border and writing space |
//! | `media` | code and images under a question |
//! | `input` | the answer key's questions, ready to print |
//! | `style` | a teacher's own header |
//! | `built_header` | a header made of rows, and the footer |
//! | `header` | the standard header |
//! | `questions` | measuring and drawing questions |
//! | `layout` | where everything was printed |
//! | this file | putting the pages together |
//!
//! Layout is done first, as plain [`canvas::Op`]s per page, so placement rules
//! are tested without a PDF; `krilla` only writes the result.
//!
//! A style (`render_assignment_styled`) gives the assignment a header of the
//! teacher's own (`style`), or a built one with a footer (`built_header`), and
//! answer boxes.
//!
//! Not supported yet: the Times, Helvetica and Courier font families (a style
//! that asks for one prints in the bundled serif font, and the result says
//! so), the QR code stamp, personalized per-student sheets with
//! their master key, and the bubble sheet.

pub mod answer_boxes;
pub mod built_header;
pub mod canvas;
pub mod constants;
pub mod fonts;
mod header;
pub mod input;
pub mod layout;
pub mod media;
mod questions;
pub mod rich_text;
pub mod style;

#[cfg(test)]
mod style_tests;
#[cfg(test)]
mod tests;

pub use answer_boxes::{AnswerBoxStyle, AnswerSpace, LabelFormat, STANDARD_BOXES};
pub use built_header::HeaderDetails;
pub use canvas::{Op, PageOps, Rect};
pub use input::{ImageResolver, QuestionInput, template_questions};
pub use layout::{DrawnPart, DrawnQuestion, Fields, LayoutBox, MappedQuestion, TemplateLayout};
pub use style::AppliedStyle;

use crate::qa::{QaDocument, QaLookupError};

use constants::{LETTER_H, LETTER_W};
use fonts::Fonts;

/// Why an assignment could not be generated, with a message for the teacher.
#[derive(Debug, thiserror::Error)]
pub enum GenerateError {
    /// Something in the answer key or its images cannot be printed.
    #[error("{0}")]
    Invalid(String),
    /// The PDF could not be written.
    #[error("Could not generate the PDF. {0}")]
    Write(String),
}

impl From<QaLookupError> for GenerateError {
    fn from(error: QaLookupError) -> Self {
        GenerateError::Invalid(error.to_string())
    }
}

/// How the assignment looks beyond what the answer key says.
#[derive(Debug, Clone, Copy, Default)]
pub struct AssignmentStyle {
    pub boxes: AnswerBoxStyle,
}

/// What a generated assignment is: the PDF and where everything is on it.
#[derive(Debug, Clone)]
pub struct GeneratedAssignment {
    pub pdf: Vec<u8>,
    pub pages: usize,
    pub layout: TemplateLayout,
    /// What was drawn on each page, in drawing order: the PDF as data, for
    /// previews and tests.
    pub page_ops: Vec<PageOps>,
    /// The font family the style asked for when it could not be used (every
    /// family but the bundled serif): the assignment is printed in the serif.
    pub font_substituted: Option<String>,
}

/// What `generate_template_pdf` takes besides the questions.
#[derive(Debug, Clone)]
pub struct TemplateSpec<'a> {
    /// The title as printed on page 1 (with the version appended by the caller).
    pub title: &'a str,
    pub instructions: Option<&'a str>,
    pub continued_page_header: Option<&'a str>,
    pub page_w: f64,
    pub page_h: f64,
    pub start_questions_on_first_page: bool,
    pub style: AssignmentStyle,
    /// A style's header, footer and answer boxes; its answer boxes replace
    /// `style.boxes`, and its page size replaces the page size for an own
    /// header.
    pub applied: Option<&'a AppliedStyle>,
    /// What a built header fills in; without it the title is `title`.
    pub details: Option<HeaderDetails>,
}

impl<'a> TemplateSpec<'a> {
    pub fn letter(title: &'a str) -> TemplateSpec<'a> {
        TemplateSpec {
            title,
            instructions: None,
            continued_page_header: None,
            page_w: LETTER_W,
            page_h: LETTER_H,
            start_questions_on_first_page: true,
            style: AssignmentStyle::default(),
            applied: None,
            details: None,
        }
    }
}

fn continued_page_header(title: &str, override_text: Option<&str>) -> String {
    if let Some(text) = override_text.map(str::trim).filter(|t| !t.is_empty()) {
        return text.to_string();
    }
    title
        .split('\n')
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Quiz")
        .to_string()
}

fn has_sized_space(question: &QuestionInput) -> bool {
    question.space.is_some() || question.subquestions.iter().any(|p| p.space.is_some())
}

/// Lay the questions out on pages and write them: `generate_template_pdf`.
pub fn generate_template_pdf(
    questions: &[QuestionInput],
    spec: &TemplateSpec<'_>,
) -> Result<GeneratedAssignment, GenerateError> {
    let fonts = Fonts::new();
    let applied = spec.applied;
    let own_header = applied.filter(|a| a.own_header());
    let built = applied.and_then(|a| a.style.built.as_ref());
    // A family other than the bundled serif cannot be embedded yet.
    let font_substituted = applied
        .map(|a| a.style.font.as_str())
        .filter(|family| *family != crate::styles::DEFAULT_FONT_FAMILY)
        .map(str::to_string);
    let (page_w, page_h) = match own_header {
        Some(a) => a.style.page_size,
        None => (spec.page_w, spec.page_h),
    };
    let boxes = match applied {
        Some(a) => style::answer_box_style(&a.style.boxes)?,
        None => spec.style.boxes,
    };
    let boxes = &boxes;
    let continued = continued_page_header(spec.title, spec.continued_page_header);

    let mut pages: Vec<PageOps> = vec![PageOps::default()];
    let (start_y, fields) = if let Some(header) = built {
        let details = spec.details.clone().unwrap_or_else(|| HeaderDetails {
            title: spec.title.to_string(),
            ..HeaderDetails::default()
        });
        let values = built_header::HeaderValues::new(&details, questions);
        built_header::draw_built_header(
            &mut pages[0],
            header,
            page_w,
            page_h,
            &values,
            spec.instructions,
            &fonts,
        )?
    } else if let Some(own) = own_header {
        style::draw_styled_header(&mut pages[0], own, spec.title, spec.instructions, &fonts)?
    } else {
        header::build_info_section(
            &mut pages[0],
            "",
            "",
            page_w,
            spec.title,
            spec.instructions,
            &fonts,
        )
    };

    let mut remaining = questions;
    let mut page_number = 1;
    let mut current_start_y = start_y;
    let mut drawn: Vec<DrawnQuestion> = Vec::new();

    if !spec.start_questions_on_first_page && !remaining.is_empty() {
        page_number = 2;
        let mut page = PageOps::default();
        current_start_y = header::draw_continued_page_header(&mut page, page_w, &continued, &fonts);
        pages.push(page);
    }

    while !remaining.is_empty() {
        // A tall styled or built header can leave page 1 too short for the
        // first question, which then starts on page 2; so can a first
        // question whose answer space the teacher sized.
        let page_may_be_empty = page_number == 1
            && (own_header.is_some() || built.is_some() || has_sized_space(&remaining[0]));
        let page = pages.last_mut().expect("there is always a page");
        let (count, meta) = questions::draw_questions_on_page(
            page,
            page_number,
            remaining,
            page_w,
            page_h,
            current_start_y,
            &fonts,
            page_may_be_empty,
            boxes,
            built.is_none(),
        )?;
        if count == 0 && !page_may_be_empty {
            return Err(GenerateError::Invalid(
                "No questions could be drawn on the current page".to_string(),
            ));
        }
        drawn.extend(meta);
        remaining = &remaining[count..];
        if remaining.is_empty() {
            break;
        }
        page_number += 1;
        let mut page = PageOps::default();
        current_start_y = header::draw_continued_page_header(&mut page, page_w, &continued, &fonts);
        pages.push(page);
    }

    if let Some(header) = built {
        let total = pages.len();
        for (index, page) in pages.iter_mut().enumerate() {
            built_header::draw_footer(
                page,
                &header.footer,
                page_w,
                page_h,
                index + 1,
                total,
                &fonts,
            );
        }
    }

    let pdf = canvas::render_pdf(&pages, page_w, page_h, &fonts).map_err(GenerateError::Write)?;
    Ok(GeneratedAssignment {
        pdf,
        pages: pages.len(),
        page_ops: pages,
        layout: TemplateLayout {
            page_w,
            page_h,
            fields,
            drawn,
        },
        font_substituted,
    })
}

/// The assignment PDF of an answer key (`render_assignment`): version
/// `version` (the first when `None`), titled and instructed as the key says.
///
/// `resolve_image` finds the key's pictures; without it a key with pictures
/// is refused. The version letter is part of the printed title
/// ("Quiz 1 (A)"), and is "A" for a key without versions.
pub fn render_assignment(
    document: &QaDocument,
    version: Option<&str>,
    resolve_image: Option<ImageResolver<'_>>,
    style: AssignmentStyle,
) -> Result<GeneratedAssignment, GenerateError> {
    render_assignment_styled(document, version, resolve_image, style, None)
}

/// [`render_assignment`] in a teacher's style: its own or built header (and
/// footer), page size, answer boxes and font family.
pub fn render_assignment_styled(
    document: &QaDocument,
    version: Option<&str>,
    resolve_image: Option<ImageResolver<'_>>,
    style: AssignmentStyle,
    applied: Option<&AppliedStyle>,
) -> Result<GeneratedAssignment, GenerateError> {
    let selected = match version {
        Some(version) => {
            // A key without versions has the one version "A".
            let known = if document.versions.is_empty() {
                version == "A"
            } else {
                document.versions.iter().any(|v| v == version)
            };
            if !known {
                return Err(GenerateError::Invalid(
                    "Choose an available assignment version.".to_string(),
                ));
            }
            version.to_string()
        }
        None => document
            .versions
            .first()
            .cloned()
            .unwrap_or_else(|| "A".to_string()),
    };
    let questions = template_questions(document, Some(&selected), resolve_image)?;
    let base_title = document.title.as_deref().unwrap_or("Untitled assignment");
    let title = format!("{base_title} ({selected})");
    let spec = TemplateSpec {
        title: &title,
        instructions: document.instructions.as_deref(),
        continued_page_header: document.continued_page_header.as_deref(),
        page_w: LETTER_W,
        page_h: LETTER_H,
        start_questions_on_first_page: document.questions_start_page == 1,
        style,
        applied,
        details: Some(HeaderDetails {
            title: base_title.to_string(),
            version: selected,
            date: document.date.clone(),
            time_limit: document.time_limit.clone(),
        }),
    };
    generate_template_pdf(&questions, &spec)
}
