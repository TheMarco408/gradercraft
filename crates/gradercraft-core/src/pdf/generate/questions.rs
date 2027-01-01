//! Measuring and drawing questions.
//!
//! A question is measured first (its wrapped text, printed media, smallest
//! box), questions are fitted on a page by their smallest heights, and the
//! spare height is shared among those that may grow.

use crate::qa::Space;

use super::GenerateError;
use super::answer_boxes::{
    AnswerBoxStyle, HINT_HEIGHT, LINE_SPACING, draw_answer_space, draw_border, part_label,
    question_label,
};
use super::canvas::{Op, PageOps, Rect};
use super::constants::*;
use super::fonts::{FontKind, Fonts};
use super::input::{ChoiceInput, PartInput, QuestionInput};
use super::layout::{DrawnPart, DrawnQuestion};
use super::media::{PrintedMedia, draw_media, max_image_height, measure_media};
use super::rich_text::{Line, Run, color_named, has_markup, parse_rich, wrap_runs};

pub const QUESTION_FONTSIZE: f64 = 11.0;
pub const SUBQUESTION_FONTSIZE: f64 = 9.0;
pub const CHOICE_ROW_GAP: f64 = 4.0;
pub const CHOICE_LEFT_INSET: f64 = 20.0;
pub const PAGE_NUMBER_FONTSIZE: f64 = 11.0;
pub const QUESTION_LINE_HEIGHT: f64 = 14.0;
pub const SUBQUESTION_LINE_HEIGHT: f64 = 11.0;
pub const SUBQUESTION_HEADER_HEIGHT: f64 = 18.0;
/// Writing space under a question's or part's text, at the least.
pub const QUESTION_MIN_ANSWER_HEIGHT: f64 = MIN_QUESTION_BOX_HEIGHT - QUESTION_HEADER_HEIGHT;
pub const SUBQUESTION_MIN_ANSWER_HEIGHT: f64 = SUBQUESTION_MIN_HEIGHT - SUBQUESTION_HEADER_HEIGHT;

// Text helpers.

/// The size at which `text` fits `target_width`, but not below `min_size`.
pub fn fit_font_size(
    text: &str,
    target_width: f64,
    base_size: f64,
    min_size: f64,
    bold: bool,
    fonts: &Fonts,
) -> f64 {
    if text.is_empty() {
        return base_size;
    }
    let width = fonts.width(text, base_size, bold);
    if width <= target_width {
        return base_size;
    }
    let scaled = base_size * (target_width / width.max(1.0));
    min_size.max(scaled)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_centered_text(
    page: &mut PageOps,
    text: &str,
    center_x: f64,
    baseline_y: f64,
    fontsize: f64,
    bold: bool,
    fonts: &Fonts,
    color: Color,
) {
    let width = fonts.width(text, fontsize, bold);
    let font = if bold {
        FontKind::Bold
    } else {
        FontKind::Regular
    };
    page.text(
        center_x - width / 2.0,
        baseline_y,
        text,
        fontsize,
        font,
        color,
    );
}

/// Greedy word wrap of plain text.
pub fn wrap_text(text: &str, max_width: f64, fontsize: f64, fonts: &Fonts) -> Vec<String> {
    let mut words = text.split_whitespace();
    let Some(first) = words.next() else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    let mut current = first.to_string();
    for word in words {
        let candidate = format!("{current} {word}");
        if fonts.width(&candidate, fontsize, false) <= max_width {
            current = candidate;
            continue;
        }
        lines.push(std::mem::replace(&mut current, word.to_string()));
    }
    lines.push(current);
    lines
}

/// `text` on one line no wider than `max_width`, ending in "..." when cut.
pub fn truncate_text_to_width(
    text: &str,
    max_width: f64,
    fontsize: f64,
    bold: bool,
    fonts: &Fonts,
) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return String::new();
    }
    if fonts.width(&clean, fontsize, bold) <= max_width {
        return clean;
    }
    let mut out = String::new();
    for word in clean.split(' ') {
        let candidate = if out.is_empty() {
            word.to_string()
        } else {
            format!("{out} {word}")
        };
        if fonts.width(&format!("{candidate}..."), fontsize, bold) <= max_width {
            out = candidate;
            continue;
        }
        break;
    }
    if !out.is_empty() {
        return out + "...";
    }
    let mut chars = String::new();
    for ch in clean.chars() {
        let mut candidate = chars.clone();
        candidate.push(ch);
        if fonts.width(&format!("{candidate}..."), fontsize, bold) <= max_width {
            chars = candidate;
            continue;
        }
        break;
    }
    if chars.is_empty() {
        String::new()
    } else {
        chars + "..."
    }
}

/// Draw one line of runs from `x`; return its width.
pub fn draw_runs(
    page: &mut PageOps,
    line: &[Run],
    mut x: f64,
    baseline: f64,
    fontsize: f64,
    fonts: &Fonts,
    color: Color,
) -> f64 {
    let start = x;
    for run in line {
        let width = fonts.width(&run.text, fontsize, run.bold);
        let run_color = run.color.as_deref().and_then(color_named).unwrap_or(color);
        page.ops.push(Op::Text {
            x,
            y: baseline,
            text: run.text.clone(),
            size: fontsize,
            font: if run.bold {
                FontKind::Bold
            } else {
                FontKind::Regular
            },
            color: run_color,
            slant: run.italic,
        });
        if run.underline && !run.text.trim().is_empty() {
            let y = baseline + 1.0_f64.max(fontsize * 0.12);
            page.line(x, y, x + width, y, run_color, 0.4_f64.max(fontsize * 0.055));
        }
        x += width;
    }
    x - start
}

fn choice_row_height(fontsize: f64) -> f64 {
    16.0_f64.max(fontsize + 6.0)
}

fn choice_block_height(choice_count: usize, fontsize: f64) -> f64 {
    if choice_count == 0 {
        return 0.0;
    }
    choice_row_height(fontsize) * choice_count as f64
        + CHOICE_ROW_GAP * choice_count.saturating_sub(1) as f64
}

fn draw_choice_rows(
    page: &mut PageOps,
    area: Rect,
    choices: &[ChoiceInput],
    fontsize: f64,
    fonts: &Fonts,
    color: Color,
    context: &str,
) -> Result<(), GenerateError> {
    if choices.is_empty() {
        return Ok(());
    }
    let row_height = choice_row_height(fontsize);
    let block_height = choice_block_height(choices.len(), fontsize);
    let available = area.height();
    if block_height > available + 1e-6 {
        return Err(GenerateError::Invalid(format!(
            "{context} does not fit on the page; reduce the number of answer choices"
        )));
    }
    let start_y = area.y0 + 2.0_f64.max((available - block_height) / 2.0);
    let label_x = area.x0 + CHOICE_LEFT_INSET;
    for (i, choice) in choices.iter().enumerate() {
        let row_top = start_y + i as f64 * (row_height + CHOICE_ROW_GAP);
        let row_center_y = row_top + row_height / 2.0;
        let label_text = format!("{})", choice.label);
        let label_width = fonts.width(&label_text, fontsize, false);
        let text_x = label_x + label_width + 6.0;
        let option_text = truncate_text_to_width(
            &choice.text,
            20.0_f64.max(area.x1 - text_x - 2.0),
            fontsize,
            false,
            fonts,
        );
        let baseline_y = row_center_y + fontsize * 0.35;
        page.text(
            label_x,
            baseline_y,
            &label_text,
            fontsize,
            FontKind::Regular,
            color,
        );
        if !option_text.is_empty() {
            page.text(
                text_x,
                baseline_y,
                &option_text,
                fontsize,
                FontKind::Regular,
                color,
            );
        }
    }
    Ok(())
}

/// "Instructions: ..." wrapped: the label's width, the first line's words and
/// the following lines.
pub fn instruction_wrap(
    text: &str,
    label: &str,
    max_width: f64,
    fontsize: f64,
    fonts: &Fonts,
) -> (f64, String, Vec<String>) {
    let prefix_width = fonts.width(&format!("{label} "), fontsize, true);
    let first_width = 24.0_f64.max(max_width - prefix_width);
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return (prefix_width, String::new(), Vec::new());
    }
    let mut first_line = String::new();
    let mut consumed = 0;
    for (i, word) in words.iter().enumerate() {
        let candidate = if first_line.is_empty() {
            (*word).to_string()
        } else {
            format!("{first_line} {word}")
        };
        if fonts.width(&candidate, fontsize, false) <= first_width {
            first_line = candidate;
            consumed = i + 1;
            continue;
        }
        if first_line.is_empty() {
            first_line = (*word).to_string();
            consumed = 1;
        }
        break;
    }
    let remaining = words[consumed..].join(" ");
    let wrapped = wrap_text(&remaining, max_width, fontsize, fonts);
    (prefix_width, first_line, wrapped)
}

pub fn draw_page_number(
    page: &mut PageOps,
    page_number: usize,
    page_w: f64,
    page_h: f64,
    fonts: &Fonts,
) {
    let baseline_y = page_h - PRINT_SAFE_MARGIN - PAGE_NUMBER_FONTSIZE * 0.35;
    draw_centered_text(
        page,
        &page_number.to_string(),
        page_w / 2.0,
        baseline_y,
        PAGE_NUMBER_FONTSIZE,
        true,
        fonts,
        COLOR_BLACK,
    );
}

/// A question's number as printed: its id without a leading "q".
pub fn display_question_id(qid: &str) -> &str {
    let clean = qid.trim();
    if clean.to_lowercase().starts_with('q') && clean.chars().count() > 1 {
        &clean[clean.chars().next().map_or(0, char::len_utf8)..]
    } else {
        clean
    }
}

// Measuring.

/// A question's or part's text lines and printed material, and the height of
/// everything above its writing space.
#[derive(Debug, Clone)]
pub struct Measured {
    pub lines: Vec<Line>,
    pub media: PrintedMedia,
    pub header: f64,
}

/// The prompt wrapped to `max_width`; a word too long for a line is cut.
/// Formatted text wraps by runs; text without markup keeps the
/// plain wrapping.
pub(super) fn prompt_lines(
    prompt: &str,
    max_width: f64,
    fontsize: f64,
    fonts: &Fonts,
) -> Vec<Line> {
    if has_markup(prompt) {
        return wrap_runs(&parse_rich(prompt), max_width, fontsize, fonts);
    }
    wrap_text(prompt, max_width, fontsize, fonts)
        .into_iter()
        .map(|line| {
            let text = if fonts.width(&line, fontsize, false) <= max_width {
                line
            } else {
                truncate_text_to_width(&line, max_width, fontsize, false, fonts)
            };
            vec![Run::plain(text)]
        })
        .collect()
}

/// Adds "Select all that apply." as a line of its own under a question's
/// text, or in its place when there is no text.
fn add_select_all(lines: &mut Vec<Line>) {
    let blank = |line: &Line| line.iter().all(|run| run.text.trim().is_empty());
    if lines.iter().all(blank) {
        lines.clear();
    }
    lines.push(vec![Run {
        text: "Select all that apply.".to_string(),
        italic: true,
        ..Run::default()
    }]);
}

pub fn measure_question(
    question: &QuestionInput,
    x0: f64,
    x1: f64,
    fonts: &Fonts,
    boxes: &AnswerBoxStyle,
    page_h: f64,
) -> (Measured, Vec<Measured>) {
    let image_cap = max_image_height(page_h);
    let prefix = question_label(
        display_question_id(&question.id),
        question.points,
        boxes.label,
    );
    let prefix_w = fonts.width(&prefix, QUESTION_FONTSIZE, true);
    let mut lines = prompt_lines(
        &question.prompt,
        24.0_f64.max((x1 - x0) - (prefix_w + 22.0)),
        QUESTION_FONTSIZE,
        fonts,
    );
    if question.select_all {
        add_select_all(&mut lines);
    }
    let media = measure_media(
        &question.media.code,
        &question.media.images,
        (x1 - x0) - 16.0,
        image_cap,
    );
    let header = QUESTION_HEADER_HEIGHT
        + lines.len().saturating_sub(1) as f64 * QUESTION_LINE_HEIGHT
        + media.height();
    let measured = Measured {
        lines,
        media,
        header,
    };

    let (sub_x0, sub_x1) = (x0 + 8.0, x1 - 8.0);
    let sub_header_x = sub_x0 + CHOICE_LEFT_INSET;
    let parts = question
        .subquestions
        .iter()
        .map(|sub| {
            let prefix = part_label(&sub.label, sub.points, boxes.label);
            let prefix_w = fonts.width(&prefix, SUBQUESTION_FONTSIZE, false);
            let mut lines = prompt_lines(
                &sub.prompt,
                20.0_f64.max(sub_x1 - sub_header_x - prefix_w - 6.0),
                SUBQUESTION_FONTSIZE,
                fonts,
            );
            if sub.select_all {
                add_select_all(&mut lines);
            }
            let media = measure_media(
                &sub.media.code,
                &sub.media.images,
                sub_x1 - sub_header_x - 2.0,
                image_cap,
            );
            let header = SUBQUESTION_HEADER_HEIGHT
                + lines.len().saturating_sub(1) as f64 * SUBQUESTION_LINE_HEIGHT
                + media.height();
            Measured {
                lines,
                media,
                header,
            }
        })
        .collect();
    (measured, parts)
}

fn space_lines(space: Option<Space>) -> Option<u32> {
    match space {
        Some(Space::Lines(lines)) => Some(lines),
        _ => None,
    }
}

fn rest_of_page(question: &QuestionInput) -> bool {
    question.space == Some(Space::RestOfPage)
}

/// The height of `lines` ruled lines, plus room for an answer hint above them.
fn writing_height(lines: u32, hint: bool) -> f64 {
    f64::from(lines) * LINE_SPACING + if hint { HINT_HEIGHT } else { 0.0 }
}

/// A question box whose writing space is exactly `lines` lines.
fn sized_question_height(question: &QuestionInput, header: f64, lines: u32) -> f64 {
    let hint = !question.answer_hint.trim().is_empty();
    header + 2.0 + QUESTION_INNER_PADDING + writing_height(lines, hint)
}

/// A part whose writing space is exactly `lines` lines.
fn sized_subquestion_height(header: f64, lines: u32) -> f64 {
    header + 4.0 + writing_height(lines, false)
}

fn question_min_height(question: &QuestionInput, measured: &Measured, parts: &[Measured]) -> f64 {
    let header = measured.header;
    if !question.choices.is_empty() && question.subquestions.is_empty() {
        return MIN_QUESTION_BOX_HEIGHT.max(
            header
                + 2.0 * QUESTION_INNER_PADDING
                + choice_block_height(question.choices.len(), QUESTION_FONTSIZE),
        );
    }
    if question.subquestions.is_empty() {
        if let Some(lines) = space_lines(question.space) {
            return sized_question_height(question, header, lines);
        }
        return MIN_QUESTION_BOX_HEIGHT.max(header + QUESTION_MIN_ANSWER_HEIGHT);
    }
    let sub_block: f64 = question
        .subquestions
        .iter()
        .zip(parts)
        .map(|(sub, part)| subquestion_min_height(sub, part))
        .sum::<f64>()
        + question.subquestions.len().saturating_sub(1) as f64 * SUBQUESTION_GAP;
    MIN_QUESTION_BOX_HEIGHT.max(header + 2.0 * QUESTION_INNER_PADDING + sub_block)
}

fn subquestion_min_height(sub: &PartInput, measured: &Measured) -> f64 {
    if let (Some(lines), true) = (sub.space, sub.choices.is_empty()) {
        return sized_subquestion_height(measured.header, lines);
    }
    if sub.choices.is_empty() {
        return SUBQUESTION_MIN_HEIGHT.max(measured.header + SUBQUESTION_MIN_ANSWER_HEIGHT);
    }
    SUBQUESTION_MIN_HEIGHT
        .max(measured.header + 4.0 + choice_block_height(sub.choices.len(), SUBQUESTION_FONTSIZE))
}

fn question_can_expand(question: &QuestionInput) -> bool {
    if !question.choices.is_empty() || space_lines(question.space).is_some() {
        return false;
    }
    // Parts that all have their size (or choices) take no extra; questions
    // without sized parts expand as they always did.
    if question.subquestions.iter().any(|p| p.space.is_some()) {
        return question.subquestions.iter().any(subquestion_can_expand);
    }
    true
}

fn subquestion_can_expand(sub: &PartInput) -> bool {
    sub.choices.is_empty() && sub.space.is_none()
}

fn question_prompt_rect(x0: f64, y0: f64, x1: f64, y1: f64, header: f64) -> Rect {
    let prompt_top = y0 + 3.0;
    let mut prompt_bottom = (y1 - 2.0).min(y0 + header + 4.0);
    if prompt_bottom <= prompt_top {
        prompt_bottom = y1.min(prompt_top + 1.0);
    }
    Rect::new(x0 + 6.0, prompt_top, x1 - 6.0, prompt_bottom)
}

fn question_answer_rect(x0: f64, y0: f64, x1: f64, y1: f64, header: f64) -> Option<Rect> {
    let answer_top = y1.min(y0 + header + 2.0);
    let answer_bottom = y1 - QUESTION_INNER_PADDING;
    if answer_bottom <= answer_top {
        return None;
    }
    Some(Rect::new(x0 + 8.0, answer_top, x1 - 8.0, answer_bottom))
}

fn subquestion_prompt_rect(x0: f64, sub_y0: f64, x1: f64, sub_y1: f64, header: f64) -> Rect {
    let prompt_top = sub_y0 + 2.0;
    let mut prompt_bottom = (sub_y1 - 1.0).min(sub_y0 + header);
    if prompt_bottom <= prompt_top {
        prompt_bottom = sub_y1.min(prompt_top + 1.0);
    }
    Rect::new(x0 + 10.0, prompt_top, x1 - 10.0, prompt_bottom)
}

fn subquestion_answer_rect(
    x0: f64,
    sub_y0: f64,
    x1: f64,
    sub_y1: f64,
    header: f64,
) -> Option<Rect> {
    let answer_top = sub_y1.min(sub_y0 + header);
    let answer_bottom = sub_y1 - 4.0;
    if answer_bottom <= answer_top {
        return None;
    }
    Some(Rect::new(x0 + 10.0, answer_top, x1 - 10.0, answer_bottom))
}

fn draw_answer_hint(page: &mut PageOps, answer: Rect, hint: &str, fonts: &Fonts) {
    let text = hint.trim();
    if text.is_empty() {
        return;
    }
    let fontsize = 9.0;
    let trimmed = truncate_text_to_width(
        text,
        20.0_f64.max(answer.x1 - answer.x0 - 4.0),
        fontsize,
        false,
        fonts,
    );
    if trimmed.is_empty() {
        return;
    }
    page.text(
        answer.x0,
        answer.y0 + fontsize,
        &trimmed,
        fontsize,
        FontKind::Regular,
        COLOR_FIELD_LABEL,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_prompt(
    page: &mut PageOps,
    lines: &[Line],
    x: f64,
    baseline: f64,
    line_height: f64,
    fontsize: f64,
    color: Color,
    fonts: &Fonts,
) {
    for (index, line) in lines.iter().enumerate() {
        draw_runs(
            page,
            line,
            x,
            baseline + index as f64 * line_height,
            fontsize,
            fonts,
            color,
        );
    }
}

/// Draw one question in the box `x0, y0, x1, y1`; returns its parts as drawn.
///
/// The question's text wraps under itself; its code and images follow, then
/// its choices, parts or writing space. A part with code or images gets a
/// `region_rect`: the part of its box students write in.
#[allow(clippy::too_many_arguments)]
fn draw_question_box(
    page: &mut PageOps,
    rect: Rect,
    question: &QuestionInput,
    measured: &Measured,
    parts: &[Measured],
    fonts: &Fonts,
    boxes: &AnswerBoxStyle,
) -> Result<Vec<DrawnPart>, GenerateError> {
    let Rect { x0, y0, x1, y1 } = rect;
    let qid = &question.id;
    if boxes.border {
        draw_border(page, rect, BOX_LINE);
    }
    let header_prefix = question_label(display_question_id(qid), question.points, boxes.label);
    let header_y = y0 + 16.0;
    page.text(
        x0 + 8.0,
        header_y,
        &header_prefix,
        QUESTION_FONTSIZE,
        FontKind::Bold,
        COLOR_QUESTION_TEXT,
    );
    let prefix_w = fonts.width(&header_prefix, QUESTION_FONTSIZE, true);
    draw_prompt(
        page,
        &measured.lines,
        x0 + 8.0 + prefix_w + 6.0,
        header_y,
        QUESTION_LINE_HEIGHT,
        QUESTION_FONTSIZE,
        COLOR_QUESTION_TEXT,
        fonts,
    );
    if !measured.media.is_empty() {
        draw_media(
            page,
            &measured.media,
            x0 + 8.0,
            y0 + measured.header - measured.media.height(),
            (x1 - x0) - 16.0,
        );
    }
    let header = measured.header;

    if question.subquestions.is_empty() {
        let answer = question_answer_rect(x0, y0, x1, y1, header);
        if !question.choices.is_empty() {
            let answer = answer.ok_or_else(|| {
                GenerateError::Invalid(format!("Question '{qid}' does not fit on the page"))
            })?;
            draw_choice_rows(
                page,
                answer,
                &question.choices,
                QUESTION_FONTSIZE,
                fonts,
                COLOR_QUESTION_TEXT,
                &format!("Question '{qid}'"),
            )?;
        } else if let Some(answer) = answer {
            let hint = !question.answer_hint.trim().is_empty();
            draw_answer_space(page, answer, boxes.space, hint);
            if !question.answer_hint.is_empty() {
                draw_answer_hint(page, answer, &question.answer_hint, fonts);
            }
        }
        return Ok(Vec::new());
    }

    let sub_area_top = y0 + header + QUESTION_INNER_PADDING;
    let sub_area_bottom = y1 - QUESTION_INNER_PADDING;
    let sub_count = question.subquestions.len();
    let available =
        sub_area_bottom - sub_area_top - sub_count.saturating_sub(1) as f64 * SUBQUESTION_GAP;
    if available <= 0.0 {
        return Ok(Vec::new());
    }
    let sub_min_heights: Vec<f64> = question
        .subquestions
        .iter()
        .zip(parts)
        .map(|(sub, part)| subquestion_min_height(sub, part))
        .collect();
    let required: f64 = sub_min_heights.iter().sum();
    let extra_total = (available - required).max(0.0);
    let expandable: Vec<usize> = question
        .subquestions
        .iter()
        .enumerate()
        .filter(|(_, sub)| subquestion_can_expand(sub))
        .map(|(i, _)| i)
        .collect();
    let extra_each = if expandable.is_empty() {
        0.0
    } else {
        extra_total / expandable.len() as f64
    };

    let mut drawn = Vec::new();
    let mut cursor_y = sub_area_top;
    for (i, sub) in question.subquestions.iter().enumerate() {
        let part = &parts[i];
        let sub_y0 = cursor_y;
        let sub_y1 = sub_y0
            + sub_min_heights[i]
            + if expandable.contains(&i) {
                extra_each
            } else {
                0.0
            };
        let sub_rect = Rect::new(x0 + 8.0, sub_y0, x1 - 8.0, sub_y1);
        let content =
            subquestion_answer_rect(sub_rect.x0, sub_y0, sub_rect.x1, sub_y1, part.header)
                .ok_or_else(|| {
                    GenerateError::Invalid(format!(
                        "Question '{qid}' subquestion '{}' does not fit on the page",
                        sub.id
                    ))
                })?;
        let sub_header_x = sub_rect.x0 + CHOICE_LEFT_INSET;
        let prefix = part_label(&sub.label, sub.points, boxes.label);
        let sub_header_y = sub_y0 + 13.0;
        page.text(
            sub_header_x,
            sub_header_y,
            &prefix,
            SUBQUESTION_FONTSIZE,
            FontKind::Regular,
            COLOR_SUBQUESTION_TEXT,
        );
        let prefix_w = fonts.width(&prefix, SUBQUESTION_FONTSIZE, false);
        draw_prompt(
            page,
            &part.lines,
            sub_header_x + prefix_w + 5.0,
            sub_header_y,
            SUBQUESTION_LINE_HEIGHT,
            SUBQUESTION_FONTSIZE,
            COLOR_SUBQUESTION_TEXT,
            fonts,
        );
        if !part.media.is_empty() {
            draw_media(
                page,
                &part.media,
                sub_header_x,
                sub_y0 + part.header - part.media.height(),
                sub_rect.x1 - sub_header_x - 2.0,
            );
        }
        let mut meta = DrawnPart {
            id: sub.id.clone(),
            label: sub.label.clone(),
            rect: sub_rect,
            prompt_rect: subquestion_prompt_rect(
                sub_header_x - 10.0,
                sub_y0,
                sub_rect.x1,
                sub_y1,
                part.header,
            ),
            points: sub.points,
            prompt: sub.prompt.clone(),
            space: sub.space.map(Space::Lines),
            // Cut out only what students write, not the code or image,
            // unless they draw on a picture: then from that picture down.
            region_rect: (!part.media.is_empty()).then(|| {
                let top = sub_y0 + part.header - part.media.height() + part.media.writing_from();
                Rect::new(sub_rect.x0, top, sub_rect.x1, sub_y1)
            }),
            answer_rect: None,
        };
        if !sub.choices.is_empty() {
            draw_choice_rows(
                page,
                content,
                &sub.choices,
                SUBQUESTION_FONTSIZE,
                fonts,
                COLOR_SUBQUESTION_TEXT,
                &format!("Question '{qid}' subquestion '{}'", sub.id),
            )?;
        } else {
            draw_answer_space(page, content, boxes.space, false);
            meta.answer_rect = Some(content);
        }
        drawn.push(meta);
        cursor_y = sub_y1 + SUBQUESTION_GAP;
    }
    Ok(drawn)
}

fn space_too_tall_message(
    question: &QuestionInput,
    measured: Option<&Measured>,
    available_height: f64,
) -> Option<String> {
    let measured = measured?;
    let label = display_question_id(&question.id);
    if let Some(lines) = space_lines(question.space) {
        let fits = ((available_height - sized_question_height(question, measured.header, 0))
            / LINE_SPACING)
            .floor() as i64;
        return Some(format!(
            "Question {label}'s answer space of {lines} lines is taller than a page; at most {} lines fit.",
            fits.max(0)
        ));
    }
    if question.subquestions.iter().any(|p| p.space.is_some()) {
        return Some(format!(
            "Question {label}'s parts have more answer space than fits on a page; make some of them smaller."
        ));
    }
    None
}

/// Draw as many questions as fit. With `allow_empty`, a page the first
/// question does not fit on is left without questions instead of refused.
/// Without `number_pages` the caller draws the footer (a built header's).
/// Returns how many were drawn and where.
#[allow(clippy::too_many_arguments)]
pub fn draw_questions_on_page(
    page: &mut PageOps,
    page_number: usize,
    questions: &[QuestionInput],
    page_w: f64,
    page_h: f64,
    start_y: f64,
    fonts: &Fonts,
    allow_empty: bool,
    boxes: &AnswerBoxStyle,
    number_pages: bool,
) -> Result<(usize, Vec<DrawnQuestion>), GenerateError> {
    let content_x0 = CONTENT_SIDE_MARGIN;
    let content_x1 = page_w - CONTENT_SIDE_MARGIN;
    let content_top = start_y;
    let footer_top = page_h - PRINT_SAFE_MARGIN - PAGE_NUMBER_FONTSIZE;
    let content_bottom = (page_h - PAGE_EDGE_MARGIN - 32.0).min(footer_top - 10.0);
    if content_bottom <= content_top {
        if number_pages {
            draw_page_number(page, page_number, page_w, page_h, fonts);
        }
        return Ok((0, Vec::new()));
    }

    let available_height = content_bottom - content_top;
    let mut max_fit = 0;
    let mut min_heights: Vec<f64> = Vec::new();
    let mut measures: Vec<(Measured, Vec<Measured>)> = Vec::new();
    for candidate in 1..=questions.len() {
        let q = &questions[candidate - 1];
        if candidate > 1 && q.new_page {
            break;
        }
        measures.push(measure_question(
            q, content_x0, content_x1, fonts, boxes, page_h,
        ));
        let (measured, parts) = measures.last().expect("just pushed");
        min_heights.push(question_min_height(q, measured, parts));
        let required: f64 = min_heights.iter().sum::<f64>() + (candidate - 1) as f64 * QUESTION_GAP;
        if required <= available_height {
            max_fit = candidate;
            if rest_of_page(q) {
                // It takes what is left of the page; the next question starts a new one.
                break;
            }
        } else {
            break;
        }
    }

    if max_fit == 0 && allow_empty {
        if number_pages {
            draw_page_number(page, page_number, page_w, page_h, fonts);
        }
        return Ok((0, Vec::new()));
    }
    if max_fit == 0 {
        if let Some(first) = questions.first()
            && let Some(message) =
                space_too_tall_message(first, measures.first().map(|m| &m.0), available_height)
        {
            return Err(GenerateError::Invalid(message));
        }
        let id = questions.first().map_or("unknown", |q| q.id.as_str());
        return Err(GenerateError::Invalid(format!(
            "Question '{id}' does not fit on page {page_number}; reduce prompt length or number of subquestions."
        )));
    }

    let question_min_heights = &min_heights[..max_fit];
    let required_height: f64 =
        question_min_heights.iter().sum::<f64>() + (max_fit - 1) as f64 * QUESTION_GAP;
    let extra_total = (available_height - required_height).max(0.0);
    let mut expandable: Vec<usize> = (0..max_fit)
        .filter(|&i| question_can_expand(&questions[i]))
        .collect();
    // A question with the rest of the page takes all of the spare height.
    let rest: Vec<usize> = (0..max_fit)
        .filter(|&i| rest_of_page(&questions[i]))
        .collect();
    if !rest.is_empty() {
        expandable = rest;
    }
    let extra_each = if expandable.is_empty() {
        0.0
    } else {
        extra_total / expandable.len() as f64
    };

    let mut drawn_meta = Vec::new();
    let mut y = content_top;
    for i in 0..max_fit {
        let question = &questions[i];
        let height = question_min_heights[i]
            + if expandable.contains(&i) {
                extra_each
            } else {
                0.0
            };
        let (y0, y1) = (y, y + height);
        let rect = Rect::new(content_x0, y0, content_x1, y1);
        let (measured, parts) = &measures[i];
        let subquestions = draw_question_box(page, rect, question, measured, parts, fonts, boxes)?;
        let answer_rect = if question.subquestions.is_empty() && question.choices.is_empty() {
            question_answer_rect(content_x0, y0, content_x1, y1, measured.header)
        } else {
            None
        };
        // As for a part: below the printed material, or from the first
        // picture students draw on.
        let region_rect =
            (question.subquestions.is_empty() && !measured.media.is_empty()).then(|| {
                let media = &measured.media;
                let top = y0 + measured.header - media.height() + media.writing_from();
                Rect::new(content_x0, top, content_x1, y1)
            });
        drawn_meta.push(DrawnQuestion {
            id: question.id.clone(),
            rect,
            prompt_rect: question_prompt_rect(content_x0, y0, content_x1, y1, measured.header),
            page_number,
            points: question.points,
            prompt: question.prompt.clone(),
            subquestions,
            space: question.space,
            answer_rect,
            region_rect,
        });
        y = y1 + QUESTION_GAP;
    }
    if number_pages {
        draw_page_number(page, page_number, page_w, page_h, fonts);
    }
    Ok((max_fit, drawn_meta))
}
