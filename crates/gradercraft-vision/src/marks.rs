//! Which printed choice a student marked: the mark is measured, never
//! guessed. Any doubt is no reading.
//!
//! The student's page, laid on the template's pixels, has ink the template
//! does not. Near a choice, ink that encloses a hole is a ring, long thin ink
//! is a strike, and anything else is unclear. One ring and no doubt is a
//! reading.

use crate::mask::{Mask, Rectangle};
use crate::{Alignment, Gray, Rgb};

/// The resolution the sizes below are for.
pub const MARKS_DPI: u32 = 120;

const TEMPLATE_INK: u8 = 170;
/// Printed ink is grown by this before it is taken away: pages never line
/// up to the pixel.
const TEMPLATE_GROWTH: usize = 5;
const BRIDGE: usize = 5;
const HEAVY_BRIDGES: [usize; 2] = [9, 15];
/// How much darker than the paper ink is.
const INK_DROP: f64 = 30.0;
const SMALLEST_MARK: usize = 25;
/// The smallest hole of a ring, in squared text heights.
const SMALLEST_HOLE: f64 = 0.06;
const SECTORS: usize = 24;
const SURROUNDED: f64 = 0.75;
const STRIKE_ASPECT: f64 = 2.2;
const ZONE_PADDING: f64 = 26.0 / 72.0 * MARKS_DPI as f64;

/// A rectangle in pixels: left, top, right, bottom.
type Bounds = [f64; 4];

/// What the student did to a question's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marked {
    /// This choice, by its place, and whether others are crossed out.
    Choice {
        index: usize,
        others_crossed: bool,
    },
    Nothing,
    Two,
    /// Choices are crossed out and none is marked.
    CrossedOut,
    /// The marked choice is crossed out too.
    MarkCrossedOut,
    Unclear,
    SpansChoices,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ring,
    /// A ring with a line through it.
    StruckRing,
    Strike,
    Unclear,
}

struct Mark {
    kind: Kind,
    /// On the page.
    center: (f64, f64),
    bounds: Bounds,
    /// The pen's pixels, and where they are in the part looked at.
    pen: Mask,
    at: (usize, usize),
}

/// A colour page laid on its reference's pixels, `width` by `height`, white
/// where it has none: the page straightened, turned and scaled so each point
/// sits where the same point of the reference is.
///
/// Each new pixel is a blend of the four page pixels around the point it
/// comes from (bilinear interpolation), so lines stay smooth but get a little
/// softer. Callers redraw a page only when it is clearly off.
pub fn laid_on_rgb(page: &Rgb, alignment: &Alignment, width: usize, height: usize) -> Rgb {
    let on_page = alignment.page_mapping();
    // One channel of the page pixel at (x, y); white outside the page.
    let pixel = |x: i64, y: i64, channel: usize| {
        if x < 0 || y < 0 || x >= page.width as i64 || y >= page.height as i64 {
            255.0
        } else {
            f64::from(page.data[(y as usize * page.width + x as usize) * 3 + channel])
        }
    };
    let mut out = Rgb::filled(width, height, [255; 3]);
    for y in 0..height {
        for x in 0..width {
            let [u, v] = on_page([x as f64 / width as f64, y as f64 / height as f64]);
            let (u, v) = (u * page.width as f64, v * page.height as f64);
            let (left, top) = (u.floor(), v.floor());
            let (a, b) = (u - left, v - top);
            let (left, top) = (left as i64, top as i64);
            for channel in 0..3 {
                let value = (pixel(left, top, channel) * (1.0 - a)
                    + pixel(left + 1, top, channel) * a)
                    * (1.0 - b)
                    + (pixel(left, top + 1, channel) * (1.0 - a)
                        + pixel(left + 1, top + 1, channel) * a)
                        * b;
                out.data[(y * width + x) * 3 + channel] = value.round() as u8;
            }
        }
    }
    out
}

/// A page laid on its reference's pixels, white where it has none.
pub fn laid_on(page: &Gray, alignment: &Alignment, width: usize, height: usize) -> Gray {
    let pixel = |x: i64, y: i64| {
        if x < 0 || y < 0 || x >= page.width as i64 || y >= page.height as i64 {
            255.0
        } else {
            f64::from(page.at(x as usize, y as usize))
        }
    };
    let mut out = Gray::filled(width, height, 255);
    for y in 0..height {
        for x in 0..width {
            let [u, v] = alignment.to_page([x as f64 / width as f64, y as f64 / height as f64]);
            let (u, v) = (u * page.width as f64, v * page.height as f64);
            let (left, top) = (u.floor(), v.floor());
            let (a, b) = (u - left, v - top);
            let (left, top) = (left as i64, top as i64);
            let value = (pixel(left, top) * (1.0 - a) + pixel(left + 1, top) * a) * (1.0 - b)
                + (pixel(left, top + 1) * (1.0 - a) + pixel(left + 1, top + 1) * a) * b;
            out.data[y * width + x] = value.round() as u8;
        }
    }
    out
}

/// Read which of `choices` (their places on the template, in pixels at
/// [`MARKS_DPI`]) is marked on `student`, laid on `template`.
pub fn marked_choice(student: &Gray, template: &Gray, choices: &[Bounds]) -> Marked {
    if choices.len() < 2 || (student.width, student.height) != (template.width, template.height) {
        return Marked::Unclear;
    }
    let zones = zones(choices);
    let edge = |pick: fn(f64, f64) -> f64, side: usize, start: f64| {
        zones.iter().map(|zone| zone[side]).fold(start, pick)
    };
    let left = edge(f64::min, 0, f64::MAX).max(0.0) as usize;
    let top = edge(f64::min, 1, f64::MAX).max(0.0) as usize;
    let right = (edge(f64::max, 2, 0.0).ceil() as usize).min(student.width);
    let bottom = (edge(f64::max, 3, 0.0).ceil() as usize).min(student.height);
    if right <= left || bottom <= top {
        return Marked::Unclear;
    }
    let part = |page: &Gray| Gray {
        width: right - left,
        height: bottom - top,
        data: (top..bottom)
            .flat_map(|y| page.data[y * page.width + left..y * page.width + right].iter())
            .copied()
            .collect(),
    };
    let written = smoothed(&part(student));
    let printed = Mask::of(&part(template), |value| value < TEMPLATE_INK)
        .grown(TEMPLATE_GROWTH / 2, TEMPLATE_GROWTH / 2);
    let paper = median(written.data.iter().map(|&value| f64::from(value)).collect());
    let mut extra = Mask::of(&written, |value| f64::from(value) < paper - INK_DROP);
    for (ink, &was_there) in extra.data.iter_mut().zip(&printed.data) {
        *ink &= !was_there;
    }
    let look = Look {
        line_height: median(choices.iter().map(|c| c[3] - c[1]).collect()),
        origin: (left, top),
        zones: &zones,
        choices,
    };
    look.decide(&look.marks(&extra))
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    }
}

/// A light blur: each pixel with its neighbours, weighted 1 2 1 each way.
fn smoothed(image: &Gray) -> Gray {
    let mirror = |i: i64, length: usize| {
        let last = length as i64 - 1;
        (if i < 0 { -i } else { i }.min(2 * last - i).clamp(0, last)) as usize
    };
    let mut out = image.clone();
    for y in 0..image.height {
        for x in 0..image.width {
            let mut sum = 0u32;
            for (dy, wy) in [(-1, 1), (0, 2), (1, 1)] {
                for (dx, wx) in [(-1, 1), (0, 2), (1, 1)] {
                    let value = image.at(
                        mirror(x as i64 + dx, image.width),
                        mirror(y as i64 + dy, image.height),
                    );
                    sum += u32::from(value) * wy * wx;
                }
            }
            out.data[y * image.width + x] = ((sum + 8) / 16) as u8;
        }
    }
    out
}

fn overlap(a: &Bounds, b: &Bounds, from: usize) -> f64 {
    a[from + 2].min(b[from + 2]) - a[from].max(b[from])
}

/// Where each choice's marks are looked for: padded sideways, and half way
/// to its neighbours.
fn zones(choices: &[Bounds]) -> Vec<Bounds> {
    let padding = 0.8 * median(choices.iter().map(|c| c[3] - c[1]).collect());
    choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let others = || {
                choices
                    .iter()
                    .enumerate()
                    .filter(move |(other, _)| *other != index)
                    .map(|(_, other)| other)
            };
            // The gap to the nearest choice on one side.
            let gap = |axis: usize, before: bool| {
                others()
                    .filter(|other| overlap(other, choice, 1 - axis) > 0.0)
                    .map(|other| {
                        if before {
                            choice[axis] - other[axis + 2]
                        } else {
                            other[axis] - choice[axis + 2]
                        }
                    })
                    .filter(|&gap| gap >= -1.0)
                    .min_by(f64::total_cmp)
            };
            let across =
                |before| gap(0, before).map_or(ZONE_PADDING, |g| ZONE_PADDING.min(g / 2.0));
            let down = |before| gap(1, before).map_or(padding, |g| g / 2.0);
            [
                choice[0] - across(true),
                choice[1] - down(true),
                choice[2] + across(false),
                choice[3] + down(false),
            ]
        })
        .collect()
}

/// Whether a shape is long and thin, whichever way it lies.
fn is_long(shape: &Mask) -> bool {
    let [a, b] = shape
        .smallest_rectangle()
        .map_or([0.0, 0.0], |Rectangle { size, .. }| size);
    a.max(b) / a.min(b).max(1.0) >= STRIKE_ASPECT
}

/// The pen of several marks on one picture of the part looked at.
fn canvas<'a>(marks: impl Iterator<Item = &'a Mark>, (width, height): (usize, usize)) -> Mask {
    let mut canvas = Mask::new(width, height);
    for mark in marks {
        for y in 0..mark.pen.height {
            for x in 0..mark.pen.width {
                if mark.pen.at(x, y) {
                    canvas.data[(mark.at.1 + y) * width + mark.at.0 + x] = true;
                }
            }
        }
    }
    canvas
}

fn kind(shape: &Mask, smallest_hole: f64) -> Kind {
    match shape
        .holes()
        .iter()
        .filter(|&&hole| hole as f64 >= smallest_hole)
        .count()
    {
        0 => {}
        1 => return Kind::Ring,
        // A line through a ring cuts its hole in two.
        _ => return Kind::StruckRing,
    }
    if is_long(shape) {
        Kind::Strike
    } else {
        Kind::Unclear
    }
}

/// The part of the page looked at.
struct Look<'a> {
    line_height: f64,
    /// Where the part starts on the page.
    origin: (usize, usize),
    zones: &'a [Bounds],
    choices: &'a [Bounds],
}

fn inside(zone: &Bounds, (x, y): (f64, f64)) -> bool {
    zone[0] <= x && x <= zone[2] && zone[1] <= y && y <= zone[3]
}

impl Look<'_> {
    fn on_page(&self, left: usize, top: usize, right: usize, bottom: usize) -> Bounds {
        let (x, y) = self.origin;
        [left + x, top + y, right + x, bottom + y].map(|v| v as f64)
    }

    fn marks(&self, extra: &Mask) -> Vec<Mark> {
        let smallest_hole = SMALLEST_HOLE * self.line_height * self.line_height;
        let bridged = extra.closed(BRIDGE);
        let found = bridged.areas(true);
        let mut marks = Vec::new();
        for (index, area) in found.areas.iter().enumerate() {
            let shape = Mask::of_area(&found, extra.width, index);
            let mut pen = shape.clone();
            for y in 0..pen.height {
                for x in 0..pen.width {
                    pen.data[y * pen.width + x] &= extra.at(area.left + x, area.top + y);
                }
            }
            if pen.data.iter().filter(|&&set| set).count() < SMALLEST_MARK {
                continue;
            }
            marks.push(Mark {
                kind: kind(&shape, smallest_hole),
                center: (
                    area.center.0 + self.origin.0 as f64,
                    area.center.1 + self.origin.1 as f64,
                ),
                bounds: self.on_page(area.left, area.top, area.right, area.bottom),
                pen,
                at: (area.left, area.top),
            });
        }
        self.with_broken_rings(marks, (extra.width, extra.height), smallest_hole)
    }

    /// A faint oval falls in pieces: pieces near one choice that go round
    /// it are one ring.
    fn with_broken_rings(
        &self,
        marks: Vec<Mark>,
        size: (usize, usize),
        smallest_hole: f64,
    ) -> Vec<Mark> {
        let (mut out, mut rest): (Vec<Mark>, Vec<Mark>) = marks
            .into_iter()
            .partition(|mark| matches!(mark.kind, Kind::Ring | Kind::StruckRing));
        for (zone, choice) in self.zones.iter().zip(self.choices) {
            let mine: Vec<usize> = (0..rest.len())
                .filter(|&i| inside(zone, rest[i].center))
                .collect();
            if mine.is_empty() {
                continue;
            }
            let pieces: Vec<&Mark> = mine.iter().map(|&i| &rest[i]).collect();
            let Some((bounds, joined)) = self
                .ring_by_hole(&pieces, size, smallest_hole)
                .or_else(|| self.ring_by_sectors(&pieces, choice))
            else {
                continue;
            };
            let joined: Vec<usize> = joined.into_iter().map(|i| mine[i]).collect();
            let mut index = 0;
            rest.retain(|_| {
                index += 1;
                !joined.contains(&(index - 1))
            });
            out.push(Mark {
                kind: Kind::Ring,
                center: ((bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0),
                bounds,
                pen: Mask::new(0, 0),
                at: (0, 0),
            });
        }
        self.with_broken_strikes(&mut rest, size);
        out.extend(rest);
        out
    }

    /// A strike falls in pieces where it crosses the printed text, and the
    /// shortest say little alone: pieces at one choice that are long and
    /// thin together are one strike.
    fn with_broken_strikes(&self, marks: &mut [Mark], size: (usize, usize)) {
        for zone in self.zones {
            let mut pieces: Vec<&mut Mark> = marks
                .iter_mut()
                .filter(|mark| inside(zone, mark.center))
                .collect();
            let of = |kind| pieces.iter().any(|mark| mark.kind == kind);
            if !(of(Kind::Strike) && of(Kind::Unclear)) {
                continue;
            }
            let all = canvas(pieces.iter().map(|mark| &**mark), size);
            if is_long(&all) {
                for piece in &mut pieces {
                    piece.kind = Kind::Strike;
                }
            }
        }
    }

    /// Pieces that, grown a little, enclose a hole.
    fn ring_by_hole(
        &self,
        pieces: &[&Mark],
        (width, height): (usize, usize),
        smallest_hole: f64,
    ) -> Option<(Bounds, Vec<usize>)> {
        let canvas = canvas(pieces.iter().copied(), (width, height));
        for bridge in HEAVY_BRIDGES {
            let found = canvas.grown(bridge / 2, bridge / 2).areas(true);
            for (index, area) in found.areas.iter().enumerate() {
                if (area.height() as f64) < 0.8 * self.line_height
                    || (Mask::of_area(&found, width, index).hole_pixels() as f64) < smallest_hole
                {
                    continue;
                }
                let bounds = self.on_page(area.left, area.top, area.right, area.bottom);
                let joined = (0..pieces.len())
                    .filter(|&i| inside(&bounds, pieces[i].center))
                    .collect();
                return Some((bounds, joined));
            }
        }
        None
    }

    /// Pieces that go most of the way round the choice. Only ink outside
    /// its text counts, so a scribble over it is never a ring.
    fn ring_by_sectors(&self, pieces: &[&Mark], choice: &Bounds) -> Option<(Bounds, Vec<usize>)> {
        use std::f64::consts::PI;
        let center = [0, 1].map(|axis| (choice[axis] + choice[axis + 2]) / 2.0);
        let half = [0, 1].map(|axis| (choice[axis + 2] - choice[axis]) / 2.0);
        let mut seen = [false; SECTORS];
        for piece in pieces {
            for y in 0..piece.pen.height {
                for x in 0..piece.pen.width {
                    if !piece.pen.at(x, y) {
                        continue;
                    }
                    let dx = ((x + piece.at.0 + self.origin.0) as f64 - center[0]) / half[0];
                    let dy = ((y + piece.at.1 + self.origin.1) as f64 - center[1]) / half[1];
                    if (0.9..=3.0).contains(&dx.hypot(dy)) {
                        let turn = (dy.atan2(dx) + PI) / (2.0 * PI);
                        seen[(turn * SECTORS as f64) as usize % SECTORS] = true;
                    }
                }
            }
        }
        let share = seen.iter().filter(|&&seen| seen).count() as f64 / SECTORS as f64;
        if share < SURROUNDED {
            return None;
        }
        let bounds = pieces.iter().map(|piece| piece.bounds).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })?;
        Some((bounds, (0..pieces.len()).collect()))
    }

    fn decide(&self, marks: &[Mark]) -> Marked {
        let count = self.choices.len();
        let (mut rings, mut strikes, mut unclear) = (vec![false; count], vec![false; count], false);
        for mark in marks {
            let Some(owner) = self.zones.iter().position(|zone| inside(zone, mark.center)) else {
                continue;
            };
            let reached = self
                .choices
                .iter()
                .filter(|choice| {
                    overlap(&mark.bounds, choice, 1) > 0.6 * (choice[3] - choice[1])
                        && overlap(&mark.bounds, choice, 0) > 0.0
                })
                .count();
            if reached > 1 {
                return Marked::SpansChoices;
            }
            match mark.kind {
                Kind::Ring => rings[owner] = true,
                Kind::Strike => strikes[owner] = true,
                Kind::StruckRing => {
                    rings[owner] = true;
                    strikes[owner] = true;
                }
                Kind::Unclear => unclear = true,
            }
        }
        let marked: Vec<usize> = (0..count).filter(|&i| rings[i]).collect();
        let crossed = strikes.contains(&true);
        if marked.iter().any(|&i| strikes[i]) {
            return Marked::MarkCrossedOut;
        }
        // Unclear ink beside a clear mark still leaves doubt.
        if unclear {
            return Marked::Unclear;
        }
        match marked[..] {
            [index] => Marked::Choice {
                index,
                others_crossed: crossed,
            },
            [] if crossed => Marked::CrossedOut,
            [] => Marked::Nothing,
            _ => Marked::Two,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four choices, one under the other, as dark bars for text.
    fn choices() -> Vec<Bounds> {
        (0..4)
            .map(|i| {
                let top = 100.0 + 40.0 * f64::from(i);
                [100.0, top, 200.0, top + 20.0]
            })
            .collect()
    }

    fn template() -> Gray {
        let mut page = Gray::filled(400, 300, 255);
        for choice in choices() {
            for y in choice[1] as usize + 5..choice[3] as usize - 5 {
                page.data[y * 400 + 100..y * 400 + 200].fill(0);
            }
        }
        page
    }

    fn dot(page: &mut Gray, x: f64, y: f64) {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            page.data[(y as usize + dy) * page.width + x as usize + dx] = 60;
        }
    }

    /// An oval round choice `index`, but for the part `gap` of a turn.
    fn circle(page: &mut Gray, index: usize, gap: f64) {
        let c = choices()[index];
        for step in 0..2000 {
            let turn = f64::from(step) / 2000.0;
            if turn >= gap {
                let angle = turn * std::f64::consts::TAU;
                dot(
                    page,
                    (c[0] + c[2]) / 2.0 + 62.0 * angle.cos(),
                    (c[1] + c[3]) / 2.0 + 18.0 * angle.sin(),
                );
            }
        }
    }

    /// A line through choice `index`, longer than its text.
    fn strike(page: &mut Gray, index: usize) {
        let c = choices()[index];
        for step in 0..280 {
            dot(page, c[0] - 20.0 + f64::from(step) / 2.0, c[1] + 2.0);
        }
    }

    fn read(draw: impl Fn(&mut Gray)) -> Marked {
        let mut page = template();
        draw(&mut page);
        marked_choice(&page, &template(), &choices())
    }

    #[test]
    fn one_circled_choice_is_read_also_with_a_gap() {
        assert_eq!(read(|_| {}), Marked::Nothing);
        for index in 0..4 {
            for gap in [0.0, 0.03, 0.15] {
                let expected = Marked::Choice {
                    index,
                    others_crossed: false,
                };
                assert_eq!(read(|p| circle(p, index, gap)), expected, "{index} {gap}");
            }
        }
    }

    #[test]
    fn any_doubt_is_no_reading() {
        let two = read(|p| {
            circle(p, 0, 0.0);
            circle(p, 3, 0.0);
        });
        assert_eq!(two, Marked::Two);
        assert_eq!(read(|p| strike(p, 1)), Marked::CrossedOut);
        let struck = read(|p| {
            circle(p, 1, 0.0);
            strike(p, 1);
        });
        assert_eq!(struck, Marked::MarkCrossedOut);
        let others = read(|p| {
            circle(p, 2, 0.0);
            strike(p, 0);
        });
        assert_eq!(
            others,
            Marked::Choice {
                index: 2,
                others_crossed: true
            }
        );
        // A ring round two choices.
        let wide = read(|p| {
            for step in 0..3000 {
                let angle = f64::from(step) / 3000.0 * std::f64::consts::TAU;
                dot(p, 150.0 + 70.0 * angle.cos(), 130.0 + 34.0 * angle.sin());
            }
        });
        assert_eq!(wide, Marked::SpansChoices);
    }
}
