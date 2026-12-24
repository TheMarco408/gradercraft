//! How much is written on a scanned page, and whether writing runs off its
//! edge. The scan check uses both to find blank pages and pages that the
//! scanner cut off.

use crate::Gray;

/// How much darker than the paper a pixel must be to count as ink, on the
/// 0 to 255 scale: enough to pass over scanner noise, and still see pencil.
const INK_STEP: u8 = 50;
/// How deep the strips along the edges are, as a share of the shorter side.
const EDGE_DEPTH: f64 = 0.01;
/// The ends of each strip that are not looked at: a page scanned slightly
/// turned leaves dark corners.
const EDGE_ENDS: f64 = 0.03;
/// The share of a strip that is ink when writing crosses it. Less is a speck;
/// more is a shadow.
const CUT_INK: std::ops::RangeInclusive<f64> = 0.02..=0.60;
/// A line or shadow from the scanner runs along most of an edge. Writing
/// crosses it only here and there.
const LONGEST_CUT: f64 = 0.60;

/// The ink on a page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageInk {
    /// The share of the page, away from its edges, that is ink: 0 to 1.
    pub share: f64,
    /// Writing runs off an edge.
    pub cut_off: bool,
}

/// Measure the ink on a page.
pub fn page_ink(page: &Gray) -> PageInk {
    let nothing = PageInk {
        share: 0.0,
        cut_off: false,
    };
    let (width, height) = (page.width, page.height);
    let depth = ((width.min(height) as f64 * EDGE_DEPTH).round() as usize).max(2);
    if width <= 4 * depth || height <= 4 * depth {
        return nothing;
    }
    let limit = paper(page).saturating_sub(INK_STEP);
    let ink = |x: usize, y: usize| page.at(x, y) < limit;
    // Twice the strip's depth is left out, so an edge line is not content.
    let inside = 2 * depth;
    let mut count = 0usize;
    for y in inside..height - inside {
        count += (inside..width - inside).filter(|&x| ink(x, y)).count();
    }
    let area = (width - 2 * inside) * (height - 2 * inside);
    PageInk {
        share: count as f64 / area as f64,
        cut_off: crossed(width, depth, ink)
            || crossed(width, depth, |along, deep| ink(along, height - 1 - deep))
            || crossed(height, depth, |along, deep| ink(deep, along))
            || crossed(height, depth, |along, deep| ink(width - 1 - deep, along)),
    }
}

/// How light the paper is: the middle value of all pixels, as most of a page
/// is paper.
fn paper(page: &Gray) -> u8 {
    let mut counts = [0usize; 256];
    for &value in &page.data {
        counts[usize::from(value)] += 1;
    }
    let half = page.data.len() / 2;
    let mut seen = 0;
    for (value, count) in (0..=255u8).zip(counts) {
        seen += count;
        if seen > half {
            return value;
        }
    }
    255
}

/// Whether writing crosses the strip along one edge. `ink` takes the place
/// along the edge and the distance from it.
///
/// Ink counts only where it goes on into the page behind the strip. A thin
/// line that a scanner leaves along the edge, even a slanted one, does not.
fn crossed(length: usize, depth: usize, ink: impl Fn(usize, usize) -> bool) -> bool {
    let ends = (length as f64 * EDGE_ENDS) as usize;
    let places = length - 2 * ends;
    let behind: Vec<bool> = (0..length)
        .map(|along| (depth..2 * depth).any(|deep| ink(along, deep)))
        .collect();
    let (mut dark, mut touched) = (0usize, 0usize);
    for along in ends..length - ends {
        // Slanted writing goes on a little to the side.
        let near = along.saturating_sub(depth)..(along + depth + 1).min(length);
        if !behind[near].contains(&true) {
            continue;
        }
        let here = (0..depth).filter(|&deep| ink(along, deep)).count();
        dark += here;
        touched += usize::from(here > 0);
    }
    CUT_INK.contains(&(dark as f64 / (places * depth) as f64))
        && touched as f64 / places as f64 <= LONGEST_CUT
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A light grey page with dark rectangles: left, top, width, height.
    fn page(marks: &[[usize; 4]]) -> Gray {
        let mut page = Gray::filled(850, 1100, 235);
        for &[left, top, width, height] in marks {
            for y in top..top + height {
                page.data[y * 850 + left..y * 850 + left + width].fill(40);
            }
        }
        page
    }

    #[test]
    fn ink_is_measured_against_the_paper() {
        assert_eq!(page_ink(&page(&[])).share, 0.0);
        let written = page_ink(&page(&[[100, 100, 300, 40]]));
        assert!(written.share > 0.01 && !written.cut_off, "{written:?}");
    }

    #[test]
    fn writing_that_runs_off_an_edge_is_cut_off() {
        // Five lines of writing that reach the right edge.
        let lines: Vec<[usize; 4]> = (0..5).map(|i| [600, 200 + i * 60, 250, 12]).collect();
        assert!(page_ink(&page(&lines)).cut_off);
        // The same lines, ending before the edge.
        let lines: Vec<[usize; 4]> = (0..5).map(|i| [500, 200 + i * 60, 250, 12]).collect();
        assert!(!page_ink(&page(&lines)).cut_off);
    }

    #[test]
    fn a_line_from_the_scanner_and_a_dark_corner_do_not_count() {
        assert!(!page_ink(&page(&[[848, 0, 2, 1100]])).cut_off);
        assert!(!page_ink(&page(&[[0, 0, 850, 5]])).cut_off);
        assert!(!page_ink(&page(&[[0, 0, 24, 24]])).cut_off);
        // A slanted line that leaves the page halfway along the bottom edge.
        let slanted: Vec<[usize; 4]> = (0..4).map(|i| [i * 100, 1096 + i, 100, 1]).collect();
        assert!(!page_ink(&page(&slanted)).cut_off);
    }
}
