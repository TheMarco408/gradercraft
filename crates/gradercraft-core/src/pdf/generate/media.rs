//! Code blocks and images printed under a question's text.
//!
//! A question's printed material comes first, then its writing space. It is
//! all measured before questions are placed on a page, so a question with a
//! tall image gets a taller box instead of overlapping its neighbour.
//!
//! Code is printed in a fixed-width font on a very light background (lighter
//! than ink on a scan), long lines wrapped. Images keep their shape: `width`
//! is a share of the question's width, and an image is never taller than a
//! share of the page.

use super::canvas::{Op, PageOps, Picture, Rect};
use super::constants::{COLOR_QUESTION_TEXT, Color};
use super::fonts::FontKind;

pub const CODE_FONTSIZE: f64 = 8.5;
pub const CODE_LINE_HEIGHT: f64 = 10.5;
pub const CODE_PADDING: f64 = 5.0;
pub const CODE_BACKGROUND: Color = (0.95, 0.95, 0.95);
/// The layout assumes a Courier-like width: every character 0.6 em wide.
pub const CODE_CHAR_WIDTH: f64 = 0.6 * CODE_FONTSIZE;
pub const CODE_TAB: usize = 4;
pub const MEDIA_GAP: f64 = 6.0;
/// Share of a page's height one image may take.
pub const IMAGE_MAX_PAGE_SHARE: f64 = 0.4;

/// An image of a question, found and read: what to draw and how tall it is
/// per unit of width.
#[derive(Debug, Clone)]
pub struct LoadedImage {
    pub picture: Picture,
    /// Height over width.
    pub aspect: f64,
    /// Share of the question's width, in percent.
    pub width_percent: f64,
    /// Students draw on it, so it belongs in the answer box.
    pub draw: bool,
}

/// An image as printed: its picture, size in points, and whether students
/// draw on it.
#[derive(Debug, Clone)]
pub struct SizedImage {
    pub picture: Picture,
    pub width: f64,
    pub height: f64,
    pub draw: bool,
}

/// What a question or part prints above its writing space.
#[derive(Debug, Clone, Default)]
pub struct PrintedMedia {
    pub code_lines: Vec<String>,
    pub images: Vec<SizedImage>,
}

impl PrintedMedia {
    pub fn is_empty(&self) -> bool {
        self.code_lines.is_empty() && self.images.is_empty()
    }

    pub fn height(&self) -> f64 {
        self.code_height()
            + self
                .images
                .iter()
                .map(|i| i.height + MEDIA_GAP)
                .sum::<f64>()
    }

    /// The height the code takes, with the gap below it; 0 without code.
    fn code_height(&self) -> f64 {
        if self.code_lines.is_empty() {
            return 0.0;
        }
        self.code_lines.len() as f64 * CODE_LINE_HEIGHT + 2.0 * CODE_PADDING + MEDIA_GAP
    }

    /// Where students start writing, measured down from the top of the
    /// printed material: the top of the first picture they draw on, or below
    /// everything when there is none. The answer box starts here, so a
    /// drawing on blank axes reaches the grader while printed code and other
    /// pictures stay out of the box.
    pub fn writing_from(&self) -> f64 {
        let mut top = self.code_height();
        for image in &self.images {
            if image.draw {
                return top;
            }
            top += image.height + MEDIA_GAP;
        }
        top
    }
}

/// `str.expandtabs(CODE_TAB)` on one line.
fn expand_tabs(line: &str) -> String {
    let mut out = String::new();
    let mut column = 0;
    for ch in line.chars() {
        if ch == '\t' {
            let n = CODE_TAB - column % CODE_TAB;
            out.extend(std::iter::repeat_n(' ', n));
            column += n;
        } else {
            out.push(ch);
            column += 1;
            if ch == '\r' {
                column = 0;
            }
        }
    }
    out
}

/// Code lines as printed: tabs expanded, lines too long for `width` broken.
pub fn wrap_code(code: &str, width: f64) -> Vec<String> {
    let per_line =
        (((width - 2.0 * CODE_PADDING) / CODE_CHAR_WIDTH).floor() as i64).max(8) as usize;
    let mut lines = Vec::new();
    for raw in code.split('\n') {
        let expanded = expand_tabs(raw);
        let mut line: Vec<char> = expanded.trim_end().chars().collect();
        while line.len() > per_line {
            lines.push(line[..per_line].iter().collect());
            // The rest of a broken line keeps its indent, plus two spaces.
            let indent = line.iter().take_while(|&&c| c == ' ').count();
            let keep = (indent + 2).min(per_line / 2);
            let rest: String = line[per_line..].iter().collect();
            let mut next: Vec<char> = " ".repeat(keep).chars().collect();
            next.extend(rest.trim_start_matches(' ').chars());
            line = next;
        }
        lines.push(line.into_iter().collect());
    }
    lines
}

/// Measure a question's or part's code and images for a `width`-wide box.
pub fn measure_media(
    code: &str,
    images: &[LoadedImage],
    width: f64,
    max_height: f64,
) -> PrintedMedia {
    if code.trim().is_empty() && images.is_empty() {
        return PrintedMedia::default();
    }
    let sized = images
        .iter()
        .map(|image| {
            let mut image_width = width * image.width_percent / 100.0;
            let mut image_height = image_width * image.aspect;
            if image_height > max_height {
                image_height = max_height;
                image_width = image_height / image.aspect;
            }
            SizedImage {
                picture: image.picture.clone(),
                width: image_width,
                height: image_height,
                draw: image.draw,
            }
        })
        .collect();
    PrintedMedia {
        code_lines: if code.trim().is_empty() {
            Vec::new()
        } else {
            wrap_code(code, width)
        },
        images: sized,
    }
}

/// Print `media` from (x0, y0); returns the y below it.
pub fn draw_media(page: &mut PageOps, media: &PrintedMedia, x0: f64, y0: f64, width: f64) -> f64 {
    let mut y = y0;
    if !media.code_lines.is_empty() {
        let height = media.code_lines.len() as f64 * CODE_LINE_HEIGHT + 2.0 * CODE_PADDING;
        page.rect(
            Rect::new(x0, y, x0 + width, y + height),
            Some(CODE_BACKGROUND),
            None,
        );
        let mut baseline = y + CODE_PADDING + CODE_FONTSIZE;
        for line in &media.code_lines {
            if !line.is_empty() {
                page.text(
                    x0 + CODE_PADDING,
                    baseline,
                    line,
                    CODE_FONTSIZE,
                    FontKind::Mono,
                    COLOR_QUESTION_TEXT,
                );
            }
            baseline += CODE_LINE_HEIGHT;
        }
        y += height + MEDIA_GAP;
    }
    for image in &media.images {
        page.ops.push(Op::Image {
            rect: Rect::new(x0, y, x0 + image.width, y + image.height),
            picture: image.picture.clone(),
        });
        y += image.height + MEDIA_GAP;
    }
    y
}

pub fn max_image_height(page_h: f64) -> f64 {
    page_h * IMAGE_MAX_PAGE_SHARE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_tabs_expand_and_long_lines_break_with_an_indent() {
        assert_eq!(wrap_code("\tx", 300.0), ["    x"]);
        assert_eq!(wrap_code("a\tb", 300.0), ["a   b"]);
        // 8 characters fit at the least; the rest keeps the indent plus two.
        let code = format!("    x = {}", "a".repeat(80));
        let lines = wrap_code(&code, 200.0);
        assert!(lines.len() > 1);
        assert!(lines[0].starts_with("    x = aaa"));
        assert!(lines[1].starts_with("      a"), "{lines:?}");
        assert!(lines.iter().all(|l| l.chars().count() <= 37));
        // In a very narrow box the indent is capped at half a line.
        let narrow = wrap_code("    abcdefghijklmnopqrstuvwxyz", 60.0);
        assert_eq!(&narrow[..2], ["    abcde", "    fghij"]);
    }

    #[test]
    fn blank_code_prints_nothing() {
        assert!(measure_media("  \n", &[], 400.0, 300.0).is_empty());
        let media = measure_media("x = 1", &[], 400.0, 300.0);
        assert_eq!(
            media.height(),
            CODE_LINE_HEIGHT + 2.0 * CODE_PADDING + MEDIA_GAP
        );
    }
}
