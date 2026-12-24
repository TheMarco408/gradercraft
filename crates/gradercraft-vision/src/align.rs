//! Which printed page a scanned page is: match the features of both, and
//! find the turn, shift and scale (a homography) most matches agree on.
//! The number that agree, the inliers, is the score everything is judged by.

use crate::Gray;
use crate::sift::{self, DESCRIPTOR};

const MAX_DIMENSION: usize = 1400;
const FEATURES: usize = 3000;
const CONTRAST: f32 = 0.02;
const RATIO: f32 = 0.75;
/// How far a match may lie from where the homography puts it, with the page
/// 1000 units wide.
const TOLERANCE: f64 = 3.0;
const MIN_INLIER_RATIO: f64 = 0.15;
/// Fewer agreeing matches than this is no match.
pub const MIN_INLIERS: usize = 25;

pub(crate) type Matrix = [[f64; 3]; 3];
type Pair = ([f64; 2], [f64; 2]);

/// What a page is recognised by.
#[derive(Debug, Clone)]
pub struct PageFeatures {
    /// Positions as fractions of the page.
    points: Vec<[f32; 2]>,
    descriptors: Vec<[u8; DESCRIPTOR]>,
    /// Height over width.
    aspect: f64,
}

impl PageFeatures {
    pub fn count(&self) -> usize {
        self.points.len()
    }
}

/// How a page lies on its reference, in fractions of both.
#[derive(Debug, Clone, PartialEq)]
pub struct Alignment {
    pub homography: Matrix,
    pub inliers: usize,
    pub matches: usize,
}

impl Alignment {
    /// A point of the page, on the reference.
    pub fn to_reference(&self, point: [f64; 2]) -> [f64; 2] {
        apply(&self.homography, point)
    }

    /// A point of the reference, on the page.
    pub fn to_page(&self, point: [f64; 2]) -> [f64; 2] {
        invert(&self.homography).map_or(point, |inverse| apply(&inverse, point))
    }

    /// [`Alignment::to_page`] for many points: the homography is inverted
    /// once, not once per point, which matters when every pixel of a page is
    /// moved.
    pub fn page_mapping(&self) -> impl Fn([f64; 2]) -> [f64; 2] + Sync + use<> {
        let inverse = invert(&self.homography);
        move |point| inverse.map_or(point, |inverse| apply(&inverse, point))
    }

    /// How far the page lies from where its reference would be: the largest
    /// distance a corner or the centre of the reference moves to on the page,
    /// as a share of the page's side (0.01 is 1% of the width or height).
    /// A page scanned square to the glass gives about 0; on a Letter page,
    /// a turn of one degree moves a corner by about 0.011 sideways.
    pub fn offset(&self) -> f64 {
        let on_page = self.page_mapping();
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.5, 0.5]]
            .into_iter()
            .map(|corner| {
                let [x, y] = on_page(corner);
                (x - corner[0]).abs().max((y - corner[1]).abs())
            })
            .fold(0.0, f64::max)
    }
}

pub fn page_features(page: &Gray) -> PageFeatures {
    let longest = page.width.max(page.height);
    let shrunk = (longest > MAX_DIMENSION).then(|| {
        let scale = MAX_DIMENSION as f64 / longest as f64;
        page.shrink(
            (page.width as f64 * scale).round().max(1.0) as usize,
            (page.height as f64 * scale).round().max(1.0) as usize,
        )
    });
    let page = shrunk.as_ref().unwrap_or(page);
    let found = sift::features(page, FEATURES, CONTRAST);
    let (width, height) = (page.width as f32, page.height as f32);
    PageFeatures {
        points: found.iter().map(|f| [f.x / width, f.y / height]).collect(),
        descriptors: found.into_iter().map(|f| f.descriptor).collect(),
        aspect: f64::from(height) / f64::from(width),
    }
}

#[inline]
fn distance(a: &[u8; DESCRIPTOR], b: &[u8; DESCRIPTOR]) -> i32 {
    a.iter()
        .zip(b)
        .map(|(&a, &b)| {
            let d = i16::from(a) - i16::from(b);
            i32::from(d) * i32::from(d)
        })
        .sum()
}

/// Each feature of `page` with its nearest in `reference`, kept only when it
/// is clearly nearer than the second nearest.
fn matches(page: &PageFeatures, reference: &PageFeatures) -> Vec<(usize, usize)> {
    page.descriptors
        .iter()
        .enumerate()
        .filter_map(|(index, descriptor)| {
            let (mut best, mut second, mut at) = (i32::MAX, i32::MAX, 0);
            for (other, candidate) in reference.descriptors.iter().enumerate() {
                let distance = distance(descriptor, candidate);
                if distance < best {
                    (second, best, at) = (best, distance, other);
                } else if distance < second {
                    second = distance;
                }
            }
            ((best as f32).sqrt() < RATIO * (second as f32).sqrt()).then_some((index, at))
        })
        .collect()
}

/// Match a page to a reference page; `None` when they are not clearly the
/// same one.
pub fn align(page: &PageFeatures, reference: &PageFeatures) -> Option<Alignment> {
    if page.count() < MIN_INLIERS || reference.count() < MIN_INLIERS {
        return None;
    }
    let good = matches(page, reference);
    if good.len() < MIN_INLIERS {
        return None;
    }
    let units = |point: [f32; 2], aspect: f64| {
        [
            f64::from(point[0]) * 1000.0,
            f64::from(point[1]) * 1000.0 * aspect,
        ]
    };
    let pairs: Vec<Pair> = good
        .iter()
        .map(|&(a, b)| {
            (
                units(page.points[a], page.aspect),
                units(reference.points[b], reference.aspect),
            )
        })
        .collect();
    let (found, inliers) = homography(&pairs)?;
    if inliers < MIN_INLIERS || (inliers as f64 / good.len() as f64) < MIN_INLIER_RATIO {
        return None;
    }
    let from_page = diagonal(1000.0, 1000.0 * page.aspect);
    let to_reference = diagonal(1.0 / 1000.0, 1.0 / (1000.0 * reference.aspect));
    let homography = scaled(multiply(&multiply(&to_reference, &found), &from_page))?;
    plausible(&homography).then_some(Alignment {
        homography,
        inliers,
        matches: good.len(),
    })
}

/// A small fixed-seed generator: the same pages always score the same.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// RANSAC: the homography most pairs agree on, and how many do.
fn homography(pairs: &[Pair]) -> Option<(Matrix, usize)> {
    const MOST_TRIES: usize = 2000;
    const CONFIDENCE: f64 = 0.995;
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut best: Option<(Matrix, usize)> = None;
    let mut tries = MOST_TRIES;
    let mut tried = 0;
    while tried < tries {
        tried += 1;
        let Some(sample) = sample(pairs, &mut random) else {
            continue;
        };
        let Some(candidate) = fit(&sample) else {
            continue;
        };
        let count = pairs.iter().filter(|pair| agrees(&candidate, pair)).count();
        if count >= 4 && best.as_ref().is_none_or(|(_, most)| count > *most) {
            best = Some((candidate, count));
            let share = count as f64 / pairs.len() as f64;
            let all_good = share.powi(4);
            if all_good >= 1.0 - 1e-12 {
                break;
            }
            let needed = (1.0 - CONFIDENCE).ln() / (1.0 - all_good).ln();
            tries = tries.min(needed.ceil().max(1.0) as usize);
        }
    }
    let (mut model, mut count) = best?;
    // Fit all that agree, while that brings in more.
    for _ in 0..10 {
        let agreeing: Vec<Pair> = pairs
            .iter()
            .filter(|pair| agrees(&model, pair))
            .copied()
            .collect();
        let Some(better) = fit(&agreeing) else { break };
        let now = pairs.iter().filter(|pair| agrees(&better, pair)).count();
        if now < count {
            break;
        }
        let same = now == count;
        (model, count) = (better, now);
        if same {
            break;
        }
    }
    Some((model, count))
}

fn sample(pairs: &[Pair], random: &mut Random) -> Option<[Pair; 4]> {
    let mut chosen = [0usize; 4];
    for slot in 0..4 {
        let mut attempts = 0;
        loop {
            let index = random.below(pairs.len());
            if !chosen[..slot].contains(&index) {
                chosen[slot] = index;
                break;
            }
            attempts += 1;
            if attempts > 50 {
                return None;
            }
        }
    }
    let sample = chosen.map(|index| pairs[index]);
    // Three points on a line fix no homography; and a page is never seen
    // mirrored, so every triangle must keep its direction.
    for skip in 0..4 {
        let corners: Vec<&Pair> = (0..4).filter(|&i| i != skip).map(|i| &sample[i]).collect();
        let turn = |pick: fn(&Pair) -> [f64; 2]| {
            let [a, b, c] = [pick(corners[0]), pick(corners[1]), pick(corners[2])];
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };
        let (from, to) = (turn(|p| p.0), turn(|p| p.1));
        if from.abs() < 1.0 || to.abs() < 1.0 || from * to < 0.0 {
            return None;
        }
    }
    Some(sample)
}

fn agrees(matrix: &Matrix, (from, to): &Pair) -> bool {
    let [x, y] = apply(matrix, *from);
    (x - to[0]).powi(2) + (y - to[1]).powi(2) <= TOLERANCE * TOLERANCE
}

/// The least-squares homography through `pairs`, with both sides centred and
/// scaled first so the numbers stay well behaved.
fn fit(pairs: &[Pair]) -> Option<Matrix> {
    if pairs.len() < 4 {
        return None;
    }
    let normal = |pick: fn(&Pair) -> [f64; 2]| {
        let count = pairs.len() as f64;
        let (mut cx, mut cy) = (0.0, 0.0);
        for pair in pairs {
            let [x, y] = pick(pair);
            cx += x / count;
            cy += y / count;
        }
        let spread = pairs
            .iter()
            .map(|pair| {
                let [x, y] = pick(pair);
                (x - cx).hypot(y - cy)
            })
            .sum::<f64>()
            / count;
        let scale = 2f64.sqrt() / spread.max(1e-9);
        [
            [scale, 0.0, -scale * cx],
            [0.0, scale, -scale * cy],
            [0.0, 0.0, 1.0],
        ]
    };
    let (from, to) = (normal(|p| p.0), normal(|p| p.1));
    // The normal equations with the last entry fixed at 1.
    let mut system = [[0f64; 9]; 8];
    for pair in pairs {
        let [x, y] = apply(&from, pair.0);
        let [u, v] = apply(&to, pair.1);
        for row in [
            [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u],
            [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v],
        ] {
            for i in 0..8 {
                for j in 0..9 {
                    system[i][j] += row[i] * row[j];
                }
            }
        }
    }
    let h = solve8(system)?;
    let fitted = [[h[0], h[1], h[2]], [h[3], h[4], h[5]], [h[6], h[7], 1.0]];
    scaled(multiply(&multiply(&invert(&to)?, &fitted), &from))
}

/// The homography taking each corner of `from` to the same one of `to`.
pub(crate) fn quad_to_quad(from: [[f64; 2]; 4], to: [[f64; 2]; 4]) -> Option<Matrix> {
    fit(&std::array::from_fn::<Pair, 4, _>(|i| (from[i], to[i])))
}

fn solve8(mut m: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for i in 0..8 {
        let pivot = (i..8).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
        if m[pivot][i].abs() < 1e-12 {
            return None;
        }
        m.swap(i, pivot);
        for row in i + 1..8 {
            let factor = m[row][i] / m[i][i];
            let pivot_row = m[i];
            for (value, &above) in m[row].iter_mut().zip(&pivot_row).skip(i) {
                *value -= factor * above;
            }
        }
    }
    let mut x = [0f64; 8];
    for i in (0..8).rev() {
        let rest: f64 = (i + 1..8).map(|j| m[i][j] * x[j]).sum();
        x[i] = (m[i][8] - rest) / m[i][i];
    }
    Some(x)
}

fn diagonal(x: f64, y: f64) -> Matrix {
    [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, 1.0]]
}

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn scaled(m: Matrix) -> Option<Matrix> {
    let last = m[2][2];
    (last.abs() > 1e-12).then(|| m.map(|row| row.map(|v| v / last)))
}

pub(crate) fn apply(m: &Matrix, [x, y]: [f64; 2]) -> [f64; 2] {
    let [u, v, w] = [0, 1, 2].map(|i| m[i][0] * x + m[i][1] * y + m[i][2]);
    [u / w, v / w]
}

fn invert(m: &Matrix) -> Option<Matrix> {
    let minor = |r: usize, c: usize| {
        let (r0, r1) = ((r + 1) % 3, (r + 2) % 3);
        let (c0, c1) = ((c + 1) % 3, (c + 2) % 3);
        m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0]
    };
    let determinant: f64 = (0..3).map(|c| m[0][c] * minor(0, c)).sum();
    (determinant.abs() > 1e-18)
        .then(|| std::array::from_fn(|i| std::array::from_fn(|j| minor(j, i) / determinant)))
}

/// A page is flat and seen from the front: its corners stay a convex shape
/// of about the same size, and it is not mirrored.
fn plausible(m: &Matrix) -> bool {
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|c| apply(m, c));
    let next = |i: usize| corners[(i + 1) % 4];
    let area = 0.5
        * (0..4)
            .map(|i| corners[i][0] * next(i)[1] - next(i)[0] * corners[i][1])
            .sum::<f64>()
            .abs();
    if !(0.25 < area && area < 4.0) {
        return false;
    }
    let edges: [[f64; 2]; 4] =
        std::array::from_fn(|i| [next(i)[0] - corners[i][0], next(i)[1] - corners[i][1]]);
    let turns: [f64; 4] = std::array::from_fn(|i| {
        let (a, b) = (edges[i], edges[(i + 1) % 4]);
        a[0] * b[1] - a[1] * b[0]
    });
    (turns.iter().all(|&t| t > 0.0) || turns.iter().all(|&t| t < 0.0))
        && m[0][0] * m[1][1] - m[0][1] * m[1][0] > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of random dark marks, the same for the same seed.
    fn page(seed: u64) -> Gray {
        let mut random = Random(seed);
        let mut page = Gray::filled(600, 800, 255);
        for _ in 0..250 {
            let (x, y) = (30 + random.below(520), 30 + random.below(720));
            let (w, h) = (4 + random.below(16), 4 + random.below(16));
            let value = random.below(120) as u8;
            for row in y..(y + h).min(800) {
                for column in x..(x + w).min(600) {
                    page.data[row * 600 + column] = value;
                }
            }
        }
        page
    }

    fn shifted(page: &Gray, dx: usize, dy: usize) -> Gray {
        let mut out = Gray::filled(page.width, page.height, 255);
        for y in dy..page.height {
            for x in dx..page.width {
                out.data[y * page.width + x] = page.at(x - dx, y - dy);
            }
        }
        out
    }

    #[test]
    fn a_shifted_page_is_recognised_and_placed() {
        let reference = page(7);
        let found = align(
            &page_features(&shifted(&reference, 12, 8)),
            &page_features(&reference),
        )
        .expect("the same page");
        assert!(found.inliers > 100, "{found:?}");
        let [x, y] = found.to_reference([0.5, 0.5]);
        assert!((x - (0.5 - 12.0 / 600.0)).abs() < 0.002, "{x}");
        assert!((y - (0.5 - 8.0 / 800.0)).abs() < 0.002, "{y}");
        let [x, y] = found.to_page([x, y]);
        assert!((x - 0.5).abs() < 1e-6 && (y - 0.5).abs() < 1e-6);
        // 12 of 600 pixels is a shift of 0.02 of the width.
        assert!((found.offset() - 0.02).abs() < 0.003, "{}", found.offset());
        let same = align(&page_features(&reference), &page_features(&reference)).unwrap();
        assert!(same.offset() < 0.002, "{}", same.offset());
    }

    #[test]
    fn an_upside_down_page_is_recognised() {
        let reference = page(11);
        let mut turned = reference.clone();
        turned.data.reverse();
        let found = align(&page_features(&turned), &page_features(&reference)).expect("a match");
        let [x, y] = found.to_reference([0.1, 0.2]);
        assert!((x - 0.9).abs() < 0.01 && (y - 0.8).abs() < 0.01, "{x} {y}");
    }

    #[test]
    fn another_page_or_a_blank_one_is_no_match() {
        let reference = page_features(&page(7));
        assert!(align(&page_features(&page(99)), &reference).is_none());
        assert!(align(&page_features(&Gray::filled(600, 800, 255)), &reference).is_none());
    }
}
