//! Where students wrote on a printed page: each scan's ink that the printed
//! page does not explain, added up over the papers and coloured by how many
//! share it.

use crate::Gray;

/// How wide the overlay is drawn, in pixels.
pub const OVERLAY_WIDTH: usize = 1100;

/// The page is compared in this many rows and columns of tiles: paper is
/// scanned a little crooked or stretched, so each part finds its own place.
const TILES: (usize, usize) = (16, 6);
/// How far a part may have shifted, as a fraction of the page's width.
const REACH: f64 = 0.03;
/// Darkness (0 to 255) above which the printed page has print.
const PRINTED: f32 = 0.35 * 255.0;
/// How much darker than the paper ink is.
const ABOVE_PAPER: f32 = 0.15 * 255.0;
/// Marks of fewer pixels are dust.
const SPECK: usize = 20;
/// Print is taken away this many pixels around (a square's side).
const TOLERANCE: usize = 7;
/// The page's edge is left out: scans have shadows there.
const MARGIN: f64 = 0.01;
/// Ink most papers have in one place is print, not writing.
const SHARED: f64 = 0.75;
const SHARED_MINIMUM: usize = 3;
const RAMP: [[f32; 3]; 3] = [
    [245.0, 158.0, 11.0],
    [220.0, 38.0, 38.0],
    [127.0, 29.0, 29.0],
];

/// Which pixels of a `width` x `height` page are set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marks {
    width: usize,
    height: usize,
    set: Vec<bool>,
}

impl Marks {
    /// Grow every mark to a square of side `side` (odd).
    fn grown(&self, side: usize) -> Self {
        let reach = side / 2;
        let spread = |set: &[bool], length: usize, lines: usize, step: usize, line_step: usize| {
            let mut out = vec![false; set.len()];
            for line in 0..lines {
                let start = line * line_step;
                for at in 0..length {
                    if set[start + at * step] {
                        for near in at.saturating_sub(reach)..(at + reach + 1).min(length) {
                            out[start + near * step] = true;
                        }
                    }
                }
            }
            out
        };
        let across = spread(&self.set, self.width, self.height, 1, self.width);
        Self {
            set: spread(&across, self.height, self.width, self.width, 1),
            ..*self
        }
    }
}

/// Where the part of `template` from `(left, top)` fits best in `scan`, as a
/// shift of at most `reach` pixels each way (normalised cross-correlation).
fn best_shift(
    scan: &Gray,
    template: &Gray,
    (left, right): (usize, usize),
    (top, bottom): (usize, usize),
    reach: i64,
) -> (i64, i64) {
    let count = ((right - left) * (bottom - top)) as f64;
    let rows: Vec<&[u8]> = (top..bottom)
        .map(|y| &template.data[y * template.width + left..y * template.width + right])
        .collect();
    let total: i64 = rows
        .iter()
        .flat_map(|row| row.iter())
        .map(|&v| i64::from(v))
        .sum();
    // Nearest first, and a farther one must fit better: part of a straight
    // line fits anywhere along it.
    let mut shifts: Vec<(i64, i64)> = (-reach..=reach)
        .flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
        .collect();
    shifts.sort_by_key(|(dx, dy)| dx * dx + dy * dy);
    let mut best = (f64::NEG_INFINITY, (0, 0));
    for (dx, dy) in shifts {
        let (mut sum, mut squares, mut products) = (0i64, 0i64, 0i64);
        for (row, y) in rows.iter().zip(top as i64 + dy..) {
            // Outside the scan is blank.
            if y < 0 || y >= scan.height as i64 {
                continue;
            }
            let from = left as i64 + dx;
            let skip = (-from).max(0) as usize;
            let keep = (scan.width as i64 - from).clamp(0, row.len() as i64) as usize;
            if skip >= keep {
                continue;
            }
            let start = (y * scan.width as i64 + from + skip as i64) as usize;
            let line = &scan.data[start..start + keep - skip];
            let (mut s, mut q, mut p) = (0u32, 0u32, 0u32);
            for (&ink, &print) in line.iter().zip(&row[skip..keep]) {
                let (ink, print) = (u32::from(ink), u32::from(print));
                s += ink;
                q += ink * ink;
                p += ink * print;
            }
            sum += i64::from(s);
            squares += i64::from(q);
            products += i64::from(p);
        }
        let spread = squares as f64 - (sum * sum) as f64 / count;
        let score = if spread > 0.0 {
            (products as f64 - sum as f64 * total as f64 / count) / spread.sqrt()
        } else {
            f64::NEG_INFINITY
        };
        if score > best.0 && score - best.0 > 1e-6 * score.abs() {
            best = (score, (dx, dy));
        }
    }
    best.1
}

/// The template's print, where it is on this scan.
fn printed_on(scan: &Gray, template: &Gray, printed: &[bool]) -> Marks {
    let (width, height) = (template.width, template.height);
    let small_scan = scan.shrink(width / 2, height / 2);
    let small_template = template.shrink(width / 2, height / 2);
    let reach = ((width / 2) as f64 * REACH).max(1.0) as i64;
    let mut placed = vec![false; printed.len()];
    let (rows, columns) = TILES;
    for row in 0..rows {
        for column in 0..columns {
            let (y0, y1) = (row * height / rows, (row + 1) * height / rows);
            let (x0, x1) = (column * width / columns, (column + 1) * width / columns);
            let has_print =
                (y0..y1).any(|y| printed[y * width + x0..y * width + x1].contains(&true));
            if !has_print || x0 / 2 == x1 / 2 || y0 / 2 == y1 / 2 {
                continue;
            }
            let (dx, dy) = best_shift(
                &small_scan,
                &small_template,
                (x0 / 2, x1 / 2),
                (y0 / 2, y1 / 2),
                reach,
            );
            let (dx, dy) = (2 * dx, 2 * dy);
            for y in y0..y1 {
                let to = y as i64 + dy;
                if to < 0 || to >= height as i64 {
                    continue;
                }
                for x in x0..x1 {
                    let across = x as i64 + dx;
                    if printed[y * width + x] && across >= 0 && across < width as i64 {
                        placed[(to * width as i64 + across) as usize] = true;
                    }
                }
            }
        }
    }
    Marks {
        width,
        height,
        set: placed,
    }
    .grown(TOLERANCE)
}

/// Take away marks of fewer than [`SPECK`] touching pixels.
fn without_specks(marks: &mut Marks) {
    let (width, height) = (marks.width, marks.height);
    let mut seen = vec![false; marks.set.len()];
    let mut mark = Vec::new();
    for start in 0..marks.set.len() {
        if !marks.set[start] || seen[start] {
            continue;
        }
        mark.clear();
        mark.push(start);
        seen[start] = true;
        let mut next = 0;
        while next < mark.len() {
            let (x, y) = (mark[next] % width, mark[next] / width);
            next += 1;
            for near_y in y.saturating_sub(1)..(y + 2).min(height) {
                for near_x in x.saturating_sub(1)..(x + 2).min(width) {
                    let near = near_y * width + near_x;
                    if marks.set[near] && !seen[near] {
                        seen[near] = true;
                        mark.push(near);
                    }
                }
            }
        }
        if mark.len() < SPECK {
            for &at in &mark {
                marks.set[at] = false;
            }
        }
    }
}

/// What a student wrote on one page. Both images hold darkness (0 is white)
/// and are the same size.
pub fn writing(scan: &Gray, template: &Gray) -> Marks {
    let (width, height) = (template.width, template.height);
    let printed: Vec<bool> = template
        .data
        .iter()
        .map(|&v| f32::from(v) > PRINTED)
        .collect();
    let mut sorted = scan.data.clone();
    let middle = sorted.len() / 2;
    let paper = f32::from(*sorted.select_nth_unstable(middle).1);
    let print = printed_on(scan, template, &printed);
    let (margin_x, margin_y) = (
        (width as f64 * MARGIN) as usize,
        (height as f64 * MARGIN) as usize,
    );
    let mut marks = Marks {
        width,
        height,
        set: scan
            .data
            .iter()
            .zip(&print.set)
            .enumerate()
            .map(|(at, (&ink, &print))| {
                let (x, y) = (at % width, at / width);
                f32::from(ink) > paper + ABOVE_PAPER
                    && !print
                    && (margin_x..width - margin_x).contains(&x)
                    && (margin_y..height - margin_y).contains(&y)
            })
            .collect(),
    };
    without_specks(&mut marks);
    marks
}

/// The papers' writing on one page as RGBA pixels: clear where nobody wrote,
/// darker the more papers share a place.
pub fn overlay(width: usize, height: usize, papers: &[Marks]) -> Vec<u8> {
    let mut counts = vec![0u32; width * height];
    for paper in papers {
        for (count, &set) in counts.iter_mut().zip(&paper.set) {
            *count += u32::from(set);
        }
    }
    if papers.len() >= SHARED_MINIMUM {
        for count in &mut counts {
            if f64::from(*count) >= SHARED * papers.len() as f64 {
                *count = 0;
            }
        }
    }
    let mut pixels = Vec::with_capacity(counts.len() * 4);
    for y in 0..height {
        for x in 0..width {
            // Lines are drawn a pixel thicker, so thin writing shows.
            let count = (y.saturating_sub(1)..(y + 2).min(height))
                .flat_map(|near| {
                    &counts[near * width + x.saturating_sub(1)..near * width + (x + 2).min(width)]
                })
                .copied()
                .max()
                .unwrap_or(0);
            if count == 0 {
                pixels.extend_from_slice(&[0; 4]);
                continue;
            }
            let share = count as f32 / papers.len() as f32;
            let position = (share * 2.0).clamp(0.0, 2.0);
            let lower = (position as usize).min(1);
            let blend = position - lower as f32;
            pixels.extend(
                (0..3).map(|c| (RAMP[lower][c] * (1.0 - blend) + RAMP[lower + 1][c] * blend) as u8),
            );
            pixels.push((215.0 + 40.0 * share) as u8);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(page: &mut Gray, left: usize, top: usize, width: usize, height: usize) {
        for y in top..top + height {
            page.data[y * page.width + left..][..width].fill(220);
        }
    }

    #[test]
    fn writing_is_what_the_print_does_not_explain_even_when_shifted() {
        let mut template = Gray::filled(600, 800, 0);
        for line in 0..6 {
            draw(&mut template, 80 + 13 * line, 100 + 90 * line, 260, 6);
            draw(&mut template, 90 + 40 * line, 110 + 90 * line, 8, 20);
        }
        let mut scan = Gray::filled(600, 800, 10);
        for line in 0..6 {
            draw(&mut scan, 86 + 13 * line, 104 + 90 * line, 260, 6);
            draw(&mut scan, 96 + 40 * line, 114 + 90 * line, 8, 20);
        }
        assert!(!writing(&scan, &template).set.contains(&true));
        // A stroke stays, a speck goes.
        draw(&mut scan, 420, 420, 60, 4);
        draw(&mut scan, 500, 600, 3, 3);
        let marks = writing(&scan, &template);
        assert_eq!(marks.set.iter().filter(|set| **set).count(), 240);

        let pixels = overlay(600, 800, &[marks.clone(), writing(&template, &template)]);
        let at = (421 * 600 + 440) * 4;
        assert_eq!(&pixels[at..at + 4], &[220, 38, 38, 235]);
        assert_eq!(&pixels[..4], &[0; 4]);
        // Ink on most papers in one place is print.
        let same = overlay(600, 800, &[marks.clone(), marks.clone(), marks]);
        assert!(same.iter().all(|&v| v == 0));
    }
}
