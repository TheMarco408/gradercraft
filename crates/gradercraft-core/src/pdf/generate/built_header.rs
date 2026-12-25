//! A style's built header and its footer: the drawing half.
//! The data, its checks and its file format are
//! [`crate::styles::BuiltHeader`].
//!
//! The header is made of rows (text in up to three slots, a Name/ID line, a
//! rule, blank space) starting at [`HEADER_TOP`], below the corner where a QR
//! code may be printed. Text may use the formatting of `rich_text` and the
//! details `{title}`, `{version}`, `{date}`, `{time_limit}`,
//! `{total_points}` and `{question_count}`; an empty `{date}` or
//! `{time_limit}` prints as a line to write on. A date or time limit the
//! teacher hid, and the version of an assignment without versions, print
//! nothing: the usual word before them ("Date:", "Version") goes too, and a
//! row with nothing left takes no room. The footer prints the page number on
//! every page.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::qa::format_points;
use crate::styles::{
    BuiltHeader, FIELD_GAP, FIELD_HEIGHT, HEADER_TOP, HeaderRow, MIN_SIZE, PageFooter, TOKENS,
};

use super::GenerateError;
use super::canvas::{PageOps, Rect};
use super::constants::*;
use super::fonts::{FontKind, Fonts};
use super::header::{HeaderExtras, draw_field_box, draw_heading, draw_instructions};
use super::input::QuestionInput;
use super::layout::Fields;
use super::questions::{PAGE_NUMBER_FONTSIZE, draw_centered_text, draw_runs};
use super::rich_text::{Line, line_width, parse_rich};

const SLOT_GAP: f64 = 12.0;
const FOOTER_TEXT_SIZE: f64 = 9.0;
const FIELD_WIDTH: f64 = 240.0;
const MAX_HEADER_BOTTOM: f64 = 0.8;
/// Printed for an empty `{date}` or `{time_limit}`: a line to write on.
const BLANK: &str = "________";

static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(\w+)\}").expect("token regex"));

/// What a built header fills in besides the questions.
#[derive(Debug, Clone, Default)]
pub struct HeaderDetails {
    pub title: String,
    /// Empty for an assignment without versions.
    pub version: String,
    pub date: Option<String>,
    pub time_limit: Option<String>,
    /// The teacher chose not to print the date or the time limit.
    pub hide_date: bool,
    pub hide_time_limit: bool,
}

impl HeaderDetails {
    /// The standard header's line under the title, such as
    /// `Date: Monday    Time limit: 50 minutes`; empty when neither is shown.
    pub fn line(&self) -> String {
        let shown = |label: &str, value: &Option<String>, hidden: bool| {
            let value = value.as_deref().unwrap_or("").trim();
            (!hidden && !value.is_empty()).then(|| format!("{label}: {value}"))
        };
        [
            shown("Date", &self.date, self.hide_date),
            shown("Time limit", &self.time_limit, self.hide_time_limit),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("    ")
    }
}

/// The details one assignment fills in (`header_values`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeaderValues {
    pub title: String,
    pub version: String,
    pub date: String,
    pub time_limit: String,
    pub total_points: String,
    pub question_count: String,
    /// The details that print nothing, not even a line to write on.
    pub hidden: Vec<&'static str>,
}

impl HeaderValues {
    pub fn new(details: &HeaderDetails, questions: &[QuestionInput]) -> HeaderValues {
        let total: f64 = questions.iter().map(|q| q.points.value()).sum();
        HeaderValues {
            title: details
                .title
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            version: details.version.clone(),
            date: details.date.as_deref().unwrap_or("").trim().to_string(),
            time_limit: details
                .time_limit
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string(),
            total_points: format_points(total),
            question_count: questions.len().to_string(),
            hidden: [
                ("version", details.version.is_empty()),
                ("date", details.hide_date),
                ("time_limit", details.hide_time_limit),
            ]
            .into_iter()
            .filter_map(|(name, hidden)| hidden.then_some(name))
            .collect(),
        }
    }

    fn get(&self, name: &str) -> &str {
        match name {
            "title" => &self.title,
            "version" => &self.version,
            "date" => &self.date,
            "time_limit" => &self.time_limit,
            "total_points" => &self.total_points,
            "question_count" => &self.question_count,
            _ => "",
        }
    }
}

/// `text` with each `{detail}` replaced; values are escaped so they print as
/// typed (`fill_tokens`).
pub fn fill_tokens(text: &str, values: &HeaderValues) -> String {
    TOKEN
        .replace_all(text, |found: &Captures| {
            let name = &found[1];
            if !TOKENS.contains(&name) {
                return found[0].to_string();
            }
            let filled = values.get(name);
            if filled.is_empty() && (name == "date" || name == "time_limit") {
                return BLANK.to_string();
            }
            let mut escaped = String::with_capacity(filled.len());
            for ch in filled.chars() {
                if "*[]{}$\\".contains(ch) {
                    escaped.push('\\');
                }
                escaped.push(ch);
            }
            escaped
        })
        .into_owned()
}

/// A hidden detail with the usual word before it: `Date: {date}`,
/// `**Time limit:** {time_limit}` or `Version {version}`. Stars are formatting.
static HIDDEN: LazyLock<[(&str, Regex); 3]> = LazyLock::new(|| {
    [
        ("version", r"version|form|ver\.?|v\.?"),
        ("date", r"(?:due |exam |quiz |test )?date|due"),
        ("time_limit", r"time(?: limit| allowed)?|duration"),
    ]
    .map(|(name, words)| {
        let text = format!(
            r"(?i)(?:(?P<open>\*{{0,3}})\b(?:{words})\s*:?(?P<close>\*{{0,3}})\s*:?\s*)?\{{{name}\}}"
        );
        (name, Regex::new(&text).expect("hidden detail regex"))
    })
});
/// What a removed detail can leave behind: empty brackets or formatting, two
/// separators in a row, or one at an end.
static LEFTOVERS: LazyLock<[(Regex, &str); 6]> = LazyLock::new(|| {
    [
        (r"\*{4}|\*{6}", ""),
        (r"\(\s*[-–—|·•,;/]?\s*\)|\[\s*\](?:\{[^}]*\})?", ""),
        (r"([-–—|·•,;/])\s*[-–—|·•,;/]", "$1"),
        (r"^\s*[-–—|·•,;/]\s*|\s*[-–—|·•,;/]\s*$", ""),
        (r"\(\s*[-–—|·•,;/]\s*", "("),
        (r"\s*[-–—|·•,;/]\s*\)", ")"),
    ]
    .map(|(text, with)| (Regex::new(text).expect("leftover regex"), with))
});

/// A row's text without its hidden details, and without what belongs only to
/// them. Text without a hidden detail is returned as it is.
pub(super) fn without_hidden(text: &str, values: &HeaderValues) -> String {
    let mut out = text.to_string();
    for (name, pattern) in HIDDEN.iter() {
        if !values.hidden.contains(name) || !out.contains(&format!("{{{name}}}")) {
            continue;
        }
        out = pattern
            .replace_all(&out, |found: &Captures| {
                let part = |name: &str| found.name(name).map_or("", |m| m.as_str());
                // Stars that open before the word and close after the detail
                // stay in pairs, to be removed together below.
                if part("open") == part("close") {
                    String::new()
                } else {
                    format!("{}{}", part("open"), part("close"))
                }
            })
            .into_owned();
        for (pattern, with) in LEFTOVERS.iter() {
            out = pattern.replace_all(&out, *with).into_owned();
        }
        out = out.trim().to_string();
        // A label of the teacher's own that now ends in nothing.
        let rest = out.trim_end_matches('*').trim_end();
        if rest.ends_with(':') && !rest.contains('{') {
            out.clear();
        }
    }
    out
}

fn draw_text_row(
    page: &mut PageOps,
    row: &HeaderRow,
    y: f64,
    x0: f64,
    x1: f64,
    values: &HeaderValues,
    fonts: &Fonts,
) {
    let slots: [Line; 3] =
        [&row.left, &row.center, &row.right].map(|t| parse_rich(&fill_tokens(t, values)));
    let widths_at = |size: f64| slots.clone().map(|runs| line_width(&runs, size, fonts));
    let mut size = row.size;
    let mut widths = widths_at(size);
    let (left, center, right) = (widths[0], widths[1], widths[2]);
    let needed = if center > 0.0 {
        // The center stays centered, so each side gets half of what is left.
        center + 2.0 * left.max(right) + 2.0 * SLOT_GAP
    } else {
        left + right + SLOT_GAP
    };
    let available = x1 - x0;
    if needed > available {
        size = MIN_SIZE.max(size * available / needed);
        widths = widths_at(size);
    }
    let baseline = y + size;
    let starts = [x0, (x0 + x1) / 2.0 - widths[1] / 2.0, x1 - widths[2]];
    for (slot, runs) in slots.iter().enumerate() {
        if !runs.is_empty() {
            draw_runs(page, runs, starts[slot], baseline, size, fonts, COLOR_BLACK);
        }
    }
}

fn draw_label(page: &mut PageOps, text: &str, x: f64, top: f64) {
    page.text(
        x,
        top + FIELD_HEIGHT * 0.68,
        text,
        11.0,
        FontKind::Regular,
        COLOR_FIELD_LABEL,
    );
}

struct NameId {
    name: Rect,
    id: Option<Rect>,
}

/// The Name (and ID) lines of a row, empty: a printed name is for personalized
/// sheets, which GraderCraft does not make yet.
fn draw_name_id(
    page: &mut PageOps,
    row: &HeaderRow,
    y: f64,
    x0: f64,
    x1: f64,
    fonts: &Fonts,
) -> NameId {
    let mut labels = vec![row.name_label.trim()];
    if row.student_id {
        labels.push(row.id_label.trim());
    }
    let mut boxes: Vec<Rect> = Vec::new();
    if row.layout == "side_by_side" && row.student_id {
        let group_w = (x1 - x0 - FIELD_GAP) / 2.0;
        for (index, label) in labels.iter().enumerate() {
            let gx = x0 + index as f64 * (group_w + FIELD_GAP);
            let label_w = fonts.width(label, 11.0, false) + 4.0;
            draw_label(page, label, gx, y);
            let rect = Rect::new(gx + label_w, y, gx + group_w, y + FIELD_HEIGHT);
            draw_field_box(page, rect, "", fonts);
            boxes.push(rect);
        }
    } else {
        let label_w = labels
            .iter()
            .map(|l| fonts.width(l, 11.0, false))
            .fold(0.0, f64::max)
            + 1.0;
        let start_x = (x0 + x1) / 2.0 - (label_w + FIELD_WIDTH) / 2.0;
        let mut top = y;
        for label in &labels {
            draw_label(page, label, start_x, top);
            let rect = Rect::new(
                start_x + label_w,
                top,
                start_x + label_w + FIELD_WIDTH,
                top + FIELD_HEIGHT,
            );
            draw_field_box(page, rect, "", fonts);
            boxes.push(rect);
            top += FIELD_HEIGHT + FIELD_GAP;
        }
    }
    NameId {
        name: boxes[0],
        id: boxes.get(1).copied(),
    }
}

/// Page 1's header; like `build_info_section`, return where questions start
/// and where the fields are. The title area is the header's own rows: there
/// is none, so `fields.title` is `None`.
#[allow(clippy::too_many_arguments)]
pub fn draw_built_header(
    page: &mut PageOps,
    header: &BuiltHeader,
    page_w: f64,
    page_h: f64,
    values: &HeaderValues,
    instructions: Option<&str>,
    extras: &HeaderExtras,
    fonts: &Fonts,
) -> Result<(f64, Fields), GenerateError> {
    let (x0, x1) = (CONTENT_SIDE_MARGIN, page_w - CONTENT_SIDE_MARGIN);
    let mut y = draw_heading(page, HEADER_TOP, page_w, extras, fonts);
    let mut name_box = None;
    let mut id_box = None;
    for row in &header.rows {
        match row.kind.as_str() {
            "text" => {
                let shown = HeaderRow {
                    left: without_hidden(&row.left, values),
                    center: without_hidden(&row.center, values),
                    right: without_hidden(&row.right, values),
                    ..row.clone()
                };
                let empty = |row: &HeaderRow| {
                    [&row.left, &row.center, &row.right].map(|text| text.trim().is_empty())
                        == [true; 3]
                };
                if empty(&shown) && !empty(row) {
                    // Only hidden details stood here: no gap for them.
                    continue;
                }
                draw_text_row(page, &shown, y, x0, x1, values, fonts);
            }
            "line" => page.line(x0, y + 5.0, x1, y + 5.0, COLOR_BLACK, BOX_LINE),
            "name_id" => {
                let found = draw_name_id(page, row, y, x0, x1, fonts);
                name_box = Some(found.name);
                id_box = found.id;
            }
            _ => {}
        }
        y += row.height();
    }
    if y > page_h * MAX_HEADER_BOTTOM {
        return Err(GenerateError::Invalid(
            "The header is too tall. Leave at least the bottom fifth of page 1 for questions."
                .to_string(),
        ));
    }
    let Some(name) = name_box else {
        return Err(GenerateError::Invalid(
            "The header needs exactly one Name row, so GraderCraft knows where students write their name."
                .to_string(),
        ));
    };
    let picture = extras.instructions_image.as_ref();
    let start_y = draw_instructions(page, y + 20.0, page_w, instructions, picture, fonts);
    Ok((
        start_y,
        Fields {
            header: Rect::new(x0, HEADER_TOP, x1, y),
            title: None,
            student_name: name,
            student_id: id_box,
        },
    ))
}

/// `Page 3 of 5` and its siblings (`page_number_text`).
pub fn page_number_text(numbers: &str, page: usize, total: usize) -> String {
    match numbers {
        "page" => format!("Page {page}"),
        "page_of" => format!("Page {page} of {total}"),
        _ => page.to_string(),
    }
}

/// The page number, and the footer text on the other side.
pub fn draw_footer(
    page: &mut PageOps,
    footer: &PageFooter,
    page_w: f64,
    page_h: f64,
    page_number: usize,
    total: usize,
    fonts: &Fonts,
) {
    let (x0, x1) = (CONTENT_SIDE_MARGIN, page_w - CONTENT_SIDE_MARGIN);
    let baseline = page_h - PRINT_SAFE_MARGIN - PAGE_NUMBER_FONTSIZE * 0.35;
    let number = page_number_text(&footer.numbers, page_number, total);
    let width = fonts.width(&number, PAGE_NUMBER_FONTSIZE, true);
    if footer.position == "center" {
        draw_centered_text(
            page,
            &number,
            page_w / 2.0,
            baseline,
            PAGE_NUMBER_FONTSIZE,
            true,
            fonts,
            COLOR_BLACK,
        );
    } else {
        let x = if footer.position == "left" {
            x0
        } else {
            x1 - width
        };
        page.text(
            x,
            baseline,
            &number,
            PAGE_NUMBER_FONTSIZE,
            FontKind::Bold,
            COLOR_BLACK,
        );
    }
    let text = footer.text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return;
    }
    let text_w = fonts.width(&text, FOOTER_TEXT_SIZE, false);
    let x = if footer.position == "left" {
        x1 - text_w
    } else {
        x0
    };
    page.text(
        x,
        baseline,
        &text,
        FOOTER_TEXT_SIZE,
        FontKind::Regular,
        COLOR_FIELD_LABEL,
    );
}
