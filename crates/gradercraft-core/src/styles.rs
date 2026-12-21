//! Assignment styles: how a teacher's generated assignments look.
//!
//! This file holds a style's data, its checks, its file format and how a
//! course stores it; the drawing belongs to the PDF generator.
//!
//! A style has two halves, each optional:
//!
//! * a **header**: the top of a blank assignment the teacher already uses,
//!   with the areas to replace marked on it as fractions of the page (`x, y,
//!   width, height`, from the top-left corner); its first page is kept as a
//!   one-page PDF asset of the course (`source`);
//! * a **built header** made of rows, which also sets the footer;
//! * **answer boxes**: how each question is labeled, bordered and spaced.
//!
//! A style also sets the font family. It is stored in the course's `styles`
//! table as JSON (`id`, `name`, `style`, `source`) and travels between
//! courses as one JSON file with the one-page PDF inside it in base64.
//!
//! The PDF generator draws from [`Style`]; it needs nothing else from here
//! but [`StoredStyle::source`] (the asset's path under the course's
//! `.gradercraft` folder) and [`asset_path`] to open it.

use crate::course::{Course, CourseError};
use crate::pdf::{self, PdfError};
use regex::Regex;
use rusqlite::OptionalExtension;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::LazyLock;

pub const STYLE_FORMAT: &str = "gradercraft-assignment-style";
pub const STYLE_VERSION: i64 = 1;
/// Written only for a style with a built header; both are read.
pub const BUILT_HEADER_VERSION: i64 = 2;
pub const DEFAULT_FONT_FAMILY: &str = "serif";
pub const FONT_FAMILIES: &[&str] = &["serif", "times", "helvetica", "courier"];
pub const STYLE_SUFFIX: &str = ".gcstyle.json";
pub const MAX_STYLE_NAME: usize = 80;
pub const MAX_STYLE_PDF_BYTES: usize = 10 * 1024 * 1024;
/// A style file is the PDF in base64 plus a little JSON.
pub const MAX_STYLE_FILE_BYTES: usize = MAX_STYLE_PDF_BYTES * 4 / 3 + 64 * 1024;
pub const LETTER: (f64, f64) = (612.0, 792.0);
const MAX_PAGE_SIDE: f64 = 2000.0;
const MIN_BOX: f64 = 0.01;
/// The header must leave room on page 1; a longer one would push every
/// question onto page 2 and leave page 1 nearly empty.
const MAX_HEADER_BOTTOM: f64 = 0.8;
const TOLERANCE: f64 = 0.002;

pub const LABEL_FORMATS: &[&str] = &["standard", "problem", "question"];
pub const ANSWER_SPACES: &[&str] = &["blank", "lined", "grid"];
pub const ROW_KINDS: &[&str] = &["text", "name_id", "line", "space"];
pub const NAME_ID_LAYOUTS: &[&str] = &["stacked", "side_by_side"];
pub const NUMBER_FORMATS: &[&str] = &["number", "page", "page_of"];
pub const POSITIONS: &[&str] = &["left", "center", "right"];
/// The details a built header's text may use, filled in for each assignment.
pub const TOKENS: &[&str] = &[
    "title",
    "version",
    "date",
    "time_limit",
    "total_points",
    "question_count",
];

pub const MIN_SIZE: f64 = 6.0;
pub const MAX_SIZE: f64 = 28.0;
pub const MAX_ROWS: usize = 16;
pub const MAX_SLOT: usize = 200;
pub const MAX_LABEL: usize = 30;
pub const MAX_FOOTER_TEXT: usize = 60;
/// A built header starts below the corner where a QR code may be printed.
pub const HEADER_TOP: f64 = 90.0;
pub const FIELD_HEIGHT: f64 = 34.0;
pub const FIELD_GAP: f64 = 16.0;

/// Why a style could not be read, saved or used.
#[derive(Debug, thiserror::Error)]
pub enum StyleError {
    /// A style that cannot be saved or used, with a message for the teacher (422).
    #[error("{0}")]
    Invalid(String),
    /// A style or asset that is not there (404).
    #[error("{0}")]
    NotFound(String),
    /// Another style has this name (409).
    #[error("{0}")]
    Conflict(String),
    /// A preview's answer key that cannot be read; the location says where (422).
    #[error(transparent)]
    Parse(#[from] crate::qa::QaParseError),
    /// The PDF could not be written (500).
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Course(#[from] CourseError),
    #[error("The course's files could not be used: {0}")]
    Io(#[from] std::io::Error),
}

impl From<rusqlite::Error> for StyleError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(CourseError::Database(e))
    }
}

fn invalid<T>(message: impl Into<String>) -> Result<T, StyleError> {
    Err(StyleError::Invalid(message.into()))
}

fn not_found() -> StyleError {
    StyleError::NotFound("Assignment style not found.".into())
}

/// An area of page 1, each value 0 to 1 of the page from the top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl StyleBox {
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    /// The box in PDF points: `x0, y0, x1, y1`.
    pub fn points(&self, page_w: f64, page_h: f64) -> (f64, f64, f64, f64) {
        (
            self.x * page_w,
            self.y * page_h,
            self.right() * page_w,
            self.bottom() * page_h,
        )
    }

    pub fn contains(&self, other: &StyleBox) -> bool {
        other.x >= self.x - TOLERANCE
            && other.y >= self.y - TOLERANCE
            && other.right() <= self.right() + TOLERANCE
            && other.bottom() <= self.bottom() + TOLERANCE
    }

    pub fn overlaps(&self, other: &StyleBox) -> bool {
        self.right().min(other.right()) - self.x.max(other.x) > TOLERANCE
            && self.bottom().min(other.bottom()) - self.y.max(other.y) > TOLERANCE
    }

    fn to_json(self) -> Value {
        json!([
            round_to(self.x, 4),
            round_to(self.y, 4),
            round_to(self.width, 4),
            round_to(self.height, 4)
        ])
    }
}

fn round_to(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

/// How each question's box looks: its label, border and writing space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerBoxes {
    pub label: String,
    pub space: String,
    pub border: bool,
}

impl Default for AnswerBoxes {
    fn default() -> Self {
        Self {
            label: "standard".into(),
            space: "blank".into(),
            border: false,
        }
    }
}

impl AnswerBoxes {
    pub fn errors(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if !LABEL_FORMATS.contains(&self.label.as_str()) {
            errors.push("Choose how questions are labeled.".into());
        }
        if !ANSWER_SPACES.contains(&self.space.as_str()) {
            errors.push("Choose blank, lined or grid answer space.".into());
        }
        errors
    }

    fn to_json(&self) -> Value {
        json!({"label": self.label, "space": self.space, "border": self.border})
    }

    /// Settings from a style file; missing ones keep the standard look.
    /// Anything unusable reads as an empty label, which [`Style::errors`]
    /// refuses.
    fn from_json(data: Option<&Value>) -> Self {
        let standard = Self::default();
        let refused = Self {
            label: String::new(),
            ..standard.clone()
        };
        let Some(data) = data.filter(|d| !d.is_null()) else {
            return standard;
        };
        let Some(map) = data.as_object() else {
            return refused;
        };
        let text = |key: &str, default: &str| match map.get(key) {
            None => Some(default.to_string()),
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => None,
        };
        let border = match map.get("border") {
            None => Some(false),
            Some(Value::Bool(b)) => Some(*b),
            Some(_) => None,
        };
        match (text("label", "standard"), text("space", "blank"), border) {
            (Some(label), Some(space), Some(border)) => Self {
                label,
                space,
                border,
            },
            _ => refused,
        }
    }
}

/// One row of a built header.
#[derive(Debug, Clone, PartialEq)]
pub struct HeaderRow {
    pub kind: String,
    pub left: String,
    pub center: String,
    pub right: String,
    /// Text size in points; for `space`, its height.
    pub size: f64,
    /// `name_id` only.
    pub layout: String,
    pub name_label: String,
    pub id_label: String,
    pub student_id: bool,
}

impl Default for HeaderRow {
    fn default() -> Self {
        Self {
            kind: "text".into(),
            left: String::new(),
            center: String::new(),
            right: String::new(),
            size: 11.0,
            layout: "stacked".into(),
            name_label: "Name".into(),
            id_label: "Student ID".into(),
            student_id: true,
        }
    }
}

impl HeaderRow {
    pub fn height(&self) -> f64 {
        match self.kind.as_str() {
            "text" => self.size * 1.35,
            "line" => 12.0,
            "space" => self.size,
            _ => {
                let stacked = self.layout == "stacked" && self.student_id;
                (if stacked {
                    2.0 * FIELD_HEIGHT + FIELD_GAP
                } else {
                    FIELD_HEIGHT
                }) + 8.0
            }
        }
    }
}

/// The page number on every page, and optional text on the other side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFooter {
    pub numbers: String,
    pub position: String,
    pub text: String,
}

impl Default for PageFooter {
    fn default() -> Self {
        Self {
            numbers: "page_of".into(),
            position: "center".into(),
            text: String::new(),
        }
    }
}

/// A page-1 header made of rows, and the footer on every page.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltHeader {
    pub rows: Vec<HeaderRow>,
    pub footer: PageFooter,
}

impl BuiltHeader {
    /// The header a built header starts from: the browser replaces its
    /// placeholder text.
    pub fn starter() -> Self {
        let text = |left: &str, center: &str, right: &str, size: f64| HeaderRow {
            left: left.into(),
            center: center.into(),
            right: right.into(),
            size,
            ..HeaderRow::default()
        };
        Self {
            rows: vec![
                text("Course name", "", "Term", 11.0),
                text("", "**{title}**", "", 16.0),
                text("", "Instructor name", "", 11.0),
                HeaderRow {
                    kind: "line".into(),
                    ..HeaderRow::default()
                },
                HeaderRow {
                    kind: "name_id".into(),
                    layout: "side_by_side".into(),
                    ..HeaderRow::default()
                },
                text(
                    "Date: {date}",
                    "Time: {time_limit}",
                    "Total: {total_points} points",
                    10.0,
                ),
            ],
            footer: PageFooter::default(),
        }
    }

    /// The height the rows take on page 1, in points.
    pub fn height(&self) -> f64 {
        self.rows.iter().map(HeaderRow::height).sum()
    }

    /// Everything wrong with a built header, as sentences for the teacher.
    pub fn errors(&self, page_h: f64) -> Vec<String> {
        let mut errors = Vec::new();
        if self.rows.is_empty() {
            errors.push("Add at least the Name row to the header.".into());
        }
        if self.rows.len() > MAX_ROWS {
            errors.push(format!("A header can have at most {MAX_ROWS} rows."));
        }
        let name_rows = self.rows.iter().filter(|r| r.kind == "name_id").count();
        if name_rows != 1 && !self.rows.is_empty() {
            errors.push("The header needs exactly one Name row, so GraderCraft knows where students write their name.".into());
        }
        for (index, row) in self.rows.iter().enumerate() {
            let place = format!("Row {}", index + 1);
            if !ROW_KINDS.contains(&row.kind.as_str()) {
                errors.push(format!("{place} is not a kind of row GraderCraft knows."));
                continue;
            }
            if matches!(row.kind.as_str(), "text" | "space")
                && !(MIN_SIZE <= row.size && row.size <= MAX_SIZE)
            {
                errors.push(format!(
                    "{place}: sizes go from {MIN_SIZE} to {MAX_SIZE} points."
                ));
            }
            if row.kind == "text" {
                for (slot, text) in [
                    ("left", &row.left),
                    ("center", &row.center),
                    ("right", &row.right),
                ] {
                    errors.extend(text_errors(&format!("{place} ({slot})"), text, MAX_SLOT));
                }
            }
            if row.kind == "name_id" {
                if !NAME_ID_LAYOUTS.contains(&row.layout.as_str()) {
                    errors.push(format!("{place}: choose stacked or side by side."));
                }
                let mut labels = vec![&row.name_label];
                if row.student_id {
                    labels.push(&row.id_label);
                }
                for label in labels {
                    if label.trim().is_empty() {
                        errors.push(format!("{place}: enter a label for each writing line."));
                    } else if label.chars().count() > MAX_LABEL {
                        errors.push(format!(
                            "{place}: labels can be at most {MAX_LABEL} characters."
                        ));
                    }
                }
            }
        }
        let footer = &self.footer;
        if !NUMBER_FORMATS.contains(&footer.numbers.as_str()) {
            errors.push("Choose how page numbers look.".into());
        }
        if !POSITIONS.contains(&footer.position.as_str()) {
            errors.push("Choose where the page number goes: left, center or right.".into());
        }
        if footer.text.chars().count() > MAX_FOOTER_TEXT {
            errors.push(format!(
                "Footer text can be at most {MAX_FOOTER_TEXT} characters."
            ));
        }
        if footer.text.chars().any(char::is_numeric) {
            errors.push("Footer text cannot contain digits: GraderCraft reads the page number there to put scanned pages in order.".into());
        }
        if footer.text.contains(['{', '*', '[']) {
            errors.push("Footer text is printed as typed, without details or formatting.".into());
        }
        if HEADER_TOP + self.height() > page_h * MAX_HEADER_BOTTOM {
            errors.push(
                "The header is too tall. Leave at least the bottom fifth of page 1 for questions."
                    .into(),
            );
        }
        errors
    }

    fn to_json(&self) -> Value {
        let rows: Vec<Value> = self
            .rows
            .iter()
            .map(|row| match row.kind.as_str() {
                "text" => json!({
                    "kind": "text", "left": row.left, "center": row.center,
                    "right": row.right, "size": row.size,
                }),
                "name_id" => json!({
                    "kind": "name_id", "layout": row.layout, "name_label": row.name_label,
                    "id_label": row.id_label, "student_id": row.student_id,
                }),
                "space" => json!({"kind": "space", "size": row.size}),
                other => json!({"kind": other}),
            })
            .collect();
        json!({
            "rows": rows,
            "footer": {
                "numbers": self.footer.numbers, "position": self.footer.position,
                "text": self.footer.text,
            },
        })
    }

    /// Read a built header; checking it is [`BuiltHeader::errors`]' job.
    fn from_json(data: &Value) -> Result<Self, String> {
        let Some(raw_rows) = data.get("rows").and_then(Value::as_array) else {
            return Err("The header in this style has no rows.".into());
        };
        let mut rows = Vec::new();
        for raw in raw_rows {
            let Some(raw) = raw.as_object() else {
                return Err("A header row in this style is damaged.".into());
            };
            let student_id = match raw.get("student_id") {
                None => true,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("A header row in this style is damaged.".into()),
            };
            let defaults = HeaderRow::default();
            rows.push(HeaderRow {
                kind: string_of(raw, "kind", &defaults.kind)?,
                left: string_of(raw, "left", "")?,
                center: string_of(raw, "center", "")?,
                right: string_of(raw, "right", "")?,
                size: match raw.get("size") {
                    None => 11.0,
                    Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
                    Some(_) => return Err("A header row's size is not a number.".into()),
                },
                layout: string_of(raw, "layout", &defaults.layout)?,
                name_label: string_of(raw, "name_label", &defaults.name_label)?,
                id_label: string_of(raw, "id_label", &defaults.id_label)?,
                student_id,
            });
        }
        let empty = Map::new();
        let footer = match data.get("footer") {
            None => &empty,
            Some(Value::Object(map)) => map,
            // Any empty value means "no footer settings".
            Some(Value::Null | Value::Bool(false)) => &empty,
            Some(Value::String(s)) if s.is_empty() => &empty,
            Some(Value::Array(a)) if a.is_empty() => &empty,
            Some(Value::Number(n)) if n.as_f64() == Some(0.0) => &empty,
            Some(_) => return Err("The footer in this style is damaged.".into()),
        };
        let defaults = PageFooter::default();
        Ok(Self {
            rows,
            footer: PageFooter {
                numbers: string_of(footer, "numbers", &defaults.numbers)?,
                position: string_of(footer, "position", &defaults.position)?,
                text: string_of(footer, "text", "")?,
            },
        })
    }
}

fn string_of(map: &Map<String, Value>, key: &str, default: &str) -> Result<String, String> {
    match map.get(key) {
        None => Ok(default.to_string()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(format!(
            "The header's {} is not text.",
            key.replace('_', " ")
        )),
    }
}

static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(\w+)\}").expect("token regex"));

fn text_errors(place: &str, text: &str, max_length: usize) -> Vec<String> {
    let mut errors = Vec::new();
    if text.chars().count() > max_length {
        errors.push(format!("{place} can be at most {max_length} characters."));
    }
    for found in TOKEN.captures_iter(text) {
        let name = &found[1];
        if !TOKENS.contains(&name) {
            let known: Vec<String> = TOKENS.iter().map(|t| format!("{{{t}}}")).collect();
            errors.push(format!(
                "{place}: {{{name}}} is not a detail GraderCraft fills in. Use {}.",
                known.join(", ")
            ));
        }
    }
    errors.extend(
        crate::pdf::generate::rich_text::rich_text_errors(text)
            .into_iter()
            .map(|e| format!("{place}: {e}")),
    );
    errors
}

/// A style: the data the PDF generator draws from.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub name: String,
    pub page_size: (f64, f64),
    /// `None` keeps GraderCraft's standard header; then the three areas
    /// below are `None` too, and the style has no PDF.
    pub header: Option<StyleBox>,
    pub name_field: Option<StyleBox>,
    pub student_id_field: Option<StyleBox>,
    pub title: Option<StyleBox>,
    pub boxes: AnswerBoxes,
    /// A header built from rows; never together with `header`.
    pub built: Option<BuiltHeader>,
    pub font: String,
}

impl Style {
    /// A style with the standard header and look, called `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            page_size: LETTER,
            header: None,
            name_field: None,
            student_id_field: None,
            title: None,
            boxes: AnswerBoxes::default(),
            built: None,
            font: DEFAULT_FONT_FAMILY.into(),
        }
    }

    /// Everything wrong with the style, as sentences for the teacher.
    pub fn errors(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let name = self.name.trim();
        if name.is_empty() {
            errors.push("Enter a name for the style.".into());
        } else if name.chars().count() > MAX_STYLE_NAME {
            errors.push(format!(
                "Style names can be at most {MAX_STYLE_NAME} characters."
            ));
        }
        let (width, height) = self.page_size;
        if ![width, height]
            .iter()
            .all(|side| side.is_finite() && 0.0 < *side && *side <= MAX_PAGE_SIDE)
        {
            errors.push("The page size of this style is not usable.".into());
        }
        errors.extend(self.boxes.errors());
        if !FONT_FAMILIES.contains(&self.font.as_str()) {
            errors.push("Choose one of the fonts GraderCraft offers.".into());
        }
        if let Some(built) = &self.built {
            if self.header.is_some() {
                errors.push("A style has either its own blank assignment's header or a built header, not both.".into());
            } else {
                errors.extend(built.errors(height));
            }
        }

        let Some(header) = self.header else {
            if self.name_field.is_some() || self.student_id_field.is_some() || self.title.is_some()
            {
                errors.push("Draw the header before the title, name and ID areas.".into());
            } else if (width, height) != LETTER {
                errors.push("A style with the standard header uses US Letter pages.".into());
            }
            return errors;
        };
        if self.name_field.is_none() {
            errors.push("Draw where students write their name.".into());
        }

        let areas = [
            ("The header", Some(header)),
            ("The name field", self.name_field),
            ("The student ID field", self.student_id_field),
            ("The title area", self.title),
        ];
        let mut shape_errors = Vec::new();
        for (label, area) in areas {
            let Some(b) = area else { continue };
            if ![b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite()) {
                shape_errors.push(format!("{label} is not a usable box."));
            } else if b.width < MIN_BOX || b.height < MIN_BOX {
                shape_errors.push(format!("{label} is too small. Draw it again."));
            } else if b.x < -TOLERANCE
                || b.y < -TOLERANCE
                || b.right() > 1.0 + TOLERANCE
                || b.bottom() > 1.0 + TOLERANCE
            {
                shape_errors.push(format!("{label} goes off the page."));
            }
        }
        let shaped = shape_errors.is_empty();
        errors.extend(shape_errors);
        let Some(name_field) = self.name_field.filter(|_| shaped) else {
            // Where boxes sit against each other means nothing until each is a box.
            return errors;
        };

        if header.bottom() > MAX_HEADER_BOTTOM {
            errors.push("The header covers too much of the page. Leave at least the bottom fifth for questions.".into());
        }
        for (label, area) in [
            ("The name field", self.name_field),
            ("The student ID field", self.student_id_field),
            ("The title area", self.title),
        ] {
            if let Some(b) = area
                && !header.contains(&b)
            {
                errors.push(format!("{label} must be inside the header."));
            }
        }
        if let Some(id) = self.student_id_field
            && name_field.overlaps(&id)
        {
            errors.push("The name field and the student ID field overlap.".into());
        }
        if let Some(title) = self.title {
            if title.overlaps(&name_field) {
                errors.push("The title area overlaps the name field.".into());
            }
            if let Some(id) = self.student_id_field
                && title.overlaps(&id)
            {
                errors.push("The title area overlaps the student ID field.".into());
            }
        }
        errors
    }

    /// The style, or the teacher-facing reason it cannot be used.
    pub fn validate(self) -> Result<Self, StyleError> {
        let errors = self.errors();
        if errors.is_empty() {
            Ok(self)
        } else {
            invalid(errors.join(" "))
        }
    }

    /// The style as the file format (and the `styles` table) holds it.
    pub fn to_json(&self) -> Value {
        let area = |b: &Option<StyleBox>| b.map_or(Value::Null, StyleBox::to_json);
        let mut data = json!({
            "format": STYLE_FORMAT,
            "version": if self.built.is_some() { BUILT_HEADER_VERSION } else { STYLE_VERSION },
            "name": self.name,
            "page_size": [round_to(self.page_size.0, 2), round_to(self.page_size.1, 2)],
            "header": area(&self.header),
            "name_field": area(&self.name_field),
            "student_id_field": area(&self.student_id_field),
            "title": area(&self.title),
            "boxes": self.boxes.to_json(),
        });
        if let Some(built) = &self.built {
            data["built_header"] = built.to_json();
        }
        if self.font != DEFAULT_FONT_FAMILY {
            data["font"] = json!(self.font);
        }
        data
    }

    /// Read a style from the file format and check it.
    pub fn from_json(data: &Value) -> Result<Self, StyleError> {
        let format_ok = data
            .get("format")
            .and_then(Value::as_str)
            .is_some_and(|f| f == STYLE_FORMAT);
        if !format_ok {
            return invalid("This is not a GraderCraft assignment style file.");
        }
        let version_ok = matches!(
            data.get("version"),
            Some(Value::Number(n))
                if matches!(n.as_f64(), Some(v) if v == STYLE_VERSION as f64 || v == BUILT_HEADER_VERSION as f64)
        );
        if !version_ok {
            return invalid("This assignment style was made by a newer version of GraderCraft.");
        }
        let Some(name) = data.get("name").and_then(Value::as_str) else {
            return invalid("This assignment style has no name.");
        };
        let size = data
            .get("page_size")
            .and_then(Value::as_array)
            .filter(|a| a.len() == 2 && a.iter().all(Value::is_number))
            .and_then(|a| Some((a[0].as_f64()?, a[1].as_f64()?)));
        let Some(page_size) = size else {
            return invalid("This assignment style has no page size.");
        };
        let header = box_from_json(data.get("header"), "The header")?;
        let name_field = box_from_json(data.get("name_field"), "The name field")?;
        if header.is_some() && name_field.is_none() {
            return invalid("This assignment style has no name field.");
        }
        let built = match data.get("built_header").filter(|b| !b.is_null()) {
            Some(raw) => Some(BuiltHeader::from_json(raw).map_err(StyleError::Invalid)?),
            None => None,
        };
        let font = match data.get("font") {
            None => DEFAULT_FONT_FAMILY.to_string(),
            Some(Value::String(s)) => s.clone(),
            Some(_) => return invalid("This assignment style's font is not usable."),
        };
        Self {
            name: normalize_name(name),
            page_size,
            header,
            name_field,
            student_id_field: box_from_json(data.get("student_id_field"), "The student ID field")?,
            title: box_from_json(data.get("title"), "The title area")?,
            boxes: AnswerBoxes::from_json(data.get("boxes")),
            built,
            font,
        }
        .validate()
    }
}

fn box_from_json(value: Option<&Value>, label: &str) -> Result<Option<StyleBox>, StyleError> {
    let Some(value) = value.filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let numbers = value
        .as_array()
        .filter(|a| a.len() == 4 && a.iter().all(Value::is_number))
        .map(|a| a.iter().filter_map(Value::as_f64).collect::<Vec<_>>());
    match numbers {
        Some(n) if n.len() == 4 => Ok(Some(StyleBox {
            x: n[0],
            y: n[1],
            width: n[2],
            height: n[3],
        })),
        _ => invalid(format!("{label} in this style is not a box.")),
    }
}

/// A style's name with its spaces tidied: `" ".join(name.split())`.
pub fn normalize_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A style the course holds: its id, the style, and the asset (a path under
/// the course's `.gradercraft` folder, such as `assets/<hash>.pdf`) holding
/// its one-page blank assignment, or empty for the standard header.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredStyle {
    pub id: String,
    pub style: Style,
    pub source: String,
}

fn stored_from(id: String, style: &str, source: String) -> Result<StoredStyle, StyleError> {
    let data: Value = serde_json::from_str(style).map_err(|_| {
        StyleError::Invalid("This is not a GraderCraft assignment style file.".into())
    })?;
    Ok(StoredStyle {
        id,
        style: Style::from_json(&data)?,
        source,
    })
}

type Row = (String, String, String);

fn read_row(row: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok((row.get(0)?, row.get(2)?, row.get(3)?))
}

/// The course's styles, by name.
pub fn list(course: &Course) -> Result<Vec<StoredStyle>, StyleError> {
    let rows: Vec<Row> = course.read(|db| {
        Ok(db
            .prepare("SELECT * FROM styles ORDER BY name COLLATE NOCASE, id")?
            .query_map([], read_row)?
            .collect::<Result<_, _>>()?)
    })?;
    rows.into_iter()
        .map(|(id, style, source)| stored_from(id, &style, source))
        .collect()
}

/// One style of the course.
pub fn get(course: &Course, style_id: &str) -> Result<StoredStyle, StyleError> {
    let row: Option<Row> = course.read(|db| {
        Ok(db
            .query_row("SELECT * FROM styles WHERE id=?1", [style_id], read_row)
            .optional()?)
    })?;
    let (id, style, source) = row.ok_or_else(not_found)?;
    stored_from(id, &style, source)
}

fn name_taken(
    db: &rusqlite::Connection,
    name: &str,
    except: Option<&str>,
) -> rusqlite::Result<bool> {
    Ok(db
        .query_row(
            "SELECT 1 FROM styles WHERE name = ?1 COLLATE NOCASE AND id != ?2",
            [name, except.unwrap_or("")],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn taken_message(name: &str) -> StyleError {
    StyleError::Conflict(format!("This course already has a style named {name}."))
}

/// Save a style whose one-page PDF is the asset `source` (empty for a style
/// that keeps the standard header). The style is checked first.
pub fn add(course: &Course, style: Style, source: &str) -> Result<StoredStyle, StyleError> {
    let style = style.validate()?;
    if style.header.is_none() == !source.is_empty() {
        return invalid("A style has a blank assignment exactly when it has its own header.");
    }
    let stored = StoredStyle {
        id: uuid::Uuid::new_v4().to_string(),
        style,
        source: source.to_string(),
    };
    let json = stored.style.to_json().to_string();
    let clash = course.write(|db| {
        if name_taken(db, &stored.style.name, None)? {
            return Ok(true);
        }
        db.execute(
            "INSERT INTO styles VALUES (?1, ?2, ?3, ?4)",
            [&stored.id, &stored.style.name, &json, &stored.source],
        )?;
        Ok(false)
    })?;
    if clash {
        return Err(taken_message(&stored.style.name));
    }
    Ok(stored)
}

/// A style as a new-style request describes it: the uploaded blank
/// assignment (`page`, the asset's file name) and the areas drawn on it, or
/// none of them to keep the standard header.
#[derive(Debug, Clone, Default)]
pub struct NewStyle {
    pub name: String,
    pub page: Option<String>,
    pub header: Option<StyleBox>,
    pub name_field: Option<StyleBox>,
    pub student_id_field: Option<StyleBox>,
    pub title: Option<StyleBox>,
    pub boxes: AnswerBoxes,
    pub built: Option<BuiltHeader>,
    pub font: String,
}

/// The style a request describes and its blank assignment (empty for none).
/// Both are checked by [`add`].
pub fn requested_style(course: &Course, request: NewStyle) -> Result<(Style, String), StyleError> {
    let name = normalize_name(&request.name);
    let Some(page) = request.page else {
        if request.header.is_some()
            || request.name_field.is_some()
            || request.student_id_field.is_some()
            || request.title.is_some()
        {
            return invalid("Upload the blank assignment the areas were drawn on.");
        }
        let style = Style {
            boxes: request.boxes,
            built: request.built,
            font: request.font,
            ..Style::new(name)
        };
        return Ok((style, String::new()));
    };
    if request.built.is_some() {
        return invalid(
            "A style has either its own blank assignment's header or a built header, not both.",
        );
    }
    if !is_page_name(&page) {
        return invalid("Upload the blank assignment again.");
    }
    let Some(header) = request.header else {
        return invalid("Draw the header on the blank assignment, or keep the standard header.");
    };
    let source = format!("assets/{page}");
    let page_size = single_page_size(course, &source)?;
    let style = Style {
        name,
        page_size,
        header: Some(header),
        name_field: request.name_field,
        student_id_field: request.student_id_field,
        title: request.title,
        boxes: request.boxes,
        built: None,
        font: request.font,
    };
    Ok((style, source))
}

/// Save the style a request describes.
pub fn create(course: &Course, request: NewStyle) -> Result<StoredStyle, StyleError> {
    let (style, source) = requested_style(course, request)?;
    add(course, style, &source)
}

/// What [`update`] changes about a style.
#[derive(Debug, Clone)]
pub struct StyleUpdate {
    pub name: String,
    pub boxes: AnswerBoxes,
    /// `Some`: replace the built header (`Some(None)` keeps the standard
    /// header). `None`: leave it.
    pub built: Option<Option<BuiltHeader>>,
    pub font: Option<String>,
}

/// Rename a style, change its answer boxes or font, or change its built
/// header; a header copied from a blank assignment stays. Templates already
/// generated keep their look until generated again.
pub fn update(
    course: &Course,
    style_id: &str,
    change: StyleUpdate,
) -> Result<StoredStyle, StyleError> {
    let stored = get(course, style_id)?;
    let mut style = stored.style.clone();
    let name = normalize_name(&change.name);
    style.name = name.clone();
    style.boxes = change.boxes;
    if let Some(built) = change.built {
        if style.header.is_some() {
            return invalid(
                "This style uses its blank assignment's header. To build a header, make a new style.",
            );
        }
        style.built = built;
    }
    if let Some(font) = change.font {
        style.font = font;
    }
    let style = style.validate()?;
    let json = style.to_json().to_string();
    let clash = course.write(|db| {
        if name_taken(db, &name, Some(style_id))? {
            return Ok(true);
        }
        db.execute(
            "UPDATE styles SET name=?1, style=?2 WHERE id=?3",
            [&name, &json, style_id],
        )?;
        Ok(false)
    })?;
    if clash {
        return Err(taken_message(&name));
    }
    Ok(StoredStyle {
        id: style_id.to_string(),
        style,
        source: stored.source,
    })
}

/// Delete a style. Templates already made with it are kept; their
/// assignments go back to the standard look.
pub fn delete(course: &Course, style_id: &str) -> Result<(), StyleError> {
    let found = course.write(|db| {
        db.execute(
            "DELETE FROM assignment_styles WHERE style_id=?1",
            [style_id],
        )?;
        Ok(db.execute("DELETE FROM styles WHERE id=?1", [style_id])? > 0)
    })?;
    if found { Ok(()) } else { Err(not_found()) }
}

// Preview

/// The assignment a preview draws when the request brings none.
pub const SAMPLE_ASSIGNMENT: &str = "---
title: Sample assignment
instructions: Show your work. Write your answers inside the boxes.
date: Monday
time_limit: 50 minutes
---

- (10 points) Explain how a **hash table** handles *collisions*.
- (6 points) Answer both parts.
  - (3 points) What is the running time of binary search?
  - (3 points) Why does it need a sorted list?
";

/// Draw a style that is not saved yet, on a sample or the given answer key:
/// the PDF (`POST /assignment-styles/preview`). The style is checked like a
/// saved one. An empty `qa_markdown` counts as none.
pub fn preview(
    course: &Course,
    request: NewStyle,
    qa_markdown: Option<&str>,
    version: Option<&str>,
) -> Result<Vec<u8>, StyleError> {
    use crate::pdf::generate::{
        AppliedStyle, AssignmentStyle, GenerateError, render_assignment_styled,
    };
    let (style, source) = requested_style(course, request)?;
    let style = style.validate()?;
    let text = qa_markdown
        .filter(|t| !t.is_empty())
        .unwrap_or(SAMPLE_ASSIGNMENT);
    let document = crate::qa::parse_qa_markdown(text)?;
    let source_pdf = if source.is_empty() {
        None
    } else {
        Some(std::fs::read(asset_path(course, &source)?)?)
    };
    let applied = AppliedStyle { style, source_pdf };
    let resolve = |src: &str| -> Result<Vec<u8>, String> {
        let missing = || {
            format!("Image not found: {src}. Remove it and add the picture again in the editor.")
        };
        if !src.starts_with("assets/") {
            return Err(missing());
        }
        let path = asset_path(course, src).map_err(|_| missing())?;
        std::fs::read(path).map_err(|_| missing())
    };
    render_assignment_styled(
        &document,
        version,
        Some(&resolve),
        AssignmentStyle::default(),
        Some(&applied),
    )
    .map(|made| made.pdf)
    .map_err(|e| match e {
        GenerateError::Invalid(message) => StyleError::Invalid(message),
        GenerateError::Write(_) => StyleError::Failed(
            "Could not generate the PDF. Check server storage and try again.".into(),
        ),
    })
}

// Assets

/// Copy `bytes` into the course's content-addressed assets and return the
/// path the style keeps, `assets/<sha256>.pdf`.
pub fn add_pdf_asset(course: &Course, bytes: &[u8]) -> Result<String, StyleError> {
    let hash: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let name = format!("{hash}.pdf");
    let folder = course.root().join(crate::course_service::ASSETS);
    std::fs::create_dir_all(&folder)?;
    let destination = folder.join(&name);
    if !destination.exists() {
        let staging = folder.join(format!(".{name}.{}.part", uuid::Uuid::new_v4()));
        // Write and flush to disk through the same handle. Windows refuses to
        // flush a file that was opened only for reading ("Access is denied"),
        // so the file must not be opened again just to flush it.
        let mut file = std::fs::File::create(&staging)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        // Close it first: Windows cannot rename a file that is still open.
        drop(file);
        std::fs::rename(&staging, &destination)?;
    }
    Ok(format!("assets/{name}"))
}

/// The file of a style's asset, only if it is a file in the course's assets
/// folder.
pub fn asset_path(course: &Course, relative: &str) -> Result<PathBuf, StyleError> {
    let missing = || StyleError::NotFound("Asset not found.".into());
    let base = course.root().join(".gradercraft");
    let assets = base.join("assets").canonicalize().map_err(|_| missing())?;
    let path = base.join(relative).canonicalize().map_err(|_| missing())?;
    if path.starts_with(&assets) && path.is_file() {
        Ok(path)
    } else {
        Err(missing())
    }
}

/// The size, in points, of the one page of the asset `source`, or the
/// message to upload the blank assignment again.
pub fn single_page_size(course: &Course, source: &str) -> Result<(f64, f64), StyleError> {
    let bytes = std::fs::read(asset_path(course, source)?)?;
    let again = || StyleError::Invalid("Upload the blank assignment again.".into());
    if pdf::page_count(&bytes).map_err(|_| again())? != 1 {
        return Err(again());
    }
    let (w, h) = pdf::page_geometry(&bytes, 0)
        .map_err(|_| again())?
        .shown_size();
    Ok((round_to(w, 2), round_to(h, 2)))
}

/// Whether `name` is the file name of an uploaded blank assignment:
/// 64 hex digits and `.pdf`.
pub fn is_page_name(name: &str) -> bool {
    name.len() == 68
        && name.ends_with(".pdf")
        && name[..64]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// Export and import

/// The file name an exported style downloads as.
pub fn download_name(name: &str) -> String {
    static OUTSIDE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^\w\- ]+").expect("download name regex"));
    let stem = OUTSIDE.replace_all(name, "");
    let stem = stem.trim();
    let stem = if stem.is_empty() {
        "assignment-style"
    } else {
        stem
    };
    format!("{stem}{STYLE_SUFFIX}")
}

/// The style as a file another course or computer can import.
pub fn export(course: &Course, stored: &StoredStyle) -> Result<Vec<u8>, StyleError> {
    let mut data = stored.style.to_json();
    if stored.style.header.is_some() {
        if stored.source.is_empty() {
            return invalid("This style's blank assignment is missing.");
        }
        let pdf = std::fs::read(asset_path(course, &stored.source)?)?;
        data["source_pdf"] = json!(base64_encode(&pdf));
    }
    Ok(serde_json::to_vec_pretty(&data).expect("a JSON value always serializes"))
}

/// Read a style file and save it; a style that is not named already is
/// kept as it is, another gets the first free `name 2`, `name 3`. For a
/// style with its own header, its one-page PDF is saved as an asset.
pub fn import(course: &Course, content: &[u8]) -> Result<StoredStyle, StyleError> {
    if content.len() > MAX_STYLE_FILE_BYTES {
        return invalid("This assignment style file is too large.");
    }
    let data: Value = serde_json::from_slice(content).map_err(|_| {
        StyleError::Invalid("This is not a GraderCraft assignment style file.".into())
    })?;
    let mut style = Style::from_json(&data)?;
    let mut source = String::new();
    if style.header.is_some() {
        let Some(encoded) = data.get("source_pdf").and_then(Value::as_str) else {
            return invalid("This assignment style file has no page in it.");
        };
        let pdf = base64_decode(encoded).ok_or_else(|| {
            StyleError::Invalid("The page in this assignment style file is damaged.".into())
        })?;
        let (page, size) = extract_style_page(&pdf)?;
        if size.0.is_nan()
            || size.1.is_nan()
            || (size.0 - style.page_size.0).abs() > 0.5
            || (size.1 - style.page_size.1).abs() > 0.5
        {
            return invalid("The page in this assignment style file does not match its size.");
        }
        source = add_pdf_asset(course, &page)?;
    }
    let taken: Vec<String> = list(course)?
        .into_iter()
        .map(|s| s.style.name.to_lowercase())
        .collect();
    style.name = unused_name(&style.name, &taken);
    add(course, style, &source)
}

fn unused_name(name: &str, taken: &[String]) -> String {
    let free = |candidate: &str| !taken.contains(&candidate.to_lowercase());
    if free(name) {
        return name.to_string();
    }
    (2..)
        .map(|number| format!("{name} {number}"))
        .find(|candidate| free(candidate))
        .expect("an unused number exists")
}

/// Page 1 of a PDF as a one-page PDF, and its size in points.
pub fn extract_style_page(source: &[u8]) -> Result<(Vec<u8>, (f64, f64)), StyleError> {
    let refused = |e: PdfError| match e {
        PdfError::Encrypted => StyleError::Invalid(
            "This PDF is password protected. Remove the password and upload it again.".into(),
        ),
        PdfError::NoPage(_) => StyleError::Invalid("This PDF has no pages.".into()),
        _ => StyleError::Invalid("Choose a PDF file.".into()),
    };
    pdf::page_count(source).map_err(refused)?;
    let page = pdf::split_pages(source, &[0]).map_err(refused)?;
    let (w, h) = pdf::page_geometry(&page, 0).map_err(refused)?.shown_size();
    let (w, h) = (round_to(w, 2), round_to(h, 2));
    if !(0.0 < w && w <= MAX_PAGE_SIDE && 0.0 < h && h <= MAX_PAGE_SIDE) {
        return invalid("The first page of this PDF is not a usable page size.");
    }
    if page.len() > MAX_STYLE_PDF_BYTES {
        return invalid(
            "The first page of this PDF is larger than 10 MB. Export it at a lower resolution.",
        );
    }
    Ok((page, (w, h)))
}

// Base64 (RFC 4648, with padding); reading is strict: any other character is an error.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let last = bytes.len() / 4;
    for (index, group) in bytes.chunks(4).enumerate() {
        let padding = group.iter().rev().take_while(|b| **b == b'=').count();
        if padding > 2 || (padding > 0 && index + 1 != last) {
            return None;
        }
        let mut n = 0u32;
        for (i, b) in group[..4 - padding].iter().enumerate() {
            let value = ALPHABET.iter().position(|a| a == b)? as u32;
            n |= value << (18 - 6 * i);
        }
        let produced = 3 - padding;
        out.extend_from_slice(&n.to_be_bytes()[1..1 + produced]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn blank_pdf(pages: usize, width: i64, height: i64) -> Vec<u8> {
        use lopdf::{Document, Object, dictionary};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let kids: Vec<Object> = (0..pages)
            .map(|_| {
                doc.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "MediaBox" => vec![0.into(), 0.into(), width.into(), height.into()],
                })
                .into()
            })
            .collect();
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => pages as i64,
            }),
        );
        let catalog = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages_id});
        doc.trailer.set("Root", catalog);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    fn course() -> (tempfile::TempDir, Course) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(dir.path(), None).unwrap();
        (dir, course)
    }

    fn with_header(name: &str) -> Style {
        Style {
            page_size: (595.0, 842.0),
            header: Some(StyleBox {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 0.2,
            }),
            name_field: Some(StyleBox {
                x: 0.08,
                y: 0.15,
                width: 0.45,
                height: 0.04,
            }),
            student_id_field: Some(StyleBox {
                x: 0.54,
                y: 0.15,
                width: 0.4,
                height: 0.04,
            }),
            title: Some(StyleBox {
                x: 0.08,
                y: 0.09,
                width: 0.84,
                height: 0.04,
            }),
            ..Style::new(name)
        }
    }

    fn page_asset(course: &Course) -> String {
        add_pdf_asset(course, &blank_pdf(1, 595, 842)).unwrap()
    }

    fn error_of<T: std::fmt::Debug>(result: Result<T, StyleError>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn a_style_round_trips_through_its_json() {
        let mut style = with_header("Department");
        style.boxes = AnswerBoxes {
            label: "problem".into(),
            space: "lined".into(),
            border: true,
        };
        style.font = "times".into();
        let again = Style::from_json(&style.to_json()).unwrap();
        assert_eq!(again, style);
        assert_eq!(style.to_json()["version"], 1);
        assert_eq!(style.to_json()["header"], json!([0.0, 0.0, 1.0, 0.2]));

        let mut built = Style::new("Built");
        built.built = Some(BuiltHeader::starter());
        let data = built.to_json();
        assert_eq!(data["version"], 2);
        assert!(data.get("font").is_none());
        assert_eq!(Style::from_json(&data).unwrap(), built);
    }

    #[test]
    fn the_starter_header_is_a_valid_built_header() {
        assert!(BuiltHeader::starter().errors(LETTER.1).is_empty());
        let mut style = Style::new("Starter");
        style.built = Some(BuiltHeader::starter());
        style.validate().unwrap();
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(Style::new("  ").errors(), ["Enter a name for the style."]);
        assert_eq!(
            Style::new("x".repeat(81)).errors(),
            ["Style names can be at most 80 characters."]
        );
    }

    #[test]
    fn areas_are_checked_against_each_other() {
        let mut style = with_header("Bad");
        style.name_field = Some(StyleBox {
            x: 0.1,
            y: 0.5,
            width: 0.3,
            height: 0.04,
        });
        assert_eq!(
            error_of(style.validate()),
            "The name field must be inside the header."
        );

        let mut style = with_header("Bad");
        style.name_field = None;
        assert_eq!(style.errors(), ["Draw where students write their name."]);

        let mut style = with_header("Bad");
        style.student_id_field = Some(StyleBox {
            x: 0.3,
            y: 0.15,
            width: 0.4,
            height: 0.04,
        });
        assert_eq!(
            style.errors(),
            ["The name field and the student ID field overlap."]
        );

        let mut style = with_header("Bad");
        style.title = Some(StyleBox {
            x: 0.08,
            y: 0.14,
            width: 0.84,
            height: 0.05,
        });
        assert_eq!(
            style.errors(),
            [
                "The title area overlaps the name field.",
                "The title area overlaps the student ID field."
            ]
        );

        let mut style = with_header("Bad");
        style.header = Some(StyleBox {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 0.9,
        });
        assert_eq!(
            style.errors(),
            [
                "The header covers too much of the page. Leave at least the bottom fifth for questions."
            ]
        );

        let mut style = with_header("Bad");
        style.title = Some(StyleBox {
            x: 0.5,
            y: 0.5,
            width: 0.0,
            height: 0.0,
        });
        assert_eq!(
            style.errors(),
            ["The title area is too small. Draw it again."]
        );

        let mut style = Style::new("Bad");
        style.name_field = Some(StyleBox {
            x: 0.0,
            y: 0.0,
            width: 0.5,
            height: 0.1,
        });
        assert_eq!(
            style.errors(),
            ["Draw the header before the title, name and ID areas."]
        );
        let mut style = Style::new("A4");
        style.page_size = (595.0, 842.0);
        assert_eq!(
            style.errors(),
            ["A style with the standard header uses US Letter pages."]
        );
    }

    #[test]
    fn answer_boxes_and_fonts_are_checked() {
        let mut style = Style::new("Odd");
        style.boxes.space = "dots".into();
        style.font = "comic".into();
        assert_eq!(
            style.errors(),
            [
                "Choose blank, lined or grid answer space.",
                "Choose one of the fonts GraderCraft offers."
            ]
        );
    }

    #[test]
    fn a_built_header_is_checked() {
        let mut built = BuiltHeader::starter();
        built.rows[0].left = "Hello {nope} and [x]{color=pink}".into();
        built.rows[1].size = 40.0;
        built.footer.text = "Page 1".into();
        let errors = built.errors(LETTER.1);
        assert_eq!(
            errors,
            [
                "Row 1 (left): {nope} is not a detail GraderCraft fills in. Use {title}, {version}, {date}, {time_limit}, {total_points}, {question_count}.",
                "Row 1 (left): {color=pink} is not a format GraderCraft knows. Use {.underline} or {color=…} with one of: black, gray, red, blue, green, purple, orange.",
                "Row 2: sizes go from 6 to 28 points.",
                "Footer text cannot contain digits: GraderCraft reads the page number there to put scanned pages in order.",
            ]
        );

        let empty = BuiltHeader {
            rows: vec![],
            footer: PageFooter::default(),
        };
        assert_eq!(
            empty.errors(LETTER.1),
            ["Add at least the Name row to the header."]
        );

        let mut two = BuiltHeader::starter();
        two.rows.push(two.rows[4].clone());
        assert_eq!(
            two.errors(LETTER.1),
            [
                "The header needs exactly one Name row, so GraderCraft knows where students write their name."
            ]
        );

        let errors = BuiltHeader::starter().errors(200.0);
        assert_eq!(
            errors,
            ["The header is too tall. Leave at least the bottom fifth of page 1 for questions."]
        );

        let mut many = BuiltHeader::starter();
        for _ in 0..11 {
            many.rows.push(HeaderRow {
                kind: "line".into(),
                ..HeaderRow::default()
            });
        }
        assert!(
            many.errors(LETTER.1)
                .contains(&"A header can have at most 16 rows.".to_string())
        );

        let mut footer = BuiltHeader::starter();
        footer.footer.text = "*bold*".into();
        assert_eq!(
            footer.errors(LETTER.1),
            ["Footer text is printed as typed, without details or formatting."]
        );
    }

    #[test]
    fn style_files_are_read_strictly() {
        let good = || with_header("Department").to_json();
        assert_eq!(
            error_of(Style::from_json(&json!({}))),
            "This is not a GraderCraft assignment style file."
        );
        let mut data = good();
        data["version"] = json!(3);
        assert_eq!(
            error_of(Style::from_json(&data)),
            "This assignment style was made by a newer version of GraderCraft."
        );
        let mut data = good();
        data["name"] = json!(7);
        assert_eq!(
            error_of(Style::from_json(&data)),
            "This assignment style has no name."
        );
        let mut data = good();
        data["page_size"] = json!([1]);
        assert_eq!(
            error_of(Style::from_json(&data)),
            "This assignment style has no page size."
        );
        let mut data = good();
        data["header"] = json!([0, 0, 1]);
        assert_eq!(
            error_of(Style::from_json(&data)),
            "The header in this style is not a box."
        );
        let mut data = good();
        data["name_field"] = Value::Null;
        assert_eq!(
            error_of(Style::from_json(&data)),
            "This assignment style has no name field."
        );
        let mut data = good();
        data["font"] = json!(3);
        assert_eq!(
            error_of(Style::from_json(&data)),
            "This assignment style's font is not usable."
        );
        let mut data = good();
        data["built_header"] = json!({"rows": 3});
        assert_eq!(
            error_of(Style::from_json(&data)),
            "The header in this style has no rows."
        );
        let mut data = good();
        data["boxes"] = json!({"border": "yes"});
        assert!(Style::from_json(&data).is_err());
        let mut data = good();
        data["name"] = json!("  Spaced   out  ");
        assert_eq!(Style::from_json(&data).unwrap().name, "Spaced out");
        // Another program's file is refused.
        let mut data = good();
        data["format"] = json!("other-assignment-style");
        assert_eq!(
            error_of(Style::from_json(&data)),
            "This is not a GraderCraft assignment style file."
        );
        // Missing boxes keep the standard look.
        let mut data = good();
        data.as_object_mut().unwrap().remove("boxes");
        assert_eq!(
            Style::from_json(&data).unwrap().boxes,
            AnswerBoxes::default()
        );
    }

    #[test]
    fn styles_are_added_listed_renamed_and_deleted() {
        let (_dir, course) = course();
        assert!(list(&course).unwrap().is_empty());
        let source = page_asset(&course);
        let first = add(&course, with_header("Department"), &source).unwrap();
        assert_eq!(first.source, source);
        let plain = add(&course, Style::new("alpha"), "").unwrap();
        assert_eq!(
            list(&course)
                .unwrap()
                .iter()
                .map(|s| s.style.name.as_str())
                .collect::<Vec<_>>(),
            ["alpha", "Department"]
        );
        assert_eq!(get(&course, &first.id).unwrap(), first);

        // A name is taken whatever its case.
        assert_eq!(
            error_of(add(&course, Style::new("department"), "")),
            "This course already has a style named department."
        );
        // A header needs its page, and a page needs a header.
        assert_eq!(
            error_of(add(&course, with_header("Another"), "")),
            "A style has a blank assignment exactly when it has its own header."
        );
        assert_eq!(
            error_of(add(&course, Style::new("Another"), &source)),
            "A style has a blank assignment exactly when it has its own header."
        );

        let changed = update(
            &course,
            &first.id,
            StyleUpdate {
                name: " Dept   grid ".into(),
                boxes: AnswerBoxes {
                    label: "question".into(),
                    space: "grid".into(),
                    border: false,
                },
                built: None,
                font: None,
            },
        )
        .unwrap();
        assert_eq!(changed.style.name, "Dept grid");
        assert_eq!(changed.style.header, first.style.header);
        assert_eq!(changed.source, source);
        assert_eq!(get(&course, &first.id).unwrap().style.boxes.space, "grid");

        let same = |name: &str| StyleUpdate {
            name: name.into(),
            boxes: AnswerBoxes::default(),
            built: None,
            font: None,
        };
        assert_eq!(
            error_of(update(&course, &plain.id, same("dept GRID"))),
            "This course already has a style named dept GRID."
        );
        // Keeping its own name is fine.
        update(&course, &plain.id, same("ALPHA")).unwrap();
        let mut dots = same("x");
        dots.boxes.space = "dots".into();
        assert_eq!(
            error_of(update(&course, &plain.id, dots)),
            "Choose blank, lined or grid answer space."
        );
        assert_eq!(
            error_of(update(&course, "missing", same("x"))),
            "Assignment style not found."
        );

        // A style with its own header never gets a built one.
        let built = StyleUpdate {
            built: Some(Some(BuiltHeader::starter())),
            ..same("Dept grid")
        };
        assert_eq!(
            error_of(update(&course, &first.id, built.clone())),
            "This style uses its blank assignment's header. To build a header, make a new style."
        );
        // A plain one can, and can go back.
        let built_style = update(
            &course,
            &plain.id,
            StyleUpdate {
                name: "alpha".into(),
                ..built
            },
        )
        .unwrap();
        assert!(built_style.style.built.is_some());
        let back = update(
            &course,
            &plain.id,
            StyleUpdate {
                built: Some(None),
                font: Some("courier".into()),
                ..same("alpha")
            },
        )
        .unwrap();
        assert!(back.style.built.is_none());
        assert_eq!(back.style.font, "courier");

        course
            .write(|db| {
                db.execute(
                    "INSERT INTO assignments (id, title, source) VALUES ('a', 'A', '')",
                    [],
                )?;
                db.execute(
                    "INSERT INTO assignment_styles VALUES ('a', ?1)",
                    [&plain.id],
                )?;
                Ok(())
            })
            .unwrap();
        delete(&course, &plain.id).unwrap();
        assert_eq!(list(&course).unwrap().len(), 1);
        let links: i64 = course
            .read(
                |db| Ok(db.query_row("SELECT count(*) FROM assignment_styles", [], |r| r.get(0))?),
            )
            .unwrap();
        assert_eq!(links, 0);
        assert_eq!(
            error_of(delete(&course, &plain.id)),
            "Assignment style not found."
        );
    }

    #[test]
    fn a_page_must_be_one_page_in_the_assets() {
        let (_dir, course) = course();
        let one = page_asset(&course);
        assert_eq!(single_page_size(&course, &one).unwrap(), (595.0, 842.0));
        let two = add_pdf_asset(&course, &blank_pdf(2, 595, 842)).unwrap();
        assert_eq!(
            error_of(single_page_size(&course, &two)),
            "Upload the blank assignment again."
        );
        let text = add_pdf_asset(&course, b"not a pdf").unwrap();
        assert_eq!(
            error_of(single_page_size(&course, &text)),
            "Upload the blank assignment again."
        );
        assert_eq!(
            error_of(single_page_size(&course, "assets/none.pdf")),
            "Asset not found."
        );
        assert_eq!(
            error_of(asset_path(&course, "../workspace.sqlite3")),
            "Asset not found."
        );
        assert!(is_page_name(one.strip_prefix("assets/").unwrap()));
        assert!(!is_page_name("../workspace.sqlite3"));
    }

    #[test]
    fn export_then_import_into_another_course() {
        let (_one, first) = course();
        let source = page_asset(&first);
        let stored = add(&first, with_header("Department"), &source).unwrap();
        let file = export(&first, &stored).unwrap();
        let data: Value = serde_json::from_slice(&file).unwrap();
        assert_eq!(data["format"], STYLE_FORMAT);
        assert!(data["source_pdf"].is_string());

        let (_two, second) = course();
        let imported = import(&second, &file).unwrap();
        assert_eq!(imported.style.name, "Department");
        assert_eq!(imported.style.header, stored.style.header);
        assert!(asset_path(&second, &imported.source).is_ok());
        assert_eq!(
            single_page_size(&second, &imported.source).unwrap(),
            (595.0, 842.0)
        );
        assert_eq!(import(&second, &file).unwrap().style.name, "Department 2");
        assert_eq!(import(&second, &file).unwrap().style.name, "Department 3");

        assert_eq!(
            error_of(import(&second, b"{}")),
            "This is not a GraderCraft assignment style file."
        );
        assert_eq!(
            error_of(import(&second, b"not json")),
            "This is not a GraderCraft assignment style file."
        );
        let mut no_page = data.clone();
        no_page.as_object_mut().unwrap().remove("source_pdf");
        assert_eq!(
            error_of(import(&second, no_page.to_string().as_bytes())),
            "This assignment style file has no page in it."
        );
        let mut damaged = data.clone();
        damaged["source_pdf"] = json!("!!!!");
        assert_eq!(
            error_of(import(&second, damaged.to_string().as_bytes())),
            "The page in this assignment style file is damaged."
        );
        let mut wrong = data.clone();
        wrong["page_size"] = json!([612, 792]);
        assert_eq!(
            error_of(import(&second, wrong.to_string().as_bytes())),
            "The page in this assignment style file does not match its size."
        );
        let mut junk = data;
        junk["source_pdf"] = json!(base64_encode(b"not a pdf"));
        assert_eq!(
            error_of(import(&second, junk.to_string().as_bytes())),
            "Choose a PDF file."
        );
        assert_eq!(
            error_of(import(&second, &vec![b' '; MAX_STYLE_FILE_BYTES + 1])),
            "This assignment style file is too large."
        );
    }

    #[test]
    fn a_style_without_a_header_exports_without_a_page() {
        let (_one, first) = course();
        let mut style = Style::new("Lined");
        style.boxes = AnswerBoxes {
            label: "problem".into(),
            space: "lined".into(),
            border: true,
        };
        let stored = add(&first, style, "").unwrap();
        let file = export(&first, &stored).unwrap();
        assert!(
            !String::from_utf8(file.clone())
                .unwrap()
                .contains("source_pdf")
        );
        let (_two, second) = course();
        let imported = import(&second, &file).unwrap();
        assert_eq!(imported.style.boxes.space, "lined");
        assert_eq!(imported.source, "");
    }

    #[test]
    fn a_style_with_a_missing_page_cannot_be_exported() {
        let (_dir, course) = course();
        let source = page_asset(&course);
        let stored = add(&course, with_header("Department"), &source).unwrap();
        std::fs::remove_file(asset_path(&course, &source).unwrap()).unwrap();
        assert_eq!(error_of(export(&course, &stored)), "Asset not found.");
    }

    #[test]
    fn download_names_keep_only_plain_characters() {
        assert_eq!(download_name("Department"), "Department.gcstyle.json");
        assert_eq!(download_name("A/B: c*d"), "AB cd.gcstyle.json");
        assert_eq!(download_name("???"), "assignment-style.gcstyle.json");
        assert_eq!(download_name("Café-1"), "Café-1.gcstyle.json");
    }

    #[test]
    fn base64_matches_the_standard() {
        for (plain, coded) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64_encode(plain), coded);
            assert_eq!(base64_decode(coded).as_deref(), Some(plain));
        }
        for bad in ["Zg", "Zg=", "Z===", "Zm9v Zm9v", "Zg==Zm9v", "Zm9*"] {
            assert_eq!(base64_decode(bad), None, "{bad}");
        }
    }
}
