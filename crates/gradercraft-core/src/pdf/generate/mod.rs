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
//! | `header` | the standard header, the heading and the instructions |
//! | `extra_pages` | extra answer pages and the formula sheet, at the end |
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
pub mod extra_pages;
pub mod fonts;
mod header;
pub mod input;
pub mod layout;
pub mod media;
mod questions;
pub mod rich_text;
pub mod style;

#[cfg(test)]
mod extras_tests;
#[cfg(test)]
mod style_tests;
#[cfg(test)]
mod tests;

pub use answer_boxes::{AnswerBoxStyle, AnswerSpace, LabelFormat, STANDARD_BOXES};
pub use built_header::HeaderDetails;
pub use canvas::{Op, PageOps, Rect};
pub use header::{FirstPage, HeaderExtras};
pub use input::{ImageResolver, QuestionInput, template_questions};
pub use layout::{DrawnPart, DrawnQuestion, Fields, LayoutBox, MappedQuestion, TemplateLayout};
pub use style::AppliedStyle;

use crate::qa::{PageNumbers, QaDocument, QaLookupError};
use crate::styles::PageFooter;

use constants::{LETTER_H, LETTER_W, PRINT_SAFE_MARGIN};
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
    /// Where the Name lines go and whether page 1 is a cover page, which
    /// starts the questions on page 2 whatever the field above says. A style's
    /// own header keeps its printed Name lines.
    pub first_page: FirstPage,
    pub style: AssignmentStyle,
    /// A style's header, footer and answer boxes; its answer boxes replace
    /// `style.boxes`, and its page size replaces the page size for an own
    /// header.
    pub applied: Option<&'a AppliedStyle>,
    /// What a built header fills in; without it the title is `title`. The
    /// standard header prints its date and time limit.
    pub details: Option<HeaderDetails>,
    /// The heading above the title, the subtitle below it and the picture by
    /// the instructions.
    pub extras: HeaderExtras,
    /// How many extra answer pages follow the questions.
    pub extra_pages: u32,
    /// How the pages are numbered; anything but `Number` wins over a style's
    /// built footer.
    pub page_numbers: PageNumbers,
    /// The footer line, which also wins over a style's.
    pub footer: Option<&'a str>,
    /// The formula sheet for the end: its file's name and bytes.
    pub formula_sheet: Option<(String, Vec<u8>)>,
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
            first_page: FirstPage::default(),
            style: AssignmentStyle::default(),
            applied: None,
            details: None,
            extras: HeaderExtras::default(),
            extra_pages: 0,
            page_numbers: PageNumbers::default(),
            footer: None,
            formula_sheet: None,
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

/// The footer drawn on every page, or `None` for the plain page number the
/// question pages draw themselves: a style's built footer with what the answer
/// key says in place of its own, or else the key's footer when it has one.
fn page_footer(spec: &TemplateSpec<'_>, built: Option<&PageFooter>) -> Option<PageFooter> {
    let numbers = (!spec.page_numbers.is_default()).then(|| spec.page_numbers.name());
    let mut footer = match built {
        Some(footer) => footer.clone(),
        None if numbers.is_none() && spec.footer.is_none() => return None,
        None => PageFooter {
            numbers: PageNumbers::default().name().to_string(),
            position: "center".to_string(),
            text: String::new(),
        },
    };
    if let Some(numbers) = numbers {
        footer.numbers = numbers.to_string();
    }
    if let Some(text) = spec.footer {
        footer.text = text.to_string();
    }
    Some(footer)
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
    let footer = page_footer(spec, built.map(|header| &header.footer));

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
            &spec.extras,
            spec.first_page.name_position,
            &fonts,
        )?
    } else if let Some(own) = own_header {
        style::draw_styled_header(
            &mut pages[0],
            own,
            spec.title,
            spec.instructions,
            &spec.extras,
            &fonts,
        )?
    } else {
        header::build_info_section(
            &mut pages[0],
            "",
            "",
            (page_w, page_h),
            spec.title,
            &spec
                .details
                .as_ref()
                .map(HeaderDetails::line)
                .unwrap_or_default(),
            spec.instructions,
            &spec.extras,
            spec.first_page,
            &fonts,
        )
    };
    let cover_page = spec.first_page.cover_page;
    // A cover page holds nothing that could give way, so what runs off it is
    // refused even without a heading or a picture.
    if (cover_page || !spec.extras.is_empty()) && start_y > page_h - PRINT_SAFE_MARGIN {
        return Err(GenerateError::Invalid(
            "The heading, the subtitle, the instructions and their pictures don't fit on page 1. \
             Make a picture smaller or shorten the text."
                .to_string(),
        ));
    }

    let mut remaining = questions;
    let mut page_number = 1;
    let mut current_start_y = start_y;
    let mut drawn: Vec<DrawnQuestion> = Vec::new();

    let on_first_page = spec.start_questions_on_first_page && !cover_page;
    if !on_first_page && !remaining.is_empty() {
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
            && (own_header.is_some()
                || built.is_some()
                || !spec.extras.is_empty()
                || has_sized_space(&remaining[0]));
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
            footer.is_none(),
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

    let version = spec.details.as_ref().map_or("", |d| d.version.as_str());
    for number in 1..=spec.extra_pages {
        let mut page = PageOps::default();
        let top = header::draw_continued_page_header(&mut page, page_w, &continued, &fonts);
        extra_pages::draw_extra_page(
            &mut page,
            (number, spec.extra_pages),
            version,
            (page_w, page_h),
            top,
            boxes,
            &fonts,
        );
        pages.push(page);
        if footer.is_none() {
            let place = pages.len();
            let page = pages.last_mut().expect("just added");
            questions::draw_page_number(page, place, page_w, page_h, &fonts);
        }
    }
    // The teacher's sheet is printed untouched, so it gets no page number,
    // but its pages count in "Page 1 of 5".
    let formula_pages = match &spec.formula_sheet {
        Some((name, bytes)) => extra_pages::formula_pages(name, bytes.clone(), page_w, page_h)?,
        None => Vec::new(),
    };

    // Drawn last, when the number of pages is known.
    if let Some(footer) = &footer {
        let total = pages.len() + formula_pages.len();
        for (index, page) in pages.iter_mut().enumerate() {
            built_header::draw_footer(page, footer, page_w, page_h, index + 1, total, &fonts);
        }
    }

    pages.extend(formula_pages);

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
/// is refused, as is one with a formula sheet. The version is part of the
/// printed title ("Quiz 1 (A)"); a key without versions prints none, and
/// takes "A" or nothing as its `version`.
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
            // The one version of a key without versions may be called "A".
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
    // Students only see a version when there are several to tell apart.
    let (title, version) = if document.versions.is_empty() {
        (base_title.to_string(), String::new())
    } else {
        (format!("{base_title} ({selected})"), selected)
    };
    let extras = HeaderExtras {
        heading: document.heading.clone(),
        subtitle: document.subtitle.clone(),
        heading_image: document
            .heading_image
            .as_ref()
            .map(|image| input::load_image(image, resolve_image))
            .transpose()?,
        instructions_image: document
            .instructions_image
            .as_ref()
            .map(|placed| {
                Ok::<_, GenerateError>((
                    input::load_image(&placed.image, resolve_image)?,
                    placed.place,
                ))
            })
            .transpose()?,
    };
    let formula_sheet = document
        .formula_sheet
        .as_ref()
        .map(|src| {
            let missing = || {
                GenerateError::Invalid(format!(
                    "Formula sheet not found: {src}. Remove it and add the PDF again."
                ))
            };
            let bytes = resolve_image.ok_or_else(missing)?(src).map_err(|_| missing())?;
            let name = src.rsplit(['/', '\\']).next().unwrap_or(src);
            Ok::<_, GenerateError>((name.to_string(), bytes))
        })
        .transpose()?;
    let spec = TemplateSpec {
        title: &title,
        instructions: document.instructions.as_deref(),
        continued_page_header: document.continued_page_header.as_deref(),
        page_w: LETTER_W,
        page_h: LETTER_H,
        start_questions_on_first_page: document.questions_start_page == 1,
        first_page: FirstPage {
            name_position: document.name_position,
            cover_page: document.cover_page,
        },
        style,
        applied,
        details: Some(HeaderDetails {
            title: base_title.to_string(),
            version,
            date: document.date.clone(),
            time_limit: document.time_limit.clone(),
            hide_date: !document.show_date,
            hide_time_limit: !document.show_time_limit,
        }),
        extras,
        extra_pages: document.blank_pages,
        page_numbers: document.page_numbers,
        footer: document.footer.as_deref(),
        formula_sheet,
    };
    generate_template_pdf(&questions, &spec)
}
