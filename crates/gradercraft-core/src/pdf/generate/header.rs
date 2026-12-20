//! The top of page 1 and of every later page: the standard header,
//! the instructions and the line that continues the header.
//!
//! A style's own header is `style.rs` and its built header `built_header.rs`.
//! Not supported yet: a QR code.

use super::canvas::{PageOps, Rect};
use super::constants::*;
use super::fonts::{FontKind, Fonts};
use super::layout::Fields;
use super::questions::{draw_centered_text, fit_font_size, instruction_wrap};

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

/// Draw "Instructions: ..." from `top_y` and return where questions may start.
pub fn draw_instructions(
    page: &mut PageOps,
    top_y: f64,
    page_w: f64,
    instructions: Option<&str>,
    fonts: &Fonts,
) -> f64 {
    let text = instructions.unwrap_or("").trim();
    if text.is_empty() {
        return top_y;
    }
    let content_x0 = CONTENT_SIDE_MARGIN;
    let content_x1 = page_w - CONTENT_SIDE_MARGIN;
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

/// Page 1's top: the title, the Name and Student ID lines and the
/// instructions. Returns where questions start and where each field is.
pub fn build_info_section(
    page: &mut PageOps,
    name: &str,
    student_id: &str,
    page_w: f64,
    title: &str,
    instructions: Option<&str>,
    fonts: &Fonts,
) -> (f64, Fields) {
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
    let subtitle_lines = &lines[1..];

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

    let header_top_y = 116.0;
    let mut cursor_y = header_top_y + title_size;
    draw_centered_text(
        page,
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

    for line in subtitle_lines {
        let size = fit_font_size(line, page_w * 0.76, 13.0, 9.0, false, fonts);
        draw_centered_text(
            page,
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

    let row_y = cursor_y;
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
    page.text(
        start_x,
        row_y + label_baseline_offset,
        "Name",
        11.0,
        FontKind::Regular,
        COLOR_FIELD_LABEL,
    );
    page.text(
        start_x,
        sid_row_y + label_baseline_offset,
        "Student ID",
        11.0,
        FontKind::Regular,
        COLOR_FIELD_LABEL,
    );
    draw_field_box(page, name_box, name, fonts);
    draw_field_box(page, sid_box, student_id, fonts);

    let q_start_y = draw_instructions(page, sid_box.y1 + 22.0, page_w, instructions, fonts);

    let title_box = Rect::new(
        content_x0.max(left - 6.0),
        PAGE_EDGE_MARGIN.max(top - 3.0),
        content_x1.min(right + 6.0),
        (row_y - 4.0).min(bottom + 3.0),
    );
    (
        q_start_y,
        Fields {
            header: Rect::new(0.0, 0.0, page_w, q_start_y),
            title: Some(title_box),
            student_name: name_box,
            student_id: Some(sid_box),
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
