//! Printed lines and boxes on a page, which show where answers go.

use crate::Gray;
use crate::mask::{Mask, ink_level};

/// A rectangle in pixels: left, top, and one past its right and bottom.
pub type PixelBox = [usize; 4];

/// The lines and boxes printed on a page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shapes {
    pub lines: Vec<PixelBox>,
    pub boxes: Vec<PixelBox>,
}

/// Faint header lines are looked for in this top part of the page, and may
/// be this short.
const HEADER_HEIGHT: f64 = 0.22;
const HEADER_LINE: f64 = 0.06;

pub fn shapes(page: &Gray) -> Shapes {
    if page.width == 0 || page.height == 0 {
        return Shapes::default();
    }
    let level = ink_level(page);
    let ink = Mask::of(page, |value| value <= level);
    Shapes {
        lines: lines(page, &ink),
        boxes: boxes(&ink),
    }
}

fn lines(page: &Gray, ink: &Mask) -> Vec<PixelBox> {
    let (width, height) = (page.width as f64, page.height as f64);
    let mut found = Vec::new();
    let mut look = |ink: &Mask, length: usize, shortest: f64, lowest: f64| {
        for area in ink.long_rows(length).areas(true).areas {
            if area.top as f64 / height <= lowest
                && area.width() as f64 / width >= shortest
                && area.height() as f64 / height <= 0.025
            {
                found.push([area.left, area.top, area.right, area.bottom]);
            }
        }
    };
    look(ink, (page.width / 12).max(32), 0.10, 1.0);
    // One level for the page can lose faint lines: compare with the paper
    // around them too.
    look(
        &darker_than_around(page, 20, 15.0),
        (page.width / 50).max(36),
        HEADER_LINE,
        HEADER_HEIGHT,
    );
    let mut lines = joined(found, (page.width / 80).max(12), (page.height / 400).max(6));
    lines.retain(|&[left, top, right, bottom]| {
        let edge = (top as f64) < height * 0.04 || bottom as f64 > height * 0.96;
        (right - left) as f64 / width <= 0.96 || !edge
    });
    lines
}

/// Pixels at least `by` darker than the mean of the `2 * around + 1` square
/// about them.
fn darker_than_around(page: &Gray, around: usize, by: f64) -> Mask {
    let (width, height) = (page.width, page.height);
    // Edge pixels repeat outward.
    let stride = width + 2 * around + 1;
    let rows = height + 2 * around;
    let mut sums = vec![0u64; stride * (rows + 1)];
    for y in 0..rows {
        let source = y.saturating_sub(around).min(height - 1);
        let mut line = 0u64;
        for x in 0..width + 2 * around {
            line += u64::from(page.at(x.saturating_sub(around).min(width - 1), source));
            sums[(y + 1) * stride + x + 1] = sums[y * stride + x + 1] + line;
        }
    }
    let side = 2 * around + 1;
    let count = (side * side) as f64;
    let mut out = Mask::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let sum = sums[(y + side) * stride + x + side] + sums[y * stride + x]
                - sums[y * stride + x + side]
                - sums[(y + side) * stride + x];
            out.data[y * width + x] = f64::from(page.at(x, y)) <= (sum as f64 / count).round() - by;
        }
    }
    out
}

/// Join line pieces that follow each other on one row.
fn joined(mut pieces: Vec<PixelBox>, gap: usize, off: usize) -> Vec<PixelBox> {
    pieces.sort_by_key(|piece| (piece[1], piece[0]));
    let mut out: Vec<PixelBox> = Vec::new();
    for piece in pieces {
        if let Some(last) = out.last_mut() {
            let middle = |piece: &PixelBox| (piece[1] + piece[3]) / 2;
            if middle(last).abs_diff(middle(&piece)) <= off
                && last[0] <= piece[0]
                && piece[0] <= last[2] + gap
            {
                *last = [
                    last[0].min(piece[0]),
                    last[1].min(piece[1]),
                    last[2].max(piece[2]),
                    last[3].max(piece[3]),
                ];
                continue;
            }
        }
        out.push(piece);
    }
    out
}

/// Areas of ink, and the white inside them, that fill much of their bounds.
fn boxes(ink: &Mask) -> Vec<PixelBox> {
    let (width, height) = (ink.width as f64, ink.height as f64);
    let paper = ink.inverted();
    let mut out = Vec::new();
    for (mask, white) in [(ink, false), (&paper, true)] {
        let found = mask.areas(!white);
        for (index, area) in found.areas.iter().enumerate() {
            // White touching the edge is the page around everything.
            let outside = area.left == 0
                || area.top == 0
                || area.right == ink.width
                || area.bottom == ink.height;
            if white && outside {
                continue;
            }
            // A white area is bounded by the ink around it.
            let grow = usize::from(white);
            let bounds = [
                area.left - grow,
                area.top - grow,
                area.right + grow,
                area.bottom + grow,
            ];
            let (w, h) = (
                (bounds[2] - bounds[0]) as f64,
                (bounds[3] - bounds[1]) as f64,
            );
            let smallest = width * height * 0.0015;
            if w / width < 0.10
                || h / height < 0.012
                || (w / width > 0.96 && h / height > 0.90)
                || w * h < smallest
            {
                continue;
            }
            let shape = Mask::of_area(&found, ink.width, index);
            let filled = (area.pixels + shape.hole_pixels()) as f64;
            if filled >= smallest && filled / (w * h) >= 0.18 {
                out.push(bounds);
            }
        }
    }
    out.sort_by_key(|bounds| (bounds[1], bounds[0], bounds[2], bounds[3]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(page: &mut Gray, [left, top, right, bottom]: PixelBox, value: u8) {
        for y in top..bottom {
            page.data[y * page.width + left..y * page.width + right].fill(value);
        }
    }

    #[test]
    fn a_broken_line_is_one_and_a_faint_header_line_is_seen() {
        let mut page = Gray::filled(1000, 1400, 255);
        draw(&mut page, [100, 700, 400, 703], 0);
        draw(&mut page, [408, 700, 600, 703], 0);
        draw(&mut page, [100, 200, 300, 202], 215);
        // A word is no line.
        draw(&mut page, [100, 900, 140, 920], 0);
        let found = shapes(&page);
        assert_eq!(found.lines, [[100, 200, 300, 202], [100, 700, 600, 703]]);
        assert!(found.boxes.is_empty(), "{:?}", found.boxes);
    }

    #[test]
    fn a_drawn_box_is_found_outside_and_inside_but_the_page_border_is_not() {
        let mut page = Gray::filled(1000, 1400, 255);
        for (bounds, inner) in [
            ([5, 5, 995, 1395], [8, 8, 992, 1392]),
            ([100, 300, 900, 600], [103, 303, 897, 597]),
        ] {
            draw(&mut page, bounds, 0);
            draw(&mut page, inner, 255);
        }
        assert_eq!(
            shapes(&page).boxes,
            [[100, 300, 900, 600], [102, 302, 898, 598]]
        );
    }
}
