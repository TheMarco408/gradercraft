//! The top of page 1 and of every later page: the standard header, the
//! teacher's heading above the title and subtitle below it, the instructions
//! with their picture, and the line that continues the header.
//!
//! The Name and Student ID lines sit under the title or, when the answer key
//! asks, in a top corner of page 1. A cover page centers the rest of the
//! header on the page.
//!
//! A style's own header is `style.rs` and its built header `built_header.rs`.
//! Not supported yet: a QR code.

use super::canvas::{Op, PageOps, Rect};
use super::constants::*;
use super::fonts::{FontKind, Fonts};
use super::layout::Fields;
use super::media::{LoadedImage, SizedImage, max_image_height, measure_media};
use super::questions::{
    draw_centered_text, draw_runs, fit_font_size, instruction_wrap, prompt_lines,
};
use super::rich_text::{Line, line_width};
use crate::qa::{NamePosition, Place};
use crate::styles::FIELD_HEIGHT;

const HEADING_SIZE: f64 = 12.0;
const HEADING_LINE_HEIGHT: f64 = 15.0;
/// The subtitle: regular weight, a little smaller than the title.
pub(super) const SUBTITLE_SIZE: f64 = 13.0;
/// A line of the subtitle is this many times its size tall.
const SUBTITLE_SPACING: f64 = 1.25;
/// Below a subtitle that stands alone, so the instructions do not touch it.
const SUBTITLE_GAP: f64 = 12.0;
/// Between a heading's picture, its text and what comes below.
const HEADING_GAP: f64 = 8.0;
/// Between the instructions and the picture beside, above or below them.
const PICTURE_GAP: f64 = 12.0;
/// The most of the line a picture beside the instructions may take, so the
/// words next to it keep room.
const MOST_BESIDE: f64 = 0.65;
/// Under the title: the date and the time limit.
const DETAILS_SIZE: f64 = 11.0;

/// How wide a corner Name or ID field is: its line, 14 points shorter at each
/// end, is then long enough to write a full name on.
const CORNER_FIELD_WIDTH: f64 = 200.0;
/// Between the two fields stacked in a corner.
const CORNER_FIELD_GAP: f64 = 4.0;
/// The least room below the corner fields before anything centered starts.
pub(super) const CORNER_CLEARANCE: f64 = 6.0;

/// Where page 1's Name lines go and whether page 1 is a cover page: the
/// choices of the answer key that move the standard header's parts.
#[derive(Debug, Clone, Copy, Default)]
pub struct FirstPage {
    pub name_position: NamePosition,
    pub cover_page: bool,
}

/// What the answer key adds to page 1's top besides the title and the
/// instructions, for every kind of header.
#[derive(Debug, Clone, Default)]
pub struct HeaderExtras {
    /// Text above the title, several lines allowed; it may be formatted.
    pub heading: Option<String>,
    /// A picture above that text.
    pub heading_image: Option<LoadedImage>,
    /// Text right below the title, several lines allowed; it may be formatted.
    pub subtitle: Option<String>,
    /// A picture by the instructions, and on which side of them.
    pub instructions_image: Option<(LoadedImage, Place)>,
}

impl HeaderExtras {
    pub fn is_empty(&self) -> bool {
        self.heading.is_none()
            && self.heading_image.is_none()
            && self.subtitle.is_none()
            && self.instructions_image.is_none()
    }

    /// The heading as it will be printed on a page `page_w` wide.
    fn measured(&self, page_w: f64, fonts: &Fonts) -> (Option<SizedImage>, Vec<Line>) {
        let width = page_w - 2.0 * CONTENT_SIDE_MARGIN;
        // Half as tall as a question's picture may be: the title, the name
        // line and a question should still fit on the page.
        let picture = self
            .heading_image
            .as_ref()
            .and_then(|image| sized(image, width, max_image_height(LETTER_H) / 2.0));
        let lines = wrapped(self.heading.as_deref(), width, HEADING_SIZE, fonts);
        (picture, lines)
    }
}

/// The printed lines of the heading or the subtitle: the teacher's own line
/// breaks are kept and long lines wrap to `width`.
fn wrapped(text: Option<&str>, width: f64, size: f64, fonts: &Fonts) -> Vec<Line> {
    text.into_iter()
        .flat_map(|text| text.trim_matches('\n').split('\n'))
        .flat_map(|line| match line.trim() {
            // A blank line between two lines stays one.
            "" => vec![Line::new()],
            line => prompt_lines(line, width, size, fonts),
        })
        .collect()
}

/// Draw lines centered on a page `page_w` wide, the first on `baseline`, and
/// return the baseline one line below the last.
fn draw_centered_lines(
    page: &mut PageOps,
    lines: &[Line],
    mut baseline: f64,
    page_w: f64,
    (size, line_height): (f64, f64),
    fonts: &Fonts,
) -> f64 {
    for line in lines {
        let x = (page_w - line_width(line, size, fonts)) / 2.0;
        draw_runs(page, line, x, baseline, size, fonts, COLOR_BLACK);
        baseline += line_height;
    }
    baseline
}

/// The subtitle's lines on a page `page_w` wide.
fn subtitle_lines(extras: &HeaderExtras, page_w: f64, size: f64, fonts: &Fonts) -> Vec<Line> {
    let width = page_w - 2.0 * CONTENT_SIDE_MARGIN;
    wrapped(extras.subtitle.as_deref(), width, size, fonts)
}

/// Draw the subtitle `size` points large from `top_y` down, for a style's
/// header, and return the y below it, which is `top_y` without a subtitle.
pub fn draw_subtitle(
    page: &mut PageOps,
    top_y: f64,
    page_w: f64,
    size: f64,
    extras: &HeaderExtras,
    fonts: &Fonts,
) -> f64 {
    let lines = subtitle_lines(extras, page_w, size, fonts);
    if lines.is_empty() {
        return top_y;
    }
    let line_height = size * SUBTITLE_SPACING;
    let font = (size, line_height);
    draw_centered_lines(page, &lines, top_y + size, page_w, font, fonts);
    top_y + lines.len() as f64 * line_height + SUBTITLE_GAP
}

/// A picture as large as it is printed in a line `width` wide.
fn sized(image: &LoadedImage, width: f64, max_height: f64) -> Option<SizedImage> {
    measure_media("", std::slice::from_ref(image), width, max_height)
        .images
        .pop()
}

/// Draw a picture with its top-left corner at (`x`, `y`).
fn draw_picture(page: &mut PageOps, image: SizedImage, x: f64, y: f64) {
    page.ops.push(Op::Image {
        rect: Rect::new(x, y, x + image.width, y + image.height),
        picture: image.picture,
    });
}

/// How tall the heading is with the gap below it; 0 without one.
fn heading_height(extras: &HeaderExtras, page_w: f64, fonts: &Fonts) -> f64 {
    let (picture, lines) = extras.measured(page_w, fonts);
    let picture = picture.map_or(0.0, |image| image.height + HEADING_GAP);
    let text = match lines.len() {
        0 => 0.0,
        count => count as f64 * HEADING_LINE_HEIGHT + HEADING_GAP,
    };
    picture + text
}

/// Draw the heading, its picture first, from `top_y` down, centered; returns
/// the y below it, which is `top_y` without a heading.
pub fn draw_heading(
    page: &mut PageOps,
    top_y: f64,
    page_w: f64,
    extras: &HeaderExtras,
    fonts: &Fonts,
) -> f64 {
    let (picture, lines) = extras.measured(page_w, fonts);
    let mut y = top_y;
    if let Some(image) = picture {
        let height = image.height;
        let x = (page_w - image.width) / 2.0;
        draw_picture(page, image, x, y);
        y += height + HEADING_GAP;
    }
    if lines.is_empty() {
        return y;
    }
    let font = (HEADING_SIZE, HEADING_LINE_HEIGHT);
    draw_centered_lines(page, &lines, y + HEADING_SIZE, page_w, font, fonts);
    y += lines.len() as f64 * HEADING_LINE_HEIGHT;
    y + HEADING_GAP
}

/// The underlined line a student writes a name or ID on, with its value
/// printed on it when there is one (a personalized sheet).
pub(super) fn draw_field_box(page: &mut PageOps, rect: Rect, value: &str, fonts: &Fonts) {
    let Rect { x0, y0, x1, y1 } = rect;
    let center_x = (x0 + x1) / 2.0;
    let underline_y = y0 + (y1 - y0) * 0.63;
    page.line(
        x0 + 14.0,
        underline_y,
        x1 - 14.0,
        underline_y,
        COLOR_BLACK,
        0.55,
    );
    if !value.is_empty() {
        draw_centered_text(
            page,
            value,
            center_x,
            underline_y - 6.0,
            13.0,
            false,
            fonts,
            COLOR_BLACK,
        );
    }
}

/// Draw the Name line and, below it, the ID line in a top corner of the page,
/// inside the margins a printer keeps clear. `id` is left out for a header
/// without a student ID. Each is a label and the value printed on its line.
/// Returns the two field boxes.
pub(super) fn draw_corner_fields(
    page: &mut PageOps,
    position: NamePosition,
    page_w: f64,
    name: (&str, &str),
    id: Option<(&str, &str)>,
    fonts: &Fonts,
) -> (Rect, Option<Rect>) {
    let label_w = [Some(name), id]
        .into_iter()
        .flatten()
        .map(|(label, _)| fonts.width(label, 11.0, false))
        .fold(0.0, f64::max)
        + 1.0;
    // Long labels or a narrow page shorten the line instead of running off.
    let field_w = CORNER_FIELD_WIDTH.min(page_w - 2.0 * PRINT_SAFE_MARGIN - label_w);
    let x0 = match position {
        NamePosition::Right => page_w - PRINT_SAFE_MARGIN - field_w,
        _ => PRINT_SAFE_MARGIN + label_w,
    };
    let mut top = PRINT_SAFE_MARGIN;
    let mut field = |(label, value): (&str, &str)| {
        let rect = Rect::new(x0, top, x0 + field_w, top + FIELD_HEIGHT);
        page.text(
            x0 - label_w,
            top + FIELD_HEIGHT * 0.68,
            label,
            11.0,
            FontKind::Regular,
            COLOR_FIELD_LABEL,
        );
        draw_field_box(page, rect, value, fonts);
        top += FIELD_HEIGHT + CORNER_FIELD_GAP;
        rect
    };
    let name_box = field(name);
    (name_box, id.map(field))
}

/// Draw the instructions and the picture by them from `top_y` (the first
/// line's baseline) and return where questions may start.
pub fn draw_instructions(
    page: &mut PageOps,
    top_y: f64,
    page_w: f64,
    instructions: Option<&str>,
    picture: Option<&(LoadedImage, Place)>,
    fonts: &Fonts,
) -> f64 {
    let text = instructions.unwrap_or("").trim();
    let (x0, x1) = (CONTENT_SIDE_MARGIN, page_w - CONTENT_SIDE_MARGIN);
    let width = x1 - x0;
    let Some((image, place)) = picture else {
        return draw_instruction_text(page, top_y, x0, x1, text, fonts);
    };
    let max_height = max_image_height(LETTER_H);
    let Some(mut picture) = sized(image, width, max_height) else {
        return draw_instruction_text(page, top_y, x0, x1, text, fonts);
    };
    // `top_y` is a baseline; a picture starts level with the tops of letters.
    let letters_above = 9.0;
    let top = top_y - letters_above;
    let centered = x0 + (width - picture.width) / 2.0;
    if text.is_empty() {
        let height = picture.height;
        draw_picture(page, picture, centered, top);
        return top + height + PICTURE_GAP;
    }
    match place {
        Place::Above => {
            let height = picture.height;
            draw_picture(page, picture, centered, top);
            let below = top + height + PICTURE_GAP + letters_above;
            draw_instruction_text(page, below, x0, x1, text, fonts)
        }
        Place::Below => {
            let below = draw_instruction_text(page, top_y, x0, x1, text, fonts) - letters_above;
            let height = picture.height;
            draw_picture(page, picture, centered, below);
            below + height + PICTURE_GAP
        }
        Place::Left | Place::Right => {
            let most = width * MOST_BESIDE;
            if picture.width > most {
                picture.height *= most / picture.width;
                picture.width = most;
            }
            let (picture_w, picture_h) = (picture.width, picture.height);
            let (picture_x, text_x0, text_x1) = if *place == Place::Left {
                (x0, x0 + picture_w + PICTURE_GAP, x1)
            } else {
                (x1 - picture_w, x0, x1 - picture_w - PICTURE_GAP)
            };
            draw_picture(page, picture, picture_x, top);
            let below = draw_instruction_text(page, top_y, text_x0, text_x1, text, fonts);
            below.max(top + picture_h + PICTURE_GAP)
        }
    }
}

/// Draw "Instructions: ..." between `content_x0` and `content_x1`; returns
/// the y below it, or `top_y` when there is no text.
fn draw_instruction_text(
    page: &mut PageOps,
    top_y: f64,
    content_x0: f64,
    content_x1: f64,
    text: &str,
    fonts: &Fonts,
) -> f64 {
    if text.is_empty() {
        return top_y;
    }
    let label = "Instructions:";
    let size = 10.5;
    let line_height = size * 1.25;
    let (prefix_width, first_line, remainder) =
        instruction_wrap(text, label, content_x1 - content_x0, size, fonts);

    let mut y = top_y;
    page.text(content_x0, y, label, size, FontKind::Bold, COLOR_BLACK);
    if !first_line.is_empty() {
        page.text(
            content_x0 + prefix_width + 2.0,
            y,
            &first_line,
            size,
            FontKind::Regular,
            COLOR_BLACK,
        );
    }
    y += line_height;
    for line in remainder {
        page.text(content_x0, y, &line, size, FontKind::Regular, COLOR_BLACK);
        y += line_height;
    }
    y + 4.0
}

/// Page 1's top: the heading, the title, the subtitle, the date and time limit, the Name
/// and Student ID lines and the instructions. `details` is the line of the
/// date and time limit, empty for none. `first` can move the Name and ID lines
/// to a corner and center the rest on a cover page. Returns where questions
/// would start on page 1 and where each field is.
#[allow(clippy::too_many_arguments)]
pub fn build_info_section(
    page: &mut PageOps,
    name: &str,
    student_id: &str,
    (page_w, page_h): (f64, f64),
    title: &str,
    details: &str,
    instructions: Option<&str>,
    extras: &HeaderExtras,
    first: FirstPage,
    fonts: &Fonts,
) -> (f64, Fields) {
    // The centered parts are drawn apart from the corner fields, because a
    // cover page moves them and leaves the corner where it is.
    let mut block = PageOps::default();
    let corner = (!first.name_position.is_default()).then(|| {
        draw_corner_fields(
            page,
            first.name_position,
            page_w,
            ("Name", name),
            Some(("Student ID", student_id)),
            fonts,
        )
    });
    // The y the corner fields reach, with the room kept below them.
    let corner_bottom = corner.and_then(|(_, id)| id).map_or(0.0, |id| id.y1) + CORNER_CLEARANCE;

    let content_x0 = CONTENT_SIDE_MARGIN;
    let content_x1 = page_w - CONTENT_SIDE_MARGIN;

    let mut lines: Vec<&str> = title
        .trim()
        .split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        lines = vec!["Quiz"];
    }
    let title_line = lines[0];
    let more_title_lines = &lines[1..];

    let center_x = page_w / 2.0;
    let title_size = fit_font_size(title_line, page_w * 0.82, 16.0, 14.0, true, fonts);

    let (mut left, mut top, mut right, mut bottom) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let mut include = |text: &str, baseline_y: f64, fontsize: f64, bold: bool| {
        let line_w = fonts.width(text, fontsize, bold);
        left = left.min(center_x - line_w / 2.0);
        right = right.max(center_x + line_w / 2.0);
        top = top.min(baseline_y - fontsize);
        bottom = bottom.max(baseline_y + fontsize * 0.3);
    };

    // The heading takes the empty room above the title, ending right over it;
    // a taller one moves the title down. It never reaches into corner fields.
    let heading = heading_height(extras, page_w, fonts);
    let heading_top = PRINT_SAFE_MARGIN.max(corner_bottom).max(116.0 - heading);
    draw_heading(&mut block, heading_top, page_w, extras, fonts);
    let header_top_y = 116.0_f64.max(heading_top + heading);
    let mut cursor_y = header_top_y + title_size;
    draw_centered_text(
        &mut block,
        title_line,
        center_x,
        cursor_y,
        title_size,
        true,
        fonts,
        COLOR_BLACK,
    );
    include(title_line, cursor_y, title_size, true);
    cursor_y += title_size * 1.45;

    for line in more_title_lines {
        let size = fit_font_size(line, page_w * 0.76, 13.0, 9.0, false, fonts);
        draw_centered_text(
            &mut block,
            line,
            center_x,
            cursor_y,
            size,
            false,
            fonts,
            COLOR_BLACK,
        );
        include(line, cursor_y, size, false);
        cursor_y += size * 1.32;
    }

    // The subtitle is not part of the title's click area: it has its own field.
    let below_title = subtitle_lines(extras, page_w, SUBTITLE_SIZE, fonts);
    let font = (SUBTITLE_SIZE, SUBTITLE_SIZE * SUBTITLE_SPACING);
    cursor_y = draw_centered_lines(&mut block, &below_title, cursor_y, page_w, font, fonts);

    if !details.is_empty() {
        let size = fit_font_size(details, page_w * 0.76, DETAILS_SIZE, 9.0, false, fonts);
        draw_centered_text(
            &mut block,
            details,
            center_x,
            cursor_y,
            size,
            false,
            fonts,
            COLOR_BLACK,
        );
        cursor_y += size * 1.32;
    }

    let picture = extras.instructions_image.as_ref();
    let row_y = cursor_y;
    let (name_box, sid_box, below) = match corner {
        // No lines under the title: the instructions move up to their place.
        Some((name_box, sid_box)) => (name_box, sid_box, row_y + 8.0),
        None => {
            let label_w = fonts.width("Student ID", 11.0, false) + 1.0;
            let (name_field_w, sid_field_w, field_h, field_stack_gap) = (240.0, 240.0, 34.0, 16.0);
            let row_w = label_w + f64::max(name_field_w, sid_field_w);
            let start_x = (page_w - row_w) / 2.0;

            let name_box_x0 = start_x + label_w;
            let name_box = Rect::new(
                name_box_x0,
                row_y,
                name_box_x0 + name_field_w,
                row_y + field_h,
            );
            let sid_row_y = row_y + field_h + field_stack_gap;
            let sid_box = Rect::new(
                name_box_x0,
                sid_row_y,
                name_box_x0 + sid_field_w,
                sid_row_y + field_h,
            );

            let label_baseline_offset = field_h * 0.68;
            block.text(
                start_x,
                row_y + label_baseline_offset,
                "Name",
                11.0,
                FontKind::Regular,
                COLOR_FIELD_LABEL,
            );
            block.text(
                start_x,
                sid_row_y + label_baseline_offset,
                "Student ID",
                11.0,
                FontKind::Regular,
                COLOR_FIELD_LABEL,
            );
            draw_field_box(&mut block, name_box, name, fonts);
            draw_field_box(&mut block, sid_box, student_id, fonts);
            (name_box, Some(sid_box), sid_box.y1 + 22.0)
        }
    };

    let q_start_y = draw_instructions(&mut block, below, page_w, instructions, picture, fonts);

    let title_box = Rect::new(
        content_x0.max(left - 6.0),
        PAGE_EDGE_MARGIN.max(top - 3.0),
        content_x1.min(right + 6.0),
        (row_y - 4.0).min(bottom + 3.0),
    );

    // A cover page puts the middle of the block on the middle of the page. A
    // block too tall for that would have to move up, so it stays where it is.
    let mut down = 0.0;
    let mut header_top = 0.0;
    if first.cover_page
        && let Some((block_top, block_bottom)) = block.vertical_bounds()
    {
        down = ((page_h - block_top - block_bottom) / 2.0).max(0.0);
        // Without corner fields the header's click area is the block alone.
        if corner.is_none() {
            header_top = block_top + down;
        }
    }
    block.move_down(down);
    page.ops.append(&mut block.ops);
    // Corner fields stay; the lines under the title moved with the block.
    let (name_box, sid_box) = match corner {
        Some(_) => (name_box, sid_box),
        None => (
            name_box.moved_down(down),
            sid_box.map(|rect| rect.moved_down(down)),
        ),
    };
    let q_start_y = q_start_y + down;
    (
        q_start_y,
        Fields {
            header: Rect::new(0.0, header_top, page_w, q_start_y),
            title: Some(title_box.moved_down(down)),
            student_name: name_box,
            student_id: sid_box,
        },
    )
}

/// The small running title at the top of pages after the first; returns where
/// questions start.
pub fn draw_continued_page_header(
    page: &mut PageOps,
    page_w: f64,
    header_text: &str,
    fonts: &Fonts,
) -> f64 {
    let content_x0 = CONTENT_SIDE_MARGIN;
    let content_x1 = page_w - CONTENT_SIDE_MARGIN;
    let text = if header_text.trim().is_empty() {
        "Quiz"
    } else {
        header_text.trim()
    };
    let size = fit_font_size(text, content_x1 - content_x0, 10.5, 9.0, false, fonts);
    let baseline_y = PRINT_SAFE_MARGIN + size;
    draw_centered_text(
        page,
        text,
        page_w / 2.0,
        baseline_y,
        size,
        false,
        fonts,
        COLOR_BLACK,
    );
    let underline_y = baseline_y + 4.0_f64.max(size * 0.45);
    page.line(
        content_x0,
        underline_y,
        content_x1,
        underline_y,
        COLOR_BLACK,
        BOX_LINE,
    );
    underline_y + 24.0
}
