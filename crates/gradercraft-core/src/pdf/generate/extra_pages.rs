//! The pages printed after the questions: extra answer pages and the
//! teacher's formula sheet.
//!
//! Extra pages are for answers that need more room. Every one would print
//! alike, and a scan could then not say which is which, or that a page is an
//! extra one at all. So each carries two strips of small squares, arranged
//! differently on every page. Scanned pages are matched by such details (see
//! [`crate::page_match`]), so the strips tell an extra page from the others
//! and from every other page of the assignment, whatever is written between
//! them. The strips are part of the printed template; nothing has to read
//! them as a code.
//!
//! A formula sheet's pages are printed as they are, at the very end.

use std::sync::{Arc, LazyLock};

use krilla::pdf::{Pdf, PdfDocument};
use regex::Regex;

use super::GenerateError;
use super::answer_boxes::{AnswerBoxStyle, BORDER_WIDTH, draw_answer_space, draw_border};
use super::canvas::{Op, PageOps, Picture, Rect};
use super::constants::*;
use super::fonts::Fonts;
use super::questions::{PAGE_NUMBER_FONTSIZE, draw_centered_text};

/// The side of one square of a strip. At the 100 dots per inch that scans are
/// matched at, a square is about 10 dots wide, so its corners stay clear.
const SQUARE: f64 = 7.0;
/// How many rows of squares a strip has.
const STRIP_ROWS: usize = 3;
/// Dark enough to stay on a poor copy, lighter than the text.
const STRIP_COLOR: Color = (0.25, 0.25, 0.25);
const LABEL_SIZE: f64 = 22.0;
const NOTE_SIZE: f64 = 10.5;
const NOTE: &str =
    "Use this page if you need more room. Write the number of the question next to your answer.";

/// The large words on extra page `number` of `total`.
fn label(number: u32, total: u32) -> String {
    format!("EXTRA PAGE {number} of {total}")
}

/// Whether a line of text is the label of an extra page, so what reads a
/// printed assignment leaves that page alone.
pub fn is_extra_page_label(line: &str) -> bool {
    static LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bextra\s+page\s+\d+\s+of\s+\d+\b").expect("extra page regex")
    });
    LABEL.is_match(line)
}

/// Yes or no for each square of a page's strips, always the same for the same
/// version and page: printing an assignment again gives the same pages.
///
/// The numbers come from the SplitMix64 generator, started at a value made
/// from the version's name and the page's number (the FNV-1a hash).
struct Squares {
    state: u64,
}

impl Squares {
    fn new(version: &str, number: u32) -> Self {
        let mut state = 0xcbf2_9ce4_8422_2325_u64;
        for byte in version.bytes().chain([0]).chain(number.to_le_bytes()) {
            state = (state ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        Self { state }
    }

    /// Whether the next square is dark: half of them are.
    fn next(&mut self) -> bool {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) & 1 == 1
    }
}

/// Draw one strip of squares from (`x0`, `y0`) to `x1`; returns the y below it.
fn draw_strip(page: &mut PageOps, x0: f64, y0: f64, x1: f64, squares: &mut Squares) -> f64 {
    let columns = ((x1 - x0) / SQUARE).floor() as usize;
    for row in 0..STRIP_ROWS {
        let top = y0 + row as f64 * SQUARE;
        // Neighbouring dark squares are drawn as one bar: fewer shapes, and
        // no hairline between them on some printers.
        let mut from: Option<usize> = None;
        for column in 0..=columns {
            let dark = column < columns && squares.next();
            match (dark, from) {
                (true, None) => from = Some(column),
                (false, Some(start)) => {
                    page.rect(
                        Rect::new(
                            x0 + start as f64 * SQUARE,
                            top,
                            x0 + column as f64 * SQUARE,
                            top + SQUARE,
                        ),
                        Some(STRIP_COLOR),
                        None,
                    );
                    from = None;
                }
                _ => {}
            }
        }
    }
    y0 + STRIP_ROWS as f64 * SQUARE
}

/// Draw extra page `number` of `total` below its running title, which ends at
/// `start_y`. The writing room looks like the style's answer boxes.
pub(super) fn draw_extra_page(
    page: &mut PageOps,
    (number, total): (u32, u32),
    version: &str,
    (page_w, page_h): (f64, f64),
    start_y: f64,
    boxes: &AnswerBoxStyle,
    fonts: &Fonts,
) {
    let (x0, x1) = (CONTENT_SIDE_MARGIN, page_w - CONTENT_SIDE_MARGIN);
    let mut squares = Squares::new(version, number);
    let mut y = draw_strip(page, x0, start_y - 10.0, x1, &mut squares) + LABEL_SIZE + 8.0;
    let center = page_w / 2.0;
    draw_centered_text(
        page,
        &label(number, total),
        center,
        y,
        LABEL_SIZE,
        true,
        fonts,
        COLOR_BLACK,
    );
    y += NOTE_SIZE + 8.0;
    draw_centered_text(page, NOTE, center, y, NOTE_SIZE, false, fonts, COLOR_BLACK);
    y += 12.0;

    let footer_top = page_h - PRINT_SAFE_MARGIN - PAGE_NUMBER_FONTSIZE;
    let strip_top = footer_top - 10.0 - STRIP_ROWS as f64 * SQUARE;
    draw_strip(page, x0, strip_top, x1, &mut squares);
    let room = Rect::new(x0, y, x1, strip_top - 10.0);
    draw_answer_space(page, room, boxes.space, false);
    if boxes.border {
        draw_border(page, room, BORDER_WIDTH);
    }
}

/// The pages of the formula sheet `name`, each centered on a page of the
/// assignment's size and made smaller only when it is larger than that.
pub fn formula_pages(
    name: &str,
    bytes: Vec<u8>,
    page_w: f64,
    page_h: f64,
) -> Result<Vec<PageOps>, GenerateError> {
    let unreadable = || {
        GenerateError::Invalid(format!(
            "Can't read the formula sheet {name}. Remove it and add the PDF again."
        ))
    };
    let pdf = Pdf::new(Arc::new(bytes)).map_err(|_| unreadable())?;
    let sizes: Vec<(f64, f64)> = pdf
        .pages()
        .iter()
        .map(|page| page.render_dimensions())
        .map(|(w, h)| (f64::from(w), f64::from(h)))
        .collect();
    if sizes.is_empty() || sizes.iter().any(|&(w, h)| w <= 0.0 || h <= 0.0) {
        return Err(unreadable());
    }
    let document = PdfDocument::new(Arc::new(pdf));
    Ok(sizes
        .into_iter()
        .enumerate()
        .map(|(index, (w, h))| {
            let scale = (page_w / w).min(page_h / h).min(1.0);
            let (w, h) = (w * scale, h * scale);
            let (x, y) = ((page_w - w) / 2.0, (page_h - h) / 2.0);
            PageOps {
                ops: vec![Op::Image {
                    rect: Rect::new(x, y, x + w, y + h),
                    picture: Picture::PdfPage(document.clone(), index),
                }],
            }
        })
        .collect())
}
