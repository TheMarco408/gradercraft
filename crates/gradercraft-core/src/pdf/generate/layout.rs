//! What the generator reports about the pages it made, as plain data:
//! where each question's box, text and
//! writing space are, in PDF points from the page's top-left corner.

use crate::qa::{Points, Space};

use super::canvas::Rect;

/// A part of a question as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnPart {
    pub id: String,
    pub label: String,
    pub rect: Rect,
    pub prompt_rect: Rect,
    pub points: Points,
    pub prompt: String,
    pub space: Option<Space>,
    /// What students write in, when the part prints code or an image above it.
    pub region_rect: Option<Rect>,
    /// The writing space; `None` for a part with choices.
    pub answer_rect: Option<Rect>,
}

/// A question as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnQuestion {
    pub id: String,
    pub rect: Rect,
    pub prompt_rect: Rect,
    /// From 1.
    pub page_number: usize,
    pub points: Points,
    pub prompt: String,
    pub subquestions: Vec<DrawnPart>,
    pub space: Option<Space>,
    /// The writing space; `None` for a question with parts or choices.
    pub answer_rect: Option<Rect>,
    pub region_rect: Option<Rect>,
}

/// Where page 1's fields are.
#[derive(Debug, Clone, PartialEq)]
pub struct Fields {
    /// Page 1's header: from the top of the page to where questions start.
    pub header: Rect,
    /// Where the title is: `None` for a built header, which has no title area
    /// of its own, or an own-header style that marks none.
    pub title: Option<Rect>,
    pub student_name: Rect,
    /// `None` when the style has no student ID line.
    pub student_id: Option<Rect>,
}

/// A box as a share of its page, `x, y, width, height` each 0 to 1 rounded to
/// four places, like a region map (`TemplateLayout._box`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutBox {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A graded question or part with where its answer is, in region-map terms.
#[derive(Debug, Clone, PartialEq)]
pub struct MappedQuestion {
    pub question_id: String,
    /// From 1, in printed order.
    pub number: usize,
    pub page: usize,
    pub bbox: LayoutBox,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateLayout {
    pub page_w: f64,
    pub page_h: f64,
    pub fields: Fields,
    pub drawn: Vec<DrawnQuestion>,
}

fn round4(value: f64) -> f64 {
    (value * 10_000.0).round_ties_even() / 10_000.0
}

impl TemplateLayout {
    pub fn box_of(&self, page: usize, rect: Rect) -> LayoutBox {
        LayoutBox {
            page,
            x: round4(rect.x0 / self.page_w),
            y: round4(rect.y0 / self.page_h),
            width: round4(rect.width() / self.page_w),
            height: round4(rect.height() / self.page_h),
        }
    }

    pub fn name_field(&self) -> LayoutBox {
        self.box_of(1, self.fields.student_name)
    }

    pub fn student_id_field(&self) -> Option<LayoutBox> {
        self.fields.student_id.map(|rect| self.box_of(1, rect))
    }

    /// The questions the outline and the region map use: every graded part
    /// (a question without parts is its own), numbered from 1; the box is the
    /// `region_rect` when there is one (code or an image above the writing
    /// space), else the whole box.
    pub fn questions(&self) -> Vec<MappedQuestion> {
        let mut graded: Vec<(&str, usize, Rect)> = Vec::new();
        for question in &self.drawn {
            if question.subquestions.is_empty() {
                graded.push((
                    &question.id,
                    question.page_number,
                    question.region_rect.unwrap_or(question.rect),
                ));
            } else {
                for part in &question.subquestions {
                    graded.push((
                        &part.id,
                        question.page_number,
                        part.region_rect.unwrap_or(part.rect),
                    ));
                }
            }
        }
        graded
            .into_iter()
            .enumerate()
            .map(|(index, (id, page, rect))| MappedQuestion {
                question_id: id.to_string(),
                number: index + 1,
                page,
                bbox: self.box_of(page, rect),
            })
            .collect()
    }
}
