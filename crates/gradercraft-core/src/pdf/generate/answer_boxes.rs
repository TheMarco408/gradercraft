//! How each question's box looks: its label, border and writing space.
//!
//! These settings change only what is printed, never where: every box keeps
//! the size and place the standard look gives it.
//!
//! * `label`: `standard` "1.  (10 pts)", `problem` "Problem 1  [10 points]",
//!   `question` "Question 1  (10 points)"; parts follow suit.
//! * `space`: `blank`, `lined` (ruled lines) or `grid` (squares).
//! * `border`: a thin rectangle around each question.
//!
//! Lines and squares are light gray: lighter than what counts as ink on a scan.
//!
//! Reading and writing these settings as JSON is in [`crate::styles`].

use crate::qa::{Points, format_points};

use super::canvas::{PageOps, Rect};
use super::constants::{BOX_LINE, COLOR_BLACK, Color};

/// Ruled lines about 7.8 mm apart (wide ruled); grid squares about 5 mm.
pub const LINE_SPACING: f64 = 22.0;
pub const GRID_SPACING: f64 = 14.0;
/// 0.80 gray scans at about 204 of 255, well above the 180 that counts as ink.
pub const LINE_GRAY: Color = (0.80, 0.80, 0.80);
pub const GRID_GRAY: Color = (0.84, 0.84, 0.84);
pub const LINE_WIDTH: f64 = 0.5;
pub const GRID_WIDTH: f64 = 0.4;
/// Leave the answer hint ("Show your work") readable above the first line.
pub const HINT_HEIGHT: f64 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelFormat {
    #[default]
    Standard,
    Problem,
    Question,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnswerSpace {
    #[default]
    Blank,
    Lined,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnswerBoxStyle {
    pub label: LabelFormat,
    pub space: AnswerSpace,
    pub border: bool,
}

pub const STANDARD_BOXES: AnswerBoxStyle = AnswerBoxStyle {
    label: LabelFormat::Standard,
    space: AnswerSpace::Blank,
    border: false,
};

fn points_text(points: Points) -> String {
    if points.value() == 1.0 {
        "1 point".to_string()
    } else {
        format!("{} points", format_points(points.value()))
    }
}

/// The text that starts a question's box, such as "1.  (10 pts)".
pub fn question_label(number: &str, points: Points, label: LabelFormat) -> String {
    match label {
        LabelFormat::Problem => format!("Problem {number}  [{}]", points_text(points)),
        LabelFormat::Question => format!("Question {number}  ({})", points_text(points)),
        LabelFormat::Standard => format!("{number}.  ({} pts)", format_points(points.value())),
    }
}

/// The text that starts a part, such as "a) (3 pts)"; `part` is "a" or "a)".
pub fn part_label(part: &str, points: Points, label: LabelFormat) -> String {
    let part = part.trim();
    let letter = part.trim_matches(|c| c == '(' || c == ')').trim();
    match label {
        LabelFormat::Problem => format!("({letter}) [{}]", points_text(points)),
        LabelFormat::Question => format!("({letter}) ({})", points_text(points)),
        LabelFormat::Standard => {
            let shown = if part.ends_with(')') {
                part.to_string()
            } else {
                format!("{part})")
            };
            format!("{shown} ({} pts)", format_points(points.value()))
        }
    }
}

pub fn draw_border(page: &mut PageOps, rect: Rect, width: f64) {
    page.rect(rect, None, Some((COLOR_BLACK, width)));
}

/// Fill the writing space `rect` with ruled lines or a grid.
pub fn draw_answer_space(page: &mut PageOps, rect: Rect, space: AnswerSpace, hint: bool) {
    if space == AnswerSpace::Blank {
        return;
    }
    let Rect { x0, mut y0, x1, y1 } = rect;
    if hint {
        y0 += HINT_HEIGHT;
    }
    if y1 - y0 < 4.0 || x1 - x0 < 4.0 {
        return;
    }
    if space == AnswerSpace::Lined {
        let mut y = y0 + LINE_SPACING;
        while y <= y1 - 2.0 {
            page.line(x0, y, x1, y, LINE_GRAY, LINE_WIDTH);
            y += LINE_SPACING;
        }
    } else {
        // Whole squares only, centered in the space, so no sliver of a square
        // is left at an edge.
        let columns = ((x1 - x0) / GRID_SPACING).floor() as i64;
        let rows = ((y1 - y0) / GRID_SPACING).floor() as i64;
        if columns < 1 || rows < 1 {
            return;
        }
        let left = x0 + ((x1 - x0) - columns as f64 * GRID_SPACING) / 2.0;
        let top = y0 + ((y1 - y0) - rows as f64 * GRID_SPACING) / 2.0;
        let right = left + columns as f64 * GRID_SPACING;
        let bottom = top + rows as f64 * GRID_SPACING;
        for column in 0..=columns {
            let x = left + column as f64 * GRID_SPACING;
            page.line(x, top, x, bottom, GRID_GRAY, GRID_WIDTH);
        }
        for row in 0..=rows {
            let y = top + row as f64 * GRID_SPACING;
            page.line(left, y, right, y, GRID_GRAY, GRID_WIDTH);
        }
    }
}

/// The box line width (kept here so a style could change it).
pub const BORDER_WIDTH: f64 = BOX_LINE;
