//! A style's own header: the drawing half.
//!
//! The teacher's blank assignment, kept as a one-page PDF, is copied onto
//! page 1 of every assignment made with the style, cut to the `header` area
//! and printed as vector content (a PDF page embedded by `krilla`), so it
//! prints as sharply as the original. The old title is whited out and the
//! new one printed over it. The name, ID and title areas are reported in
//! `layout.fields`, so scans can be named from them.
//!
//! The areas of a [`Style`] are fractions of its page; here they become points
//! with [`StyleBox::points`]. The data, its checks and its file format are
//! [`crate::styles`].
//!
//! Known limit: the old title's text is covered by a white box but not removed
//! from the PDF, so a text search still finds it. Not supported yet: a name or
//! ID printed in the field, which only a personalized sheet needs.

use std::sync::Arc;

use krilla::pdf::{Pdf, PdfDocument};

use crate::styles::{AnswerBoxes, Style, StyleBox};

use super::GenerateError;
use super::answer_boxes::{AnswerBoxStyle, AnswerSpace, LabelFormat};
use super::canvas::{Op, PageOps, Picture, Rect};
use super::constants::*;
use super::fonts::Fonts;
use super::header::{HeaderExtras, SUBTITLE_SIZE, draw_heading, draw_instructions, draw_subtitle};
use super::layout::Fields;
use super::questions::{draw_centered_text, fit_font_size};

/// Where the questions start below the header: the gap the standard page
/// leaves below its student ID line.
const GAP_BELOW_HEADER: f64 = 22.0;

/// A style ready to draw: the style and, for its own header, its one-page PDF.
#[derive(Debug, Clone)]
pub struct AppliedStyle {
    pub style: Style,
    pub source_pdf: Option<Vec<u8>>,
}

impl AppliedStyle {
    /// Whether the header is the teacher's own (`AppliedStyle.header`).
    pub fn own_header(&self) -> bool {
        self.style.header.is_some() && self.source_pdf.is_some()
    }
}

/// The answer boxes a style asks for, or the teacher-facing reason they are
/// not usable.
pub fn answer_box_style(boxes: &AnswerBoxes) -> Result<AnswerBoxStyle, GenerateError> {
    let label = match boxes.label.as_str() {
        "standard" => LabelFormat::Standard,
        "problem" => LabelFormat::Problem,
        "question" => LabelFormat::Question,
        _ => {
            return Err(GenerateError::Invalid(
                "Choose how questions are labeled.".to_string(),
            ));
        }
    };
    let space = match boxes.space.as_str() {
        "blank" => AnswerSpace::Blank,
        "lined" => AnswerSpace::Lined,
        "grid" => AnswerSpace::Grid,
        _ => {
            return Err(GenerateError::Invalid(
                "Choose blank, lined or grid answer space.".to_string(),
            ));
        }
    };
    Ok(AnswerBoxStyle {
        label,
        space,
        border: boxes.border,
    })
}

fn rect_of(area: &StyleBox, page_w: f64, page_h: f64) -> Rect {
    let (x0, y0, x1, y1) = area.points(page_w, page_h);
    Rect::new(x0, y0, x1, y1)
}

/// The one-page PDF as a picture.
fn load_source(bytes: &[u8]) -> Result<Picture, GenerateError> {
    let broken = || {
        GenerateError::Invalid(
            "The blank assignment of this style can't be read. Upload it again.".to_string(),
        )
    };
    let pdf = Pdf::new(Arc::new(bytes.to_vec())).map_err(|_| broken())?;
    if pdf.pages().len() != 1 {
        return Err(broken());
    }
    Ok(Picture::PdfPage(PdfDocument::new(Arc::new(pdf)), 0))
}

/// White out `rect` and print `title` in it, the first line bold and the
/// others regular, each as large as fits (`_draw_title`).
fn draw_title(page: &mut PageOps, rect: Rect, title: &str, fonts: &Fonts) {
    page.rect(rect, Some(COLOR_WHITE), None);
    let lines: Vec<&str> = title
        .trim()
        .split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return;
    }
    let box_w = (rect.width() - 6.0).max(1.0);
    let per_line = rect.height() / lines.len() as f64;
    let sizes: Vec<f64> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            fit_font_size(
                line,
                box_w,
                (per_line * 0.72).clamp(5.0, 18.0).max(5.0),
                5.0,
                index == 0,
                fonts,
            )
        })
        .collect();
    let total: f64 = sizes.iter().map(|s| s * 1.2).sum();
    let mut baseline = rect.y0 + ((rect.height() - total) / 2.0).max(0.0);
    for (index, (line, size)) in lines.iter().zip(&sizes).enumerate() {
        baseline += size;
        draw_centered_text(
            page,
            line,
            (rect.x0 + rect.x1) / 2.0,
            baseline,
            *size,
            index == 0,
            fonts,
            COLOR_BLACK,
        );
        baseline += size * 0.2;
    }
}

/// Page 1's top in the style; like `build_info_section`, return where
/// questions start and where each field is, in points.
pub fn draw_styled_header(
    page: &mut PageOps,
    applied: &AppliedStyle,
    title: &str,
    instructions: Option<&str>,
    extras: &HeaderExtras,
    fonts: &Fonts,
) -> Result<(f64, Fields), GenerateError> {
    let style = &applied.style;
    let (Some(header), Some(name_field), Some(source)) =
        (&style.header, &style.name_field, &applied.source_pdf)
    else {
        return Err(GenerateError::Invalid(
            "This style keeps the standard header.".to_string(),
        ));
    };
    let (page_w, page_h) = style.page_size;
    let header_rect = rect_of(header, page_w, page_h);
    page.ops.push(Op::ClippedImage {
        rect: Rect::new(0.0, 0.0, page_w, page_h),
        clip: header_rect,
        picture: load_source(source)?,
    });

    let title_rect = style.title.as_ref().map(|t| rect_of(t, page_w, page_h));
    if let Some(rect) = title_rect {
        draw_title(page, rect, title, fonts);
    }
    // The teacher's own header fills the top, title included, so the subtitle
    // and then the heading go under it.
    let below = header_rect.y1 + GAP_BELOW_HEADER;
    let below = draw_subtitle(page, below, page_w, SUBTITLE_SIZE, extras, fonts);
    let below = draw_heading(page, below, page_w, extras, fonts);
    let picture = extras.instructions_image.as_ref();
    let start_y = draw_instructions(page, below, page_w, instructions, picture, fonts);
    Ok((
        start_y,
        Fields {
            header: Rect::new(0.0, 0.0, page_w, start_y),
            title: title_rect,
            student_name: rect_of(name_field, page_w, page_h),
            student_id: style
                .student_id_field
                .as_ref()
                .map(|f| rect_of(f, page_w, page_h)),
        },
    ))
}
