//! Page geometry and colours of a generated assignment.

/// A colour as red, green, blue, each 0 to 1.
pub type Color = (f32, f32, f32);

pub const PAGE_EDGE_MARGIN: f64 = 24.0;
pub const CONTENT_SIDE_MARGIN: f64 = PAGE_EDGE_MARGIN + 50.0;
pub const PRINT_SAFE_MARGIN: f64 = 36.0;

pub const BOX_LINE: f64 = 0.75;

/// US Letter, in points.
pub const LETTER_W: f64 = 612.0;
pub const LETTER_H: f64 = 792.0;

pub const MIN_QUESTION_BOX_HEIGHT: f64 = 120.0;
pub const QUESTION_GAP: f64 = 8.0;

pub const QUESTION_HEADER_HEIGHT: f64 = 30.0;
pub const QUESTION_INNER_PADDING: f64 = 10.0;
pub const SUBQUESTION_GAP: f64 = 6.0;
pub const SUBQUESTION_MIN_HEIGHT: f64 = 68.0;

pub const COLOR_BLACK: Color = (0.0, 0.0, 0.0);
pub const COLOR_WHITE: Color = (1.0, 1.0, 1.0);
pub const COLOR_QUESTION_TEXT: Color = (0.2, 0.2, 0.2);
pub const COLOR_SUBQUESTION_TEXT: Color = (0.25, 0.25, 0.25);
pub const COLOR_FIELD_LABEL: Color = (0.15, 0.15, 0.15);
