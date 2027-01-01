//! Scale-invariant features (Lowe's SIFT; its patent expired in 2020),
//! written to behave as OpenCV's `SIFT_create(nfeatures, contrastThreshold)`:
//! the same scale space, extrema, orientations and descriptors, so the page
//! matching thresholds chosen with it keep their meaning.

use crate::Gray;
use std::f32::consts::PI;

const LAYERS: usize = 3;
const SIGMA: f32 = 1.6;
const INITIAL_SIGMA: f32 = 0.5;
const BORDER: usize = 5;
const EDGE_THRESHOLD: f32 = 10.0;
const BINS: usize = 36;
const CELLS: usize = 4;
const ANGLES: usize = 8;
pub const DESCRIPTOR: usize = CELLS * CELLS * ANGLES;

#[derive(Debug, Clone)]
struct Plane {
    width: usize,
    height: usize,
    data: Vec<f32>,
}

impl Plane {
    #[inline]
    fn at(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.width + x]
    }
}

/// One feature: where it is in the image, in pixels, and its descriptor.
#[derive(Debug, Clone)]
pub struct Feature {
    pub x: f32,
    pub y: f32,
    pub descriptor: [u8; DESCRIPTOR],
}

struct KeyPoint {
    x: f32,
    y: f32,
    /// Scale, relative to its octave.
    scale: f32,
    angle: f32,
    response: f32,
    octave: usize,
    layer: usize,
}

fn kernel(sigma: f32) -> Vec<f32> {
    // OpenCV's size for float images: 8 sigma + 1, odd.
    let size = ((sigma * 8.0 + 1.0).round() as usize) | 1;
    let centre = (size / 2) as f32;
    let mut values: Vec<f32> = (0..size)
        .map(|i| (-(i as f32 - centre).powi(2) / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = values.iter().sum();
    values.iter_mut().for_each(|v| *v /= sum);
    values
}

/// Mirror an index back into `0..size` without repeating the edge pixel.
fn mirror(index: isize, size: usize) -> usize {
    if size == 1 {
        return 0;
    }
    let period = 2 * (size as isize - 1);
    let folded = index.rem_euclid(period);
    folded.min(period - folded) as usize
}

/// How many pixels of a row are worked on together. Their running sums stay in
/// the processor's registers through the whole kernel instead of going to
/// memory and back for every weight.
const LANES: usize = 16;

/// Each pixel of `out` becomes the weighted sum of the pixels at its place in
/// `rows`, one row for each of the kernel's weights.
///
/// The products are added in the kernel's order, from 0. Rounding makes the
/// order count: another one would find slightly different features.
#[inline]
fn weighted(out: &mut [f32], kernel: &[f32], rows: &[&[f32]]) {
    let (blocks, rest) = out.as_chunks_mut::<LANES>();
    let whole = blocks.len() * LANES;
    for (index, block) in blocks.iter_mut().enumerate() {
        let start = index * LANES;
        let mut sums = [0f32; LANES];
        for (&weight, row) in kernel.iter().zip(rows) {
            let source = &row[start..start + LANES];
            for (sum, &pixel) in sums.iter_mut().zip(source) {
                *sum += weight * pixel;
            }
        }
        *block = sums;
    }
    for (index, value) in rest.iter_mut().enumerate() {
        *value = kernel
            .iter()
            .zip(rows)
            .fold(0.0, |sum, (&weight, row)| sum + weight * row[whole + index]);
    }
}

/// Blur by a Gaussian of `sigma`: along the rows first, then down the columns.
///
/// Only the rows the next output row needs are kept blurred along, in a ring
/// as long as the kernel, so the work stays in the processor's fast memory.
fn blur(image: &Plane, sigma: f32) -> Plane {
    let kernel = kernel(sigma);
    let (size, radius) = (kernel.len(), kernel.len() / 2);
    let (width, height) = (image.width, image.height);
    let mut padded = vec![0f32; width + 2 * radius];
    // Row `y`, blurred along, is at `y % size`.
    let mut ring = vec![0f32; width * size];
    let mut ready = 0;
    let mut data = vec![0f32; width * height];
    for (y, out) in data.chunks_exact_mut(width.max(1)).enumerate() {
        while ready < (y + radius + 1).min(height) {
            let row = &image.data[ready * width..(ready + 1) * width];
            // Only the two edges are mirrored; the row itself is copied.
            padded[radius..radius + width].copy_from_slice(row);
            for i in 0..radius {
                padded[i] = row[mirror(i as isize - radius as isize, width)];
                padded[radius + width + i] = row[mirror((width + i) as isize, width)];
            }
            let place = ready % size * width;
            // The row itself, moved one pixel further for each weight.
            let moved: Vec<&[f32]> = (0..size).map(|k| &padded[k..k + width]).collect();
            weighted(&mut ring[place..place + width], &kernel, &moved);
            ready += 1;
        }
        let around: Vec<&[f32]> = (0..size)
            .map(|k| {
                // Mirrored at the edges, so always one of the rows in the ring.
                let from = mirror(y as isize + k as isize - radius as isize, height);
                let place = from % size * width;
                &ring[place..place + width]
            })
            .collect();
        weighted(out, &kernel, &around);
    }
    Plane {
        width,
        height,
        data,
    }
}

/// Twice the size, interpolated, at pixel centres `(x / 2, y / 2)`.
fn double(image: &Gray) -> Plane {
    let (width, height) = (image.width * 2, image.height * 2);
    let mut data = Vec::with_capacity(width * height);
    for y in 0..height {
        let y0 = y / 2;
        let y1 = if y % 2 == 1 {
            (y0 + 1).min(image.height - 1)
        } else {
            y0
        };
        for x in 0..width {
            let x0 = x / 2;
            let x1 = if x % 2 == 1 {
                (x0 + 1).min(image.width - 1)
            } else {
                x0
            };
            let sum = f32::from(image.at(x0, y0))
                + f32::from(image.at(x1, y0))
                + f32::from(image.at(x0, y1))
                + f32::from(image.at(x1, y1));
            data.push(sum / 4.0);
        }
    }
    Plane {
        width,
        height,
        data,
    }
}

fn halve(image: &Plane) -> Plane {
    let (width, height) = (image.width / 2, image.height / 2);
    let mut data = Vec::with_capacity(width * height);
    for y in 0..height {
        data.extend((0..width).map(|x| image.at(x * 2, y * 2)));
    }
    Plane {
        width,
        height,
        data,
    }
}

/// One size of the image, blurred in steps.
struct Octave {
    blurred: Vec<Plane>,
}

/// What one step of blurring took away: the difference between two planes.
///
/// It is worked out where it is needed and never stored. These planes are
/// large (the first ones hold 15 MB each for a page), and writing and reading
/// them again would leave several threads waiting for the computer's memory.
#[derive(Clone, Copy)]
struct Difference<'a> {
    more: &'a Plane,
    less: &'a Plane,
}

impl Difference<'_> {
    #[inline]
    fn at(&self, x: usize, y: usize) -> f32 {
        self.more.at(x, y) - self.less.at(x, y)
    }

    /// The differences along row `y`, from left to right.
    fn row(&self, y: usize) -> impl Iterator<Item = f32> {
        let row = y * self.more.width..(y + 1) * self.more.width;
        let pairs = self.more.data[row.clone()].iter().zip(&self.less.data[row]);
        pairs.map(|(more, less)| more - less)
    }
}

impl Octave {
    /// The difference between blurred planes `layer` and `layer + 1`.
    fn difference(&self, layer: usize) -> Difference<'_> {
        Difference {
            more: &self.blurred[layer + 1],
            less: &self.blurred[layer],
        }
    }
}

fn pyramid(image: &Gray) -> Vec<Octave> {
    let base = blur(
        &double(image),
        (SIGMA * SIGMA - (2.0 * INITIAL_SIGMA).powi(2))
            .max(0.01)
            .sqrt(),
    );
    let smallest = base.width.min(base.height) as f32;
    let octaves = ((smallest.log2() - 2.0).round() as isize + 1).max(1) as usize;
    let step = 2f32.powf(1.0 / LAYERS as f32);
    let sigmas: Vec<f32> = (1..LAYERS + 3)
        .map(|i| {
            let previous = step.powi(i as i32 - 1) * SIGMA;
            ((previous * step).powi(2) - previous * previous).sqrt()
        })
        .collect();
    let mut found = Vec::new();
    let mut next = Some(base);
    for _ in 0..octaves {
        let Some(first) = next.take() else { break };
        if first.width < 2 * BORDER + 2 || first.height < 2 * BORDER + 2 {
            break;
        }
        let mut blurred = vec![first];
        for &sigma in &sigmas {
            let last = &blurred[blurred.len() - 1];
            let more = blur(last, sigma);
            blurred.push(more);
        }
        next = Some(halve(&blurred[LAYERS]));
        found.push(Octave { blurred });
    }
    found
}

/// Finds the pixels of a row that are the largest (when above 0) or the
/// smallest (when below) of their 27 neighbours in space and scale.
///
/// Nearly every pixel of a page has to be looked at, so the neighbours are
/// compared for a whole row at once, in plain loops the compiler can turn
/// into instructions that work on several pixels each.
struct Extrema {
    /// For each column, the largest and the smallest of its nine pixels: this
    /// row and the ones above and below it, in the three layers.
    largest: Vec<f32>,
    smallest: Vec<f32>,
}

impl Extrema {
    fn new(width: usize) -> Self {
        Self {
            largest: vec![0.0; width],
            smallest: vec![0.0; width],
        }
    }

    /// Put the places along row `y` of the middle layer in `found`, from left
    /// to right, leaving out the image's border and values up to `threshold`.
    fn of_row(
        &mut self,
        layers: [Difference; 3],
        y: usize,
        threshold: f32,
        found: &mut Vec<usize>,
    ) {
        let width = self.largest.len();
        self.largest.fill(f32::NEG_INFINITY);
        self.smallest.fill(f32::INFINITY);
        for layer in layers {
            for y in y - 1..=y + 1 {
                let columns = self.largest.iter_mut().zip(&mut self.smallest);
                for ((largest, smallest), value) in columns.zip(layer.row(y)) {
                    // Not `f32::max`: its rule for "not a number" costs time,
                    // and no pixel is one.
                    *largest = if value > *largest { value } else { *largest };
                    *smallest = if value < *smallest { value } else { *smallest };
                }
            }
        }
        found.clear();
        let inside = BORDER..width - BORDER;
        for (x, value) in layers[1]
            .row(y)
            .enumerate()
            .take(inside.end)
            .skip(inside.start)
        {
            // The pixel is among its own neighbours here, which changes nothing.
            let beside = x - 1..=x + 1;
            let extreme = if value > 0.0 {
                self.largest[beside].iter().all(|&other| value >= other)
            } else {
                self.smallest[beside].iter().all(|&other| value <= other)
            };
            if extreme && value.abs() > threshold {
                found.push(x);
            }
        }
    }
}

fn solve3(mut m: [[f32; 4]; 3]) -> Option<[f32; 3]> {
    for i in 0..3 {
        let pivot = (i..3).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
        if m[pivot][i].abs() < 1e-12 {
            return None;
        }
        m.swap(i, pivot);
        for row in i + 1..3 {
            let factor = m[row][i] / m[i][i];
            let pivot_row = m[i];
            for (value, &above) in m[row].iter_mut().zip(&pivot_row).skip(i) {
                *value -= factor * above;
            }
        }
    }
    let mut x = [0f32; 3];
    for i in (0..3).rev() {
        let rest: f32 = (i + 1..3).map(|j| m[i][j] * x[j]).sum();
        x[i] = (m[i][3] - rest) / m[i][i];
    }
    Some(x)
}

/// Move an extremum to where the fitted parabola peaks, and drop weak and
/// edge-like ones.
fn refine(
    octave: &Octave,
    octave_index: usize,
    mut layer: usize,
    mut x: usize,
    mut y: usize,
    contrast: f32,
) -> Option<KeyPoint> {
    const SCALE: f32 = 1.0 / 255.0;
    let mut settled = None;
    for _ in 0..5 {
        let [before, here, after] = [
            octave.difference(layer - 1),
            octave.difference(layer),
            octave.difference(layer + 1),
        ];
        let half = SCALE * 0.5;
        let quarter = SCALE * 0.25;
        let centre = here.at(x, y);
        let dx = (here.at(x + 1, y) - here.at(x - 1, y)) * half;
        let dy = (here.at(x, y + 1) - here.at(x, y - 1)) * half;
        let ds = (after.at(x, y) - before.at(x, y)) * half;
        let dxx = (here.at(x + 1, y) + here.at(x - 1, y) - 2.0 * centre) * SCALE;
        let dyy = (here.at(x, y + 1) + here.at(x, y - 1) - 2.0 * centre) * SCALE;
        let dss = (after.at(x, y) + before.at(x, y) - 2.0 * centre) * SCALE;
        let dxy = (here.at(x + 1, y + 1) - here.at(x - 1, y + 1) - here.at(x + 1, y - 1)
            + here.at(x - 1, y - 1))
            * quarter;
        let dxs = (after.at(x + 1, y) - after.at(x - 1, y) - before.at(x + 1, y)
            + before.at(x - 1, y))
            * quarter;
        let dys = (after.at(x, y + 1) - after.at(x, y - 1) - before.at(x, y + 1)
            + before.at(x, y - 1))
            * quarter;
        let solved = solve3([
            [dxx, dxy, dxs, -dx],
            [dxy, dyy, dys, -dy],
            [dxs, dys, dss, -ds],
        ])
        .unwrap_or([0.0; 3]);
        if solved.iter().all(|v| v.abs() < 0.5) {
            let response =
                centre * SCALE + 0.5 * (dx * solved[0] + dy * solved[1] + ds * solved[2]);
            settled = Some((solved, response, dxx, dyy, dxy));
            break;
        }
        if solved.iter().any(|v| !v.is_finite() || v.abs() > 1e6) {
            return None;
        }
        let moved_x = x as isize + solved[0].round() as isize;
        let moved_y = y as isize + solved[1].round() as isize;
        let moved_layer = layer as isize + solved[2].round() as isize;
        if moved_layer < 1
            || moved_layer > LAYERS as isize
            || moved_x < BORDER as isize
            || moved_x >= (octave.blurred[0].width - BORDER) as isize
            || moved_y < BORDER as isize
            || moved_y >= (octave.blurred[0].height - BORDER) as isize
        {
            return None;
        }
        (x, y, layer) = (moved_x as usize, moved_y as usize, moved_layer as usize);
    }
    let (offset, response, dxx, dyy, dxy) = settled?;
    if response.abs() * (LAYERS as f32) < contrast {
        return None;
    }
    let trace = dxx + dyy;
    let determinant = dxx * dyy - dxy * dxy;
    if determinant <= 0.0
        || trace * trace * EDGE_THRESHOLD >= (EDGE_THRESHOLD + 1.0).powi(2) * determinant
    {
        return None;
    }
    Some(KeyPoint {
        x: x as f32 + offset[0],
        y: y as f32 + offset[1],
        scale: SIGMA * 2f32.powf((layer as f32 + offset[2]) / LAYERS as f32),
        angle: 0.0,
        response: response.abs(),
        octave: octave_index,
        layer,
    })
}

/// Degrees in `0..360`, as OpenCV's `fastAtan2`.
fn degrees(y: f32, x: f32) -> f32 {
    let angle = y.atan2(x).to_degrees();
    if angle < 0.0 { angle + 360.0 } else { angle }
}

/// The main directions of the gradient around a point.
fn orientations(image: &Plane, point: &KeyPoint) -> Vec<f32> {
    let sigma = 1.5 * point.scale;
    let radius = (3.0 * sigma).round() as isize;
    let (cx, cy) = (point.x.round() as isize, point.y.round() as isize);
    let factor = -1.0 / (2.0 * sigma * sigma);
    let mut raw = [0f32; BINS];
    for dy in -radius..=radius {
        let y = cy + dy;
        if y <= 0 || y >= image.height as isize - 1 {
            continue;
        }
        for dx in -radius..=radius {
            let x = cx + dx;
            if x <= 0 || x >= image.width as isize - 1 {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            let gx = image.at(x + 1, y) - image.at(x - 1, y);
            let gy = image.at(x, y - 1) - image.at(x, y + 1);
            let weight = ((dx * dx + dy * dy) as f32 * factor).exp();
            let bin = (degrees(gy, gx) * BINS as f32 / 360.0).round() as usize % BINS;
            raw[bin] += weight * (gx * gx + gy * gy).sqrt();
        }
    }
    let at = |i: isize| raw[i.rem_euclid(BINS as isize) as usize];
    let smooth: Vec<f32> = (0..BINS as isize)
        .map(|i| {
            (at(i - 2) + at(i + 2)) / 16.0
                + (at(i - 1) + at(i + 1)) * 4.0 / 16.0
                + at(i) * 6.0 / 16.0
        })
        .collect();
    let largest = smooth.iter().copied().fold(0.0, f32::max);
    let mut found = Vec::new();
    for i in 0..BINS {
        let left = smooth[(i + BINS - 1) % BINS];
        let right = smooth[(i + 1) % BINS];
        let value = smooth[i];
        if value > left && value > right && value >= 0.8 * largest {
            let peak = i as f32 + 0.5 * (left - right) / (left - 2.0 * value + right);
            let angle = 360.0 - peak.rem_euclid(BINS as f32) * 360.0 / BINS as f32;
            found.push(if (angle - 360.0).abs() < 1e-6 {
                0.0
            } else {
                angle
            });
        }
    }
    found
}

fn describe(image: &Plane, point: &KeyPoint) -> [u8; DESCRIPTOR] {
    let mut angle = 360.0 - point.angle;
    if (angle - 360.0).abs() < 1e-6 {
        angle = 0.0;
    }
    let width = 3.0 * point.scale;
    let diagonal = ((image.width * image.width + image.height * image.height) as f32).sqrt();
    let radius = (width * 2f32.sqrt() * (CELLS as f32 + 1.0) * 0.5)
        .min(diagonal)
        .round() as isize;
    let (sin, cos) = (angle * PI / 180.0).sin_cos();
    let (sin, cos) = (sin / width, cos / width);
    let (cx, cy) = (point.x.round() as isize, point.y.round() as isize);
    let spread = -1.0 / (CELLS as f32 * CELLS as f32 * 0.5);
    // One cell of margin all round, so the spreading never leaves the array.
    const SIDE: usize = CELLS + 2;
    let mut histogram = [0f32; SIDE * SIDE * (ANGLES + 2)];
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let column = dx as f32 * cos - dy as f32 * sin;
            let row = dx as f32 * sin + dy as f32 * cos;
            let row_bin = row + CELLS as f32 / 2.0 - 0.5;
            let column_bin = column + CELLS as f32 / 2.0 - 0.5;
            let (x, y) = (cx + dx, cy + dy);
            if row_bin <= -1.0
                || row_bin >= CELLS as f32
                || column_bin <= -1.0
                || column_bin >= CELLS as f32
                || x <= 0
                || x >= image.width as isize - 1
                || y <= 0
                || y >= image.height as isize - 1
            {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            let gx = image.at(x + 1, y) - image.at(x - 1, y);
            let gy = image.at(x, y - 1) - image.at(x, y + 1);
            let weight = ((column * column + row * row) * spread).exp();
            let magnitude = (gx * gx + gy * gy).sqrt() * weight;
            let angle_bin = (degrees(gy, gx) - angle) * ANGLES as f32 / 360.0;
            let (r0, c0, a0) = (row_bin.floor(), column_bin.floor(), angle_bin.floor());
            let (fr, fc, fa) = (row_bin - r0, column_bin - c0, angle_bin - a0);
            let a0 = (a0 as isize).rem_euclid(ANGLES as isize) as usize;
            let (r0, c0) = ((r0 as isize + 1) as usize, (c0 as isize + 1) as usize);
            for (r, wr) in [(r0, 1.0 - fr), (r0 + 1, fr)] {
                for (c, wc) in [(c0, 1.0 - fc), (c0 + 1, fc)] {
                    let start = (r * SIDE + c) * (ANGLES + 2);
                    let value = magnitude * wr * wc;
                    histogram[start + a0] += value * (1.0 - fa);
                    histogram[start + a0 + 1] += value * fa;
                }
            }
        }
    }
    let mut values = [0f32; DESCRIPTOR];
    for r in 0..CELLS {
        for c in 0..CELLS {
            let start = ((r + 1) * SIDE + c + 1) * (ANGLES + 2);
            let cell = &mut values[(r * CELLS + c) * ANGLES..][..ANGLES];
            cell.copy_from_slice(&histogram[start..start + ANGLES]);
            cell[0] += histogram[start + ANGLES];
        }
    }
    let norm = |values: &[f32]| values.iter().map(|v| v * v).sum::<f32>().sqrt();
    let limit = norm(&values) * 0.2;
    values.iter_mut().for_each(|v| *v = v.min(limit));
    let scale = 512.0 / norm(&values).max(f32::EPSILON);
    values.map(|v| (v * scale).round().clamp(0.0, 255.0) as u8)
}

/// The `limit` strongest features of an image.
pub fn features(image: &Gray, limit: usize, contrast: f32) -> Vec<Feature> {
    if image.width < 16 || image.height < 16 {
        return Vec::new();
    }
    let octaves = pyramid(image);
    let threshold = (0.5 * contrast / LAYERS as f32 * 255.0).floor();
    let mut points: Vec<KeyPoint> = Vec::new();
    for (index, octave) in octaves.iter().enumerate() {
        for layer in 1..=LAYERS {
            let layers = [
                octave.difference(layer - 1),
                octave.difference(layer),
                octave.difference(layer + 1),
            ];
            let mut extrema = Extrema::new(octave.blurred[0].width);
            let mut found = Vec::new();
            for y in BORDER..octave.blurred[0].height - BORDER {
                extrema.of_row(layers, y, threshold, &mut found);
                for &x in &found {
                    let Some(point) = refine(octave, index, layer, x, y, contrast) else {
                        continue;
                    };
                    for angle in orientations(&octave.blurred[point.layer], &point) {
                        points.push(KeyPoint { angle, ..point });
                    }
                }
            }
        }
    }
    let place = |p: &KeyPoint| {
        let scale = (1usize << p.octave) as f32;
        (p.x * scale, p.y * scale, p.scale * scale)
    };
    // Two extrema can settle on one point; keep it once.
    points.sort_by(|a, b| {
        let (ka, kb) = (place(a), place(b));
        ka.0.total_cmp(&kb.0)
            .then(ka.1.total_cmp(&kb.1))
            .then(kb.2.total_cmp(&ka.2))
            .then(a.angle.total_cmp(&b.angle))
    });
    points.dedup_by(|a, b| place(a) == place(b) && a.angle == b.angle);
    points.sort_by(|a, b| b.response.total_cmp(&a.response));
    if points.len() > limit {
        let last = points[limit - 1].response;
        points.retain(|p| p.response >= last);
    }
    points
        .iter()
        .map(|point| {
            // The base image is twice the original's size.
            let (x, y, _) = place(point);
            Feature {
                x: x / 2.0,
                y: y / 2.0,
                descriptor: describe(&octaves[point.octave].blurred[point.layer], point),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of made-up pixels between 0 and 255, the same every time.
    fn noise(width: usize, height: usize) -> Plane {
        let mut seed = 7u32;
        let data = (0..width * height)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as f32
            })
            .collect();
        Plane {
            width,
            height,
            data,
        }
    }

    /// The fast blur gives what its definition gives, to the last bit, also
    /// for pictures smaller than the kernel.
    #[test]
    fn blurring_adds_up_every_weight_in_order() {
        for (width, height) in [(61, 43), (16, 5), (3, 40), (40, 1)] {
            let image = noise(width, height);
            let kernel = kernel(1.9);
            let radius = kernel.len() as isize / 2;
            let sum = |at: &dyn Fn(isize) -> f32| {
                let weights = (-radius..).zip(&kernel);
                weights.fold(0.0, |sum, (step, &weight)| sum + weight * at(step))
            };
            let mut across = image.clone();
            let mut both = image.clone();
            for (i, value) in across.data.iter_mut().enumerate() {
                let (x, y) = (i % width, i / width);
                *value = sum(&|step| image.at(mirror(x as isize + step, width), y));
            }
            for (i, value) in both.data.iter_mut().enumerate() {
                let (x, y) = (i % width, i / width);
                *value = sum(&|step| across.at(x, mirror(y as isize + step, height)));
            }
            assert_eq!(blur(&image, 1.9).data, both.data, "{width} x {height}");
        }
    }

    /// A row's extrema are the pixels no neighbour in the three layers beats.
    #[test]
    fn extrema_are_the_largest_or_smallest_of_their_neighbours() {
        // The middle layer is the strongest, so some of its pixels stand out.
        let layers = [0.8, 1.5, 1.0].map(|strength| {
            let mut layer = blur(&noise(70, 30), 1.4);
            layer
                .data
                .iter_mut()
                .for_each(|v| *v = (*v - 128.0) * strength);
            layer
        });
        // With nothing to take away, a difference is the layer itself.
        let nothing = Plane {
            data: vec![0.0; 70 * 30],
            ..layers[0].clone()
        };
        let layers = [0, 1, 2].map(|layer| Difference {
            more: &layers[layer],
            less: &nothing,
        });
        let mut extrema = Extrema::new(70);
        let mut found = Vec::new();
        let mut count = 0;
        for y in BORDER..30 - BORDER {
            extrema.of_row(layers, y, 1.0, &mut found);
            let expected: Vec<usize> = (BORDER..70 - BORDER)
                .filter(|&x| {
                    let value = layers[1].at(x, y);
                    let none_beats = layers.iter().all(|layer| {
                        (y - 1..=y + 1).all(|y| {
                            (x - 1..=x + 1).all(|x| {
                                let other = layer.at(x, y);
                                if value > 0.0 {
                                    value >= other
                                } else {
                                    value <= other
                                }
                            })
                        })
                    });
                    value.abs() > 1.0 && none_beats
                })
                .collect();
            assert_eq!(found, expected, "row {y}");
            count += found.len();
        }
        assert!(count > 0, "the picture has extrema");
    }
}
