//! Reading printed or typed text from a picture, with PaddleOCR's PP-OCRv6
//! models run by `rten`. The steps and their numbers follow
//! RapidOCR 3.9.
//!
//! First the detector marks where text is; each marked area becomes a
//! (turned) box; then the recognizer reads each box as one line.

use crate::Rgb;
use crate::align::{Matrix, apply, quad_to_quad};
use crate::mask::{Mask, Rectangle};
use rten::{Model, ModelOptions};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};
use std::sync::OnceLock;

static DETECTOR: &[u8] = include_bytes!("../../../assets/models/PP-OCRv6_det_small.onnx");
static RECOGNIZER: &[u8] = include_bytes!("../../../assets/models/PP-OCRv6_rec_small.onnx");

/// The detector wants sides of at least this, and multiples of [`STEP`].
const DETECT_SIDE: usize = 736;
const LARGEST_SIDE: usize = 2000;
const STEP: f64 = 32.0;
const TEXT_LEVEL: f32 = 0.3;
const BOX_SCORE: f64 = 0.3;
/// How far a text area is grown: the detector marks only its core.
const GROWTH: f64 = 1.6;
const LINE_HEIGHT: usize = 48;
const LEAST_WIDTH_RATIO: f64 = 320.0 / 48.0;
const BATCH: usize = 6;
/// Lines read less surely than this are dropped.
const TEXT_SCORE: f32 = 0.5;

/// Why a picture could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadError(pub String);

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the text reader failed: {}", self.0)
    }
}

impl std::error::Error for ReadError {}

fn failed(e: impl std::fmt::Display) -> ReadError {
    ReadError(e.to_string())
}

/// A rectangle in the picture's pixels: left, top, right, bottom.
pub type TextBox = [f64; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct ReadWord {
    pub text: String,
    /// Where it starts in its line's text, in bytes.
    pub start: usize,
    pub bounds: TextBox,
}

/// A line of text read from a picture.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadLine {
    pub text: String,
    pub bounds: TextBox,
    /// From 0 to 1.
    pub score: f32,
    pub words: Vec<ReadWord>,
}

struct Reader {
    detector: Model,
    recognizer: Model,
    /// What each of the recognizer's classes means, after the first
    /// ("nothing here").
    characters: Vec<String>,
}

/// The models, loaded once. This takes a moment and stays in memory.
fn reader() -> Result<&'static Reader, ReadError> {
    static READER: OnceLock<Result<Reader, ReadError>> = OnceLock::new();
    READER
        .get_or_init(|| {
            let load = |bytes: &'static [u8]| {
                ModelOptions::with_all_ops()
                    .load_static_slice(bytes)
                    .map_err(failed)
            };
            let recognizer = load(RECOGNIZER)?;
            let characters = recognizer
                .metadata()
                .fields()
                .find(|(field, _)| *field == "character")
                .map(|(_, list)| {
                    list.lines()
                        .map(str::to_string)
                        .chain([" ".into()])
                        .collect()
                })
                .ok_or_else(|| failed("the model has no list of characters"))?;
            Ok(Reader {
                detector: load(DETECTOR)?,
                recognizer,
                characters,
            })
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// How many of a page's longest lines are read to tell which way up it is.
const TURN_LINES: usize = 8;
/// How many lines near the top and bottom edge are read.
const MARGIN_LINES: usize = 8;
/// How far from the top or bottom edge a page number is looked for, as a share
/// of the page.
const MARGIN: f64 = 0.12;
/// The fewest characters, each counted by how surely it was read, that say
/// which way up a page is.
const TURN_EVIDENCE: f32 = 12.0;
/// How many times more than the other way up the best way must read.
const TURN_LEAD: f32 = 1.5;

/// What a page's text says about how it lies.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageText {
    /// How far to turn the page clockwise to read it: 0, 90, 180 or 270.
    /// `None` when too little could be read to say.
    pub turn: Option<u16>,
    /// The lines near its top and bottom edge once turned, where page numbers
    /// are printed.
    pub margins: Vec<String>,
}

/// Tell which way up a page is, and read the lines at its top and bottom.
/// Only a few lines are read, so this is much faster than [`read_text`].
pub fn page_text(image: &Rgb) -> Result<PageText, ReadError> {
    let mut found = PageText::default();
    if image.width == 0 || image.height == 0 {
        return Ok(found);
    }
    let reader = reader()?;
    let smaller =
        fitted(image.width, image.height).map(|(width, height)| resized(image, width, height));
    let work = smaller.as_ref().unwrap_or(image);
    let quads = reader.detect(work)?;
    let sides = |quad: &Quad| (length(quad[0], quad[1]), length(quad[0], quad[3]));
    // A short word may be as tall as it is wide: only clear lines say which
    // way the text runs.
    let mut long: Vec<&Quad> = quads
        .iter()
        .filter(|quad| {
            let (across, down) = sides(quad);
            across.max(down) >= 2.0 * across.min(down)
        })
        .collect();
    long.sort_by(|a, b| {
        let longest = |quad: &Quad| sides(quad).0.max(sides(quad).1);
        longest(b).total_cmp(&longest(a))
    });
    long.truncate(TURN_LINES);
    let (lying, standing): (Vec<Quad>, Vec<Quad>) = long
        .into_iter()
        .partition(|quad| sides(quad).0 > sides(quad).1);
    let sideways = standing.len() > lying.len();
    let chosen = if sideways { standing } else { lying };
    if chosen.is_empty() {
        return Ok(found);
    }
    let (right, bottom) = (work.width as f64 - 1.0, work.height as f64 - 1.0);
    let flipped = |quads: &[Quad]| -> Vec<Quad> {
        quads
            .iter()
            .map(|quad| clockwise(quad.map(|[x, y]| [right - x, bottom - y])))
            .collect()
    };
    let turned_around = work.upside_down();
    let evidence = |lines: Vec<ReadLine>| -> f32 {
        lines
            .iter()
            .map(|line| {
                line.text.chars().filter(|c| c.is_alphanumeric()).count() as f32 * line.score
            })
            .sum()
    };
    let as_is = evidence(reader.lines(work, &chosen, [1.0; 2])?);
    let around = evidence(reader.lines(&turned_around, &flipped(&chosen), [1.0; 2])?);
    if as_is.max(around) < TURN_EVIDENCE || as_is.max(around) < TURN_LEAD * as_is.min(around) {
        return Ok(found);
    }
    let upright = as_is > around;
    // The recognizer gets a standing line turned a quarter to the left, so
    // one that reads as it is needs that turn: 270 degrees clockwise.
    let turn = match (sideways, upright) {
        (false, true) => 0,
        (false, false) => 180,
        (true, true) => 270,
        (true, false) => 90,
    };
    found.turn = Some(turn);
    // How far down the turned page a line is, from 0 to 1.
    let down = |quad: &Quad| {
        let (x, y) = (
            quad.iter().map(|corner| corner[0]).sum::<f64>() / 4.0 / work.width as f64,
            quad.iter().map(|corner| corner[1]).sum::<f64>() / 4.0 / work.height as f64,
        );
        match turn {
            90 => x,
            180 => 1.0 - y,
            270 => 1.0 - x,
            _ => y,
        }
    };
    let mut edge: Vec<Quad> = quads
        .iter()
        .filter(|quad| !(MARGIN..=1.0 - MARGIN).contains(&down(quad)))
        .copied()
        .collect();
    // The lines nearest an edge first: that is where a page number is.
    edge.sort_by(|a, b| {
        let near = |quad: &Quad| down(quad).min(1.0 - down(quad));
        near(a).total_cmp(&near(b))
    });
    edge.truncate(MARGIN_LINES);
    let lines = if upright {
        reader.lines(work, &edge, [1.0; 2])?
    } else {
        reader.lines(&turned_around, &flipped(&edge), [1.0; 2])?
    };
    found.margins = lines.into_iter().map(|line| line.text).collect();
    Ok(found)
}

/// Read the lines of text in a picture, from the top, left to right.
pub fn read_text(image: &Rgb) -> Result<Vec<ReadLine>, ReadError> {
    let [upright, _] = read(image, false)?;
    Ok(upright)
}

/// Read a picture as it is and upside down; the second lines lie where they
/// are in the picture turned around. Much faster than reading both: where
/// text is, is looked for once.
pub fn read_both_ways(image: &Rgb) -> Result<[Vec<ReadLine>; 2], ReadError> {
    read(image, true)
}

fn read(image: &Rgb, both_ways: bool) -> Result<[Vec<ReadLine>; 2], ReadError> {
    if image.width == 0 || image.height == 0 {
        return Ok([Vec::new(), Vec::new()]);
    }
    let reader = reader()?;
    let smaller =
        fitted(image.width, image.height).map(|(width, height)| resized(image, width, height));
    let work = smaller.as_ref().unwrap_or(image);
    let quads = reader.detect(work)?;
    let scale = [
        image.width as f64 / work.width as f64,
        image.height as f64 / work.height as f64,
    ];
    let upright = reader.lines(work, &quads, scale)?;
    if !both_ways {
        return Ok([upright, Vec::new()]);
    }
    let (right, bottom) = (work.width as f64 - 1.0, work.height as f64 - 1.0);
    let turned = in_reading_order(
        quads
            .iter()
            .map(|quad| clockwise(quad.map(|[x, y]| [right - x, bottom - y])))
            .collect(),
    );
    Ok([upright, reader.lines(&work.upside_down(), &turned, scale)?])
}

/// The size a picture is shrunk to when it is too large to read as it is.
fn fitted(width: usize, height: usize) -> Option<(usize, usize)> {
    let largest = width.max(height);
    (largest > LARGEST_SIDE).then(|| {
        let ratio = LARGEST_SIDE as f64 / largest as f64;
        (stepped(width, ratio), stepped(height, ratio))
    })
}

fn stepped(side: usize, ratio: f64) -> usize {
    let side = (side as f64 * ratio).floor();
    ((side / STEP).round_ties_even().max(1.0) * STEP) as usize
}

/// Resize, each pixel mixed from the four nearest.
fn resized(image: &Rgb, width: usize, height: usize) -> Rgb {
    let places = |from: usize, to: usize| -> Vec<(usize, usize, f32)> {
        let scale = from as f64 / to as f64;
        (0..to)
            .map(|i| {
                let at = ((i as f64 + 0.5) * scale - 0.5).clamp(0.0, from as f64 - 1.0);
                let first = at.floor() as usize;
                (first, (first + 1).min(from - 1), at.fract() as f32)
            })
            .collect()
    };
    let columns = places(image.width, width);
    let mut data = Vec::with_capacity(width * height * 3);
    for (top, bottom, down) in places(image.height, height) {
        for &(left, right, across) in &columns {
            for channel in 0..3 {
                let at =
                    |x: usize, y: usize| f32::from(image.data[(y * image.width + x) * 3 + channel]);
                let upper = at(left, top) * (1.0 - across) + at(right, top) * across;
                let lower = at(left, bottom) * (1.0 - across) + at(right, bottom) * across;
                data.push((upper * (1.0 - down) + lower * down).round() as u8);
            }
        }
    }
    Rgb {
        width,
        height,
        data,
    }
}

type Quad = [[f64; 2]; 4];

/// The upright rectangle around four corners.
fn around(quad: &Quad) -> TextBox {
    let pick = |axis: usize, best: fn(f64, f64) -> f64| {
        quad.iter()
            .map(|corner| corner[axis])
            .reduce(best)
            .unwrap_or_default()
    };
    [
        pick(0, f64::min),
        pick(1, f64::min),
        pick(0, f64::max),
        pick(1, f64::max),
    ]
}

fn length(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Reader {
    /// Where text is: corners from the top left, clockwise.
    fn detect(&self, image: &Rgb) -> Result<Vec<Quad>, ReadError> {
        let shortest = image.width.min(image.height);
        let ratio = (DETECT_SIDE as f64 / shortest as f64).max(1.0);
        let (width, height) = (stepped(image.width, ratio), stepped(image.height, ratio));
        let input = resized(image, width, height);
        let mut tensor = NdTensor::<f32, 4>::zeros([1, 3, height, width]);
        fill(&mut tensor, 0, &input);
        let output: Tensor<f32> = self
            .detector
            .run_one(tensor.view().into(), None)
            .map_err(failed)?
            .try_into()
            .map_err(failed)?;
        let heat: Vec<f32> = output.iter().copied().collect();
        if heat.len() != width * height {
            return Err(failed("the detector answered in an unknown shape"));
        }
        let marked = Mask {
            width,
            height,
            data: heat.iter().map(|&value| value > TEXT_LEVEL).collect(),
        }
        .grown(1, 0);
        let found = marked.areas(true);
        let mut quads: Vec<Quad> = Vec::new();
        for (index, area) in found.areas.iter().enumerate() {
            let shape = Mask::of_area(&found, width, index);
            let Some(mut core) = shape.smallest_rectangle() else {
                continue;
            };
            core.center[0] += area.left as f64;
            core.center[1] += area.top as f64;
            let [a, b] = core.size;
            if a.min(b) < 3.0 || mean_inside(&heat, width, height, &core) < BOX_SCORE {
                continue;
            }
            let grow = 2.0 * (a * b * GROWTH / (2.0 * (a + b)));
            let whole = Rectangle {
                size: [a + grow, b + grow],
                ..core
            };
            let quad = clockwise(whole.corners().map(|[x, y]| {
                let place = |at: f64, from: usize, to: usize| {
                    (at / from as f64 * to as f64)
                        .round_ties_even()
                        .clamp(0.0, to as f64 - 1.0)
                };
                [place(x, width, image.width), place(y, height, image.height)]
            }));
            if length(quad[0], quad[1]).floor() > 3.0 && length(quad[0], quad[3]).floor() > 3.0 {
                quads.push(quad);
            }
        }
        Ok(in_reading_order(quads))
    }

    /// What is written in these places, in `image` scaled by `scale`.
    fn lines(
        &self,
        image: &Rgb,
        quads: &[Quad],
        scale: [f64; 2],
    ) -> Result<Vec<ReadLine>, ReadError> {
        let pieces: Vec<Piece> = quads
            .iter()
            .filter_map(|quad| Piece::cut(image, *quad))
            .collect();
        let texts = self.recognize(&pieces)?;
        let scaled = |[left, top, right, bottom]: TextBox| {
            [
                left * scale[0],
                top * scale[1],
                right * scale[0],
                bottom * scale[1],
            ]
        };
        Ok(pieces
            .iter()
            .zip(texts)
            .filter(|(_, text)| !text.text.trim().is_empty() && text.score >= TEXT_SCORE)
            .map(|(piece, text)| ReadLine {
                bounds: scaled(around(&piece.quad)),
                score: text.score,
                words: piece
                    .words(&text)
                    .into_iter()
                    .map(|word| ReadWord {
                        bounds: scaled(word.bounds),
                        ..word
                    })
                    .collect(),
                text: text.text,
            })
            .collect())
    }

    fn recognize(&self, pieces: &[Piece]) -> Result<Vec<Text>, ReadError> {
        let ratio = |index: usize| {
            let image = &pieces[index].image;
            image.width as f64 / image.height as f64
        };
        // Lines of like length are read together.
        let mut order: Vec<usize> = (0..pieces.len()).collect();
        order.sort_by(|&a, &b| ratio(a).total_cmp(&ratio(b)));
        let mut texts = vec![Text::default(); pieces.len()];
        for batch in order.chunks(BATCH) {
            let widest = batch
                .iter()
                .map(|&index| ratio(index))
                .fold(LEAST_WIDTH_RATIO, f64::max);
            let width = (LINE_HEIGHT as f64 * widest) as usize;
            let mut tensor = NdTensor::<f32, 4>::zeros([batch.len(), 3, LINE_HEIGHT, width]);
            for (place, &index) in batch.iter().enumerate() {
                let wanted = ((LINE_HEIGHT as f64 * ratio(index)).ceil() as usize).clamp(1, width);
                fill(
                    &mut tensor,
                    place,
                    &resized(&pieces[index].image, wanted, LINE_HEIGHT),
                );
            }
            let output: Tensor<f32> = self
                .recognizer
                .run_one(tensor.view().into(), None)
                .map_err(failed)?
                .try_into()
                .map_err(failed)?;
            let &[lines, steps, classes] = output.shape() else {
                return Err(failed("the recognizer answered in an unknown shape"));
            };
            if lines != batch.len() || classes != self.characters.len() + 1 {
                return Err(failed("the recognizer does not fit its list of characters"));
            }
            let scores: Vec<f32> = output.iter().copied().collect();
            for (&index, line) in batch.iter().zip(scores.chunks(steps * classes)) {
                texts[index] = self.decode(line, classes);
                texts[index].steps = steps as f64 * ratio(index) / widest;
            }
        }
        Ok(texts)
    }

    /// The best character of each step, with repeats and gaps left out.
    fn decode(&self, scores: &[f32], classes: usize) -> Text {
        let mut text = Text::default();
        let mut last = 0;
        let mut total = 0.0;
        for (step, scores) in scores.chunks(classes).enumerate() {
            let (class, score) =
                scores
                    .iter()
                    .enumerate()
                    .fold((0, f32::MIN), |best, (class, &score)| {
                        if score > best.1 { (class, score) } else { best }
                    });
            if class != 0 && class != last {
                text.characters.push((text.text.len(), step));
                text.text.push_str(&self.characters[class - 1]);
                total += score;
            }
            last = class;
        }
        if !text.characters.is_empty() {
            text.score = total / text.characters.len() as f32;
        }
        text
    }
}

/// Put a picture in a batch, its values from -1 to 1.
fn fill(tensor: &mut NdTensor<f32, 4>, place: usize, image: &Rgb) {
    let [_, _, height, width] = tensor.shape();
    let Some(data) = tensor.data_mut() else {
        return;
    };
    for (index, pixel) in image.data.as_chunks::<3>().0.iter().enumerate() {
        let (x, y) = (index % image.width, index / image.width);
        for (channel, &value) in pixel.iter().enumerate() {
            data[((place * 3 + channel) * height + y) * width + x] = f32::from(value) / 127.5 - 1.0;
        }
    }
}

/// The mean of `heat` inside a turned rectangle.
fn mean_inside(heat: &[f32], width: usize, height: usize, shape: &Rectangle) -> f64 {
    let [left, top, right, bottom] = around(&shape.corners());
    let (mut sum, mut count) = (0.0, 0u32);
    for y in top.max(0.0) as usize..=(bottom.ceil() as usize).min(height - 1) {
        for x in left.max(0.0) as usize..=(right.ceil() as usize).min(width - 1) {
            let (dx, dy) = (x as f64 - shape.center[0], y as f64 - shape.center[1]);
            let along = dx * shape.along[0] + dy * shape.along[1];
            let across = dy * shape.along[0] - dx * shape.along[1];
            if along.abs() <= shape.size[0] / 2.0 + 0.5 && across.abs() <= shape.size[1] / 2.0 + 0.5
            {
                sum += f64::from(heat[y * width + x]);
                count += 1;
            }
        }
    }
    sum / f64::from(count.max(1))
}

/// Corners from the top left, clockwise.
fn clockwise(mut corners: Quad) -> Quad {
    corners.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let [mut a, mut b, mut c, mut d] = corners;
    if a[1] > b[1] {
        std::mem::swap(&mut a, &mut b);
    }
    if c[1] > d[1] {
        std::mem::swap(&mut c, &mut d);
    }
    [a, c, d, b]
}

/// From the top; boxes starting at about the same height, from the left.
fn in_reading_order(mut quads: Vec<Quad>) -> Vec<Quad> {
    quads.sort_by(|a, b| a[0][1].total_cmp(&b[0][1]));
    let mut row = 0;
    let mut last = f64::MIN;
    let mut placed: Vec<(usize, Quad)> = quads
        .into_iter()
        .map(|quad| {
            row += usize::from(quad[0][1] - last >= 10.0);
            last = quad[0][1];
            (row, quad)
        })
        .collect();
    placed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1[0][0].total_cmp(&b.1[0][0])));
    placed.into_iter().map(|(_, quad)| quad).collect()
}

/// What the recognizer read in one piece.
#[derive(Debug, Clone, Default)]
struct Text {
    text: String,
    score: f32,
    /// Each character's place in the text and the step it was read at.
    characters: Vec<(usize, usize)>,
    /// How many steps the piece itself took, without the padding.
    steps: f64,
}

/// One line of text cut out of the picture and laid straight.
struct Piece {
    quad: Quad,
    image: Rgb,
    /// From the straight piece back to the picture.
    back: Matrix,
    /// Text running up or down the page, turned to be read.
    turned: bool,
}

impl Piece {
    fn cut(image: &Rgb, quad: Quad) -> Option<Self> {
        let width = length(quad[0], quad[1]).max(length(quad[2], quad[3])) as usize;
        let height = length(quad[0], quad[3]).max(length(quad[1], quad[2])) as usize;
        if width == 0 || height == 0 {
            return None;
        }
        let (w, h) = (width as f64, height as f64);
        let back = quad_to_quad([[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], quad)?;
        let mut straight = Rgb::filled(width, height, [255; 3]);
        for y in 0..height {
            for x in 0..width {
                let at = apply(&back, [x as f64, y as f64]);
                let pixel = sampled(image, at);
                straight.data[(y * width + x) * 3..][..3].copy_from_slice(&pixel);
            }
        }
        let turned = h / w >= 1.5;
        if turned {
            // A quarter turn to the left.
            let mut lying = Rgb::filled(height, width, [255; 3]);
            for y in 0..width {
                for x in 0..height {
                    let from = (x * width + (width - 1 - y)) * 3;
                    let pixel: [u8; 3] = std::array::from_fn(|i| straight.data[from + i]);
                    lying.data[(y * height + x) * 3..][..3].copy_from_slice(&pixel);
                }
            }
            straight = lying;
        }
        Some(Self {
            quad,
            image: straight,
            back,
            turned,
        })
    }

    /// The words read in the piece, each where it is in the picture.
    fn words(&self, text: &Text) -> Vec<ReadWord> {
        if text.steps <= 0.0 {
            return Vec::new();
        }
        let width = self.image.width as f64;
        let step = width / text.steps;
        // A word ends at a space and at a wide gap.
        let mut words: Vec<Vec<(usize, usize)>> = Vec::new();
        let mut previous: Option<usize> = None;
        let mut open = false;
        for &(start, at) in &text.characters {
            let character = text.text[start..].chars().next().unwrap_or(' ');
            let gap = previous.map_or(0, |last| at - last);
            previous = Some(at);
            if character.is_whitespace() {
                open = false;
                continue;
            }
            if !open || gap > 5 {
                words.push(Vec::new());
            }
            open = true;
            if let Some(word) = words.last_mut() {
                word.push((start, at));
            }
        }
        // How wide a character is, from the words with more than one.
        let widths: Vec<f64> = words
            .iter()
            .filter(|word| word.len() > 1)
            .map(|word| {
                (word[word.len() - 1].1 - word[0].1) as f64 * step / (word.len() - 1) as f64
            })
            .collect();
        let character = if widths.is_empty() {
            width / text.characters.len().max(1) as f64
        } else {
            widths.iter().sum::<f64>() / widths.len() as f64
        };
        words
            .iter()
            .map(|word| {
                let (first, last) = (word[0], word[word.len() - 1]);
                let center = |at: usize| (at as f64 + 0.5) * step;
                let left = (center(first.1) - character / 2.0).max(0.0);
                let right = (center(last.1) + character / 2.0).min(width);
                let end = text.text[last.0..]
                    .chars()
                    .next()
                    .map_or(last.0, |c| last.0 + c.len_utf8());
                ReadWord {
                    text: text.text[first.0..end].to_string(),
                    start: first.0,
                    bounds: self.in_picture(left, right),
                }
            })
            .collect()
    }

    /// The part of the piece from `left` to `right`, in the picture.
    fn in_picture(&self, left: f64, right: f64) -> TextBox {
        let (width, height) = (self.image.width as f64, self.image.height as f64);
        let corners = [[left, 0.0], [right, 0.0], [right, height], [left, height]];
        around(&corners.map(|[x, y]| {
            // A turned piece reads up the page, from its foot.
            let straight = if self.turned {
                [height - y, width - x]
            } else {
                [x, y]
            };
            apply(&self.back, straight)
        }))
    }
}

/// The colour between pixels, from the sixteen around (cubic, as OpenCV's);
/// the edge repeats outward.
fn sampled(image: &Rgb, [x, y]: [f64; 2]) -> [u8; 3] {
    const A: f64 = -0.75;
    let weights = |t: f64| {
        let near = |t: f64| ((A + 2.0) * t - (A + 3.0)) * t * t + 1.0;
        let far = |t: f64| ((A * t - 5.0 * A) * t + 8.0 * A) * t - 4.0 * A;
        [far(1.0 + t), near(t), near(1.0 - t), far(2.0 - t)]
    };
    let (left, top) = (x.floor(), y.floor());
    let (across, down) = (weights(x - left), weights(y - top));
    let place = |from: f64, i: usize, size: usize| {
        (from + i as f64 - 1.0).clamp(0.0, size as f64 - 1.0) as usize
    };
    let mut sum = [0.0; 3];
    for (j, wy) in down.iter().enumerate() {
        let row = place(top, j, image.height) * image.width;
        for (i, wx) in across.iter().enumerate() {
            let at = (row + place(left, i, image.width)) * 3;
            for (channel, total) in sum.iter_mut().enumerate() {
                *total += f64::from(image.data[at + channel]) * wx * wy;
            }
        }
    }
    sum.map(|value| value.round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_ordered_and_lines_read_from_the_top_left() {
        let quad = [[0.0, 0.0], [9.0, 1.0], [9.0, 5.0], [0.0, 4.0]];
        let [a, b, c, d] = quad;
        assert_eq!(clockwise([c, a, d, b]), quad);
        let at = |x: f64, y: f64| [[x, y], [x + 5.0, y], [x + 5.0, y + 5.0], [x, y + 5.0]];
        assert_eq!(
            in_reading_order(vec![at(0.0, 50.0), at(40.0, 3.0), at(2.0, 8.0)]),
            [at(2.0, 8.0), at(40.0, 3.0), at(0.0, 50.0)]
        );
    }

    #[test]
    fn a_straight_piece_is_the_picture_itself_and_a_tall_one_is_turned() {
        let mut image = Rgb::filled(60, 60, [255; 3]);
        image.paste(&Rgb::filled(5, 5, [0; 3]), 10, 10);
        let box_at = |l: f64, t: f64, r: f64, b: f64| [[l, t], [r, t], [r, b], [l, b]];
        let piece = Piece::cut(&image, box_at(10.0, 10.0, 40.0, 25.0)).unwrap();
        assert_eq!(piece.image, image.crop(10, 10, 30, 15).unwrap());
        let rounded = |bounds: TextBox| bounds.map(f64::round);
        assert_eq!(
            rounded(piece.in_picture(3.0, 6.0)),
            [13.0, 10.0, 16.0, 25.0]
        );
        let tall = Piece::cut(&image, box_at(10.0, 10.0, 20.0, 50.0)).unwrap();
        assert_eq!((tall.image.width, tall.image.height), (40, 10));
        // Its top left is now at the bottom left.
        assert_eq!(&tall.image.data[9 * 40 * 3..][..3], &[0; 3]);
        assert_eq!(
            rounded(tall.in_picture(0.0, 10.0)),
            [10.0, 40.0, 20.0, 50.0]
        );
    }

    #[test]
    fn a_blank_picture_has_no_text() {
        let blank = Rgb::filled(200, 60, [255; 3]);
        assert_eq!(read_text(&blank), Ok(Vec::new()));
        assert_eq!(page_text(&blank), Ok(PageText::default()));
    }
}
