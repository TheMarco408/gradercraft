//! Black-and-white images: thresholds, growing and shrinking, connected
//! areas and the smallest rectangle around a shape.

use crate::Gray;

/// Which pixels are set, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mask {
    pub width: usize,
    pub height: usize,
    pub data: Vec<bool>,
}

/// One connected area of a mask.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Area {
    pub left: usize,
    pub top: usize,
    /// One past the last column and row.
    pub right: usize,
    pub bottom: usize,
    pub pixels: usize,
    pub center: (f64, f64),
}

impl Area {
    pub fn width(&self) -> usize {
        self.right - self.left
    }

    pub fn height(&self) -> usize {
        self.bottom - self.top
    }
}

/// A mask's areas, and which one each pixel is in (0 for none, else the
/// area's place plus one).
pub(crate) struct Areas {
    pub labels: Vec<u32>,
    pub areas: Vec<Area>,
}

impl Mask {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![false; width * height],
        }
    }

    pub fn of(image: &Gray, set: impl Fn(u8) -> bool) -> Self {
        Self {
            width: image.width,
            height: image.height,
            data: image.data.iter().map(|&v| set(v)).collect(),
        }
    }

    pub fn at(&self, x: usize, y: usize) -> bool {
        self.data[y * self.width + x]
    }

    pub fn inverted(&self) -> Self {
        Self {
            width: self.width,
            height: self.height,
            data: self.data.iter().map(|&set| !set).collect(),
        }
    }

    /// The part of `areas` that is area `index`, cut to its bounds.
    pub fn of_area(areas: &Areas, width: usize, index: usize) -> Self {
        let area = &areas.areas[index];
        let mut out = Self::new(area.width(), area.height());
        for y in 0..out.height {
            for x in 0..out.width {
                out.data[y * out.width + x] =
                    areas.labels[(area.top + y) * width + area.left + x] == index as u32 + 1;
            }
        }
        out
    }

    /// Grow by a box: a pixel is set when any within `before` to the left
    /// (above) or `after` to the right (below) is.
    pub fn grown(&self, before: usize, after: usize) -> Self {
        self.spread(before, after, true)
    }

    /// Shrink by a box `2 * by + 1` wide; what lies outside counts as set.
    fn shrunk(&self, by: usize) -> Self {
        self.spread(by, by, false)
    }

    fn spread(&self, before: usize, after: usize, value: bool) -> Self {
        let pass = |from: &Self, across: bool| {
            let mut out = from.clone();
            let (lines, length) = if across {
                (from.height, from.width)
            } else {
                (from.width, from.height)
            };
            let place = |line: usize, i: usize| {
                if across {
                    line * from.width + i
                } else {
                    i * from.width + line
                }
            };
            for line in 0..lines {
                // How many pixels of `value` the window holds.
                let mut held = (0..after.min(length))
                    .filter(|&i| from.data[place(line, i)] == value)
                    .count();
                for i in 0..length {
                    if i + after < length && from.data[place(line, i + after)] == value {
                        held += 1;
                    }
                    if i > before && from.data[place(line, i - before - 1)] == value {
                        held -= 1;
                    }
                    out.data[place(line, i)] = (held > 0) == value;
                }
            }
            out
        };
        pass(&pass(self, true), false)
    }

    /// Bridge gaps up to `side` (an odd number) wide.
    pub fn closed(&self, side: usize) -> Self {
        self.grown(side / 2, side / 2).shrunk(side / 2)
    }

    /// Keep only the parts of rows at least `length` long.
    pub fn long_rows(&self, length: usize) -> Self {
        let mut out = Self::new(self.width, self.height);
        for y in 0..self.height {
            let row = &self.data[y * self.width..(y + 1) * self.width];
            let mut start = 0;
            for (x, &set) in row.iter().chain([&false]).enumerate() {
                if !set {
                    if x - start >= length {
                        out.data[y * self.width + start..y * self.width + x].fill(true);
                    }
                    start = x + 1;
                }
            }
        }
        out
    }

    /// The connected areas, with diagonal neighbours joined when `diagonal`.
    pub fn areas(&self, diagonal: bool) -> Areas {
        let (width, height) = (self.width, self.height);
        let mut labels = vec![0u32; self.data.len()];
        let mut areas = Vec::new();
        let mut waiting = Vec::new();
        for start in 0..self.data.len() {
            if !self.data[start] || labels[start] != 0 {
                continue;
            }
            let label = areas.len() as u32 + 1;
            let mut area = Area {
                left: width,
                top: height,
                right: 0,
                bottom: 0,
                pixels: 0,
                center: (0.0, 0.0),
            };
            labels[start] = label;
            waiting.push(start);
            while let Some(at) = waiting.pop() {
                let (x, y) = (at % width, at / width);
                area.left = area.left.min(x);
                area.right = area.right.max(x + 1);
                area.top = area.top.min(y);
                area.bottom = area.bottom.max(y + 1);
                area.pixels += 1;
                area.center.0 += x as f64;
                area.center.1 += y as f64;
                for ny in y.saturating_sub(1)..(y + 2).min(height) {
                    for nx in x.saturating_sub(1)..(x + 2).min(width) {
                        let next = ny * width + nx;
                        if (diagonal || nx == x || ny == y) && self.data[next] && labels[next] == 0
                        {
                            labels[next] = label;
                            waiting.push(next);
                        }
                    }
                }
            }
            area.center.0 /= area.pixels as f64;
            area.center.1 /= area.pixels as f64;
            areas.push(area);
        }
        Areas { labels, areas }
    }

    /// How many unset pixels the set ones enclose.
    pub fn hole_pixels(&self) -> usize {
        self.holes().iter().sum()
    }

    /// The size of each enclosed hole.
    pub fn holes(&self) -> Vec<usize> {
        self.inverted()
            .areas(false)
            .areas
            .iter()
            .filter(|area| {
                area.left > 0
                    && area.top > 0
                    && area.right < self.width
                    && area.bottom < self.height
            })
            .map(|area| area.pixels)
            .collect()
    }

    /// The smallest rectangle, turned any way, around the set pixels.
    pub fn smallest_rectangle(&self) -> Option<Rectangle> {
        // Only the ends of each row can be corners.
        let mut points = Vec::new();
        for y in 0..self.height {
            let row = &self.data[y * self.width..(y + 1) * self.width];
            let Some(first) = row.iter().position(|&set| set) else {
                continue;
            };
            let last = row.iter().rposition(|&set| set).unwrap_or(first);
            points.push([first as f64, y as f64]);
            if last != first {
                points.push([last as f64, y as f64]);
            }
        }
        Rectangle::around(points)
    }
}

/// A rectangle turned any way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rectangle {
    pub center: [f64; 2],
    /// The direction of its first side, of length 1.
    pub along: [f64; 2],
    /// The lengths along the first side and across it.
    pub size: [f64; 2],
}

impl Rectangle {
    fn around(points: Vec<[f64; 2]>) -> Option<Self> {
        let hull = hull(points);
        let first = *hull.first()?;
        if hull.len() == 1 {
            return Some(Self {
                center: first,
                along: [1.0, 0.0],
                size: [0.0, 0.0],
            });
        }
        let mut best: Option<(f64, Self)> = None;
        for (i, from) in hull.iter().enumerate() {
            let to = hull[(i + 1) % hull.len()];
            let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
            let length = dx.hypot(dy);
            let (ux, uy) = (dx / length, dy / length);
            let mut span = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
            for [x, y] in &hull {
                let (a, b) = (x * ux + y * uy, -x * uy + y * ux);
                span = [
                    span[0].min(a),
                    span[1].max(a),
                    span[2].min(b),
                    span[3].max(b),
                ];
            }
            let size = [span[1] - span[0], span[3] - span[2]];
            let area = size[0] * size[1];
            if best.as_ref().is_none_or(|(least, _)| area < *least) {
                let (a, b) = ((span[0] + span[1]) / 2.0, (span[2] + span[3]) / 2.0);
                best = Some((
                    area,
                    Self {
                        center: [a * ux - b * uy, a * uy + b * ux],
                        along: [ux, uy],
                        size,
                    },
                ));
            }
        }
        best.map(|(_, rectangle)| rectangle)
    }

    pub fn corners(&self) -> [[f64; 2]; 4] {
        let [ux, uy] = self.along;
        let [a, b] = self.size.map(|side| side / 2.0);
        [(-a, -b), (a, -b), (a, b), (-a, b)].map(|(a, b)| {
            [
                self.center[0] + a * ux - b * uy,
                self.center[1] + a * uy + b * ux,
            ]
        })
    }
}

/// The corners of the smallest convex shape around `points`.
fn hull(mut points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turn = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let half = |points: &mut dyn Iterator<Item = [f64; 2]>| {
        let mut side: Vec<[f64; 2]> = Vec::new();
        for point in points {
            while side.len() >= 2 && turn(side[side.len() - 2], side[side.len() - 1], point) <= 0.0
            {
                side.pop();
            }
            side.push(point);
        }
        side.pop();
        side
    };
    let mut out = half(&mut points.iter().copied());
    out.extend(half(&mut points.iter().rev().copied()));
    out
}

/// The level that best splits an image's greys in two (Otsu): pixels at or
/// under it are ink.
pub(crate) fn ink_level(image: &Gray) -> u8 {
    let mut counts = [0u64; 256];
    for &value in &image.data {
        counts[usize::from(value)] += 1;
    }
    let total = image.data.len() as f64;
    let sum: f64 = counts
        .iter()
        .enumerate()
        .map(|(value, &count)| value as f64 * count as f64)
        .sum();
    let (mut dark, mut dark_sum) = (0.0, 0.0);
    let (mut best, mut level) = (0.0, 0);
    for (value, &count) in counts.iter().enumerate() {
        dark += count as f64;
        dark_sum += value as f64 * count as f64;
        let light = total - dark;
        if dark == 0.0 || light == 0.0 {
            continue;
        }
        let apart = dark_sum / dark - (sum - dark_sum) / light;
        let between = dark * light * apart * apart;
        if between > best {
            (best, level) = (between, value as u8);
        }
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn drawn(rows: &[&str]) -> Mask {
        Mask {
            width: rows[0].len(),
            height: rows.len(),
            data: rows
                .iter()
                .flat_map(|row| row.bytes().map(|b| b == b'#'))
                .collect(),
        }
    }

    #[test]
    fn areas_join_diagonals_and_holes_are_counted() {
        let ring = drawn(&[".##..", "#..#.", ".##..", "....#"]);
        assert_eq!(ring.areas(true).areas.len(), 2);
        assert_eq!(ring.areas(false).areas.len(), 5);
        assert_eq!(ring.hole_pixels(), 2);
        assert_eq!(drawn(&["#.#", "###"]).hole_pixels(), 0);
    }

    #[test]
    fn closing_bridges_a_gap_and_growing_goes_to_the_asked_side() {
        let gap = drawn(&[
            ".........",
            ".........",
            "..##.##..",
            ".........",
            ".........",
        ]);
        let whole = drawn(&[
            ".........",
            ".........",
            "..#####..",
            ".........",
            ".........",
        ]);
        assert_eq!(gap.closed(3), whole);
        let dot = drawn(&["...", ".#.", "..."]);
        // To the right and below only, as OpenCV's 2 x 2 kernel grows.
        assert_eq!(dot.grown(1, 0), drawn(&["...", ".##", ".##"]));
        assert_eq!(drawn(&["###.##"]).long_rows(3), drawn(&["###..."]));
    }

    #[test]
    fn the_smallest_rectangle_turns_with_the_shape() {
        let mut line = Mask::new(40, 40);
        for i in 0..30 {
            line.data[(i + 5) * 40 + i + 5] = true;
        }
        let found = line.smallest_rectangle().unwrap();
        let (long, short) = (
            found.size[0].max(found.size[1]),
            found.size[0].min(found.size[1]),
        );
        assert!((long - 29.0 * 2f64.sqrt()).abs() < 1e-6 && short < 1e-6);
        let block = drawn(&["......", ".####.", ".####.", "......"]);
        let found = block.smallest_rectangle().unwrap();
        assert_eq!(found.center, [2.5, 1.5]);
    }

    #[test]
    fn the_ink_level_splits_dark_from_light() {
        let image = Gray {
            width: 4,
            height: 1,
            data: vec![10, 20, 240, 250],
        };
        assert!((20..240).contains(&ink_level(&image)));
    }
}
