//! Where the name, the student ID and the answers go on a blank assignment,
//! from its printed words, lines and boxes.
//!
//! All boxes here are `[x, y, width, height]` as fractions of the page; words,
//! lines and boxes are in pixels, because the limits they are judged by are.

use crate::outline::RegionBox;
use crate::pdf::generate::extra_pages::is_extra_page_label;
use gradercraft_vision::Shapes;
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// A rectangle in pixels: left, top, right, bottom.
pub type Pixels = [i64; 4];
type Norm = [f64; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    /// From 0 to 100.
    pub confidence: f64,
    pub at: Pixels,
    /// Words of one printed line share its number.
    pub line: usize,
}

/// A page as it is read: its size, words and printed shapes.
#[derive(Debug, Clone, Default)]
pub struct PageText {
    pub width: i64,
    pub height: i64,
    pub words: Vec<Word>,
    pub shapes: Shapes,
}

#[derive(Debug, Clone, PartialEq)]
struct Line {
    text: String,
    confidence: f64,
    at: Pixels,
    words: Vec<Word>,
}

/// One answer area that was found.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundQuestion {
    pub number: i64,
    /// `b` for a part's box; empty for a whole question's.
    pub part: String,
    /// The first box starts at the label; others continue on the next page.
    pub boxes: Vec<RegionBox>,
    /// The printed line that starts the box, and for a part, its question's.
    pub label: String,
    pub question_label: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FoundAreas {
    pub name: Option<RegionBox>,
    pub student_id: Option<RegionBox>,
    pub questions: Vec<FoundQuestion>,
    /// What the teacher should look at.
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone)]
struct Anchor {
    page: i64,
    number: i64,
    part: String,
    marker: Pixels,
    line: Pixels,
    confidence: f64,
    label: String,
    question_label: String,
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a valid pattern")
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(\d{1,3})[.)]?$"));
static NUMBER_AND_POINTS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^\d+\s+\(?\d+\s*(?:points?|pts?)\b"));
static Q_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^q(?:uestion)?\s*(\d{1,3})[.)]?$"));
static PART: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^([a-z])[.)]\s*\(?\d+(?:\.\d+)?\s*(?:points?|pts?)\b"));
static HEADER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:name|student\s*id|id)\b"));

/// How far down a page a question must start to go on over the page.
const CONTINUES_FROM: f64 = 0.70;
const CONTENT_TOP: f64 = 0.04;
const SMALLEST_CONTINUATION: f64 = 0.06;
const PAGE_END: f64 = 0.965;
const FOOTER_FROM: f64 = 0.88;
const COLUMN: (f64, f64) = (0.02, 0.98);

pub(super) fn clamped([x, y, width, height]: Norm) -> Norm {
    let x = x.clamp(0.0, 1.0);
    let y = y.clamp(0.0, 1.0);
    [x, y, width.clamp(0.0, 1.0 - x), height.clamp(0.0, 1.0 - y)]
        .map(|value| (value * 10_000.0).round_ties_even() / 10_000.0)
}

impl PageText {
    fn norm(&self, [left, top, right, bottom]: Pixels) -> Norm {
        let (width, height) = (self.width as f64, self.height as f64);
        clamped([
            left as f64 / width,
            top as f64 / height,
            (right - left).max(1) as f64 / width,
            (bottom - top).max(1) as f64 / height,
        ])
    }

    fn pixels(&self, [x, y, width, height]: Norm) -> Pixels {
        let at = |value: f64, size: i64| (value * size as f64).round_ties_even() as i64;
        [
            at(x, self.width),
            at(y, self.height),
            at(x + width, self.width),
            at(y + height, self.height),
        ]
    }

    fn boxes(&self) -> Vec<Norm> {
        self.shapes
            .boxes
            .iter()
            .map(|shape| self.norm(shape.map(|v| v as i64)))
            .collect()
    }

    /// Lines to write on: printed lines, and boxes about as flat.
    fn writing_lines(&self) -> Vec<Pixels> {
        let (width, height) = (self.width as f64, self.height as f64);
        let mut out: Vec<Pixels> = self
            .shapes
            .lines
            .iter()
            .map(|shape| (shape, 0.025))
            .chain(self.shapes.boxes.iter().map(|shape| (shape, 0.12)))
            .filter(|(shape, tallest)| {
                (shape[2] - shape[0]) as f64 / width >= 0.12
                    && (shape[3] - shape[1]) as f64 / height <= *tallest
            })
            .map(|(shape, _)| shape.map(|v| v as i64))
            .collect();
        out.sort_by_key(|line| (line[1], line[0]));
        out
    }

    fn lines(&self) -> Vec<Line> {
        let mut grouped: BTreeMap<usize, Vec<Word>> = BTreeMap::new();
        for word in &self.words {
            grouped.entry(word.line).or_default().push(word.clone());
        }
        let mut lines: Vec<Line> = grouped
            .into_values()
            .filter_map(|mut words| {
                words.sort_by_key(|word| word.at[0]);
                Some(Line {
                    text: words
                        .iter()
                        .flat_map(|word| word.text.split_whitespace())
                        .collect::<Vec<_>>()
                        .join(" "),
                    confidence: words.iter().map(|word| word.confidence).sum::<f64>()
                        / words.len() as f64,
                    at: words.iter().map(|word| word.at).reduce(union)?,
                    words,
                })
            })
            .collect();
        lines.sort_by_key(|line| (line.at[1], line.at[0]));
        lines
    }
}

fn union(a: Pixels, b: Pixels) -> Pixels {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// A label line and the lines its wording wraps onto: right below it with
/// no gap, and indented past it.
fn label_text(lines: &[Line], index: usize) -> String {
    let label = &lines[index];
    let mut text = label.text.clone();
    let mut previous = label;
    for line in &lines[index + 1..] {
        let height = previous.at[3] - previous.at[1];
        if (line.at[1] - previous.at[3]) as f64 > height as f64 * 0.3 || line.at[0] <= label.at[0] {
            break;
        }
        text.push(' ');
        text.push_str(&line.text);
        previous = line;
    }
    text
}

fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect()
}

/// The lines that start a question: "3.", "3 (5 points)", "Q3", "Question 3".
fn question_anchors(page: i64, text: &PageText, lines: &[Line]) -> Vec<Anchor> {
    let mut best: BTreeMap<i64, Anchor> = BTreeMap::new();
    for (index, line) in lines.iter().enumerate() {
        let x = line.at[0] as f64 / text.width as f64;
        let y = line.at[1] as f64 / text.height as f64;
        if x > 0.45 || !(0.045..=0.975).contains(&y) {
            continue;
        }
        let first = line.words[0].text.trim();
        let number_in = |pattern: &Regex, text: &str| -> Option<i64> {
            pattern.captures(text.trim())?[1].parse().ok()
        };
        let mut marker = line.words[0].at;
        let number = if let Some(number) = number_in(&NUMBER, first) {
            let delimited = first.ends_with(['.', ')']);
            (delimited || NUMBER_AND_POINTS.is_match(&line.text)).then_some(number)
        } else if let Some(number) = number_in(&Q_NUMBER, first) {
            Some(number)
        } else if matches!(plain(first).as_str(), "question" | "problem") && line.words.len() > 1 {
            marker = union(marker, line.words[1].at);
            number_in(&NUMBER, &line.words[1].text)
        } else {
            None
        };
        let Some(number) = number.filter(|&number| number > 0) else {
            continue;
        };
        // "5 points" starts with a number and is no question.
        let lower = line.text.to_lowercase();
        if lower == format!("{number} points") || lower == format!("{number} pts") {
            continue;
        }
        if best
            .get(&number)
            .is_none_or(|other| line.confidence > other.confidence)
        {
            best.insert(
                number,
                Anchor {
                    page,
                    number,
                    part: String::new(),
                    marker,
                    line: line.at,
                    confidence: line.confidence,
                    label: label_text(lines, index),
                    question_label: String::new(),
                },
            );
        }
    }
    best.into_values().collect()
}

/// Put the parts "a) (2 pts)", "b) ..." printed under a question in its
/// place.
fn with_parts(mut anchors: Vec<Anchor>, lines: &BTreeMap<i64, Vec<Line>>) -> Vec<Anchor> {
    anchors.sort_by_key(|anchor| (anchor.page, anchor.line[1]));
    let mut out = Vec::new();
    for (index, parent) in anchors.iter().enumerate() {
        let start = (parent.page, parent.line[1]);
        let end = anchors
            .get(index + 1)
            .map_or((i64::MAX, 0), |next| (next.page, next.line[1]));
        let mut parts: Vec<Anchor> = Vec::new();
        for (&page, lines) in lines {
            for (place, line) in lines.iter().enumerate() {
                let at = (page, line.at[1]);
                if at <= start || at >= end {
                    continue;
                }
                let Some(letter) = PART.captures(&line.text).map(|m| m[1].to_lowercase()) else {
                    continue;
                };
                let expected = char::from(b'a' + parts.len().min(25) as u8);
                if !letter.starts_with(expected) {
                    continue;
                }
                parts.push(Anchor {
                    page,
                    part: letter,
                    marker: line.words[0].at,
                    line: line.at,
                    confidence: line.confidence,
                    label: label_text(lines, place),
                    question_label: parent.label.clone(),
                    ..parent.clone()
                });
            }
        }
        match parts.first_mut() {
            None => parts.push(parent.clone()),
            // The first part's box holds the question's own wording.
            Some(first) if first.page == parent.page => {
                first.marker = parent.marker;
                first.line = parent.line;
            }
            Some(_) => {}
        }
        out.extend(parts);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    StudentId,
}

fn is_label(word: &str, field: Field) -> bool {
    let has_id = word.contains("id") || word.contains("1d") || word.contains("ld");
    match field {
        Field::Name => {
            matches!(word, "nane" | "naine") || word.starts_with("name") || word.starts_with("narn")
        }
        Field::StudentId => {
            matches!(word, "sid" | "id" | "1d" | "ld" | "i0" | "l0")
                || (word.starts_with("student") && has_id)
        }
    }
}

/// The printed "Name" or "Student ID" above the first question.
fn field_label(lines: &[Line], field: Field, width: i64, above: Option<i64>) -> Option<Pixels> {
    let furthest = match field {
        Field::Name => 0.75,
        Field::StudentId => 0.92,
    };
    let mut best: Option<(f64, Pixels)> = None;
    for line in lines {
        if above.is_some_and(|y| line.at[1] > y) || line.at[0] as f64 / width as f64 > furthest {
            continue;
        }
        let words: Vec<String> = line.words.iter().map(|word| plain(&word.text)).collect();
        for (index, word) in words.iter().enumerate() {
            let mut at = line.words[index].at;
            let split = field == Field::StudentId
                && word.starts_with("student")
                && words
                    .get(index + 1)
                    .is_some_and(|next| is_label(next, field));
            if split {
                at = union(at, line.words[index + 1].at);
            } else if !is_label(word, field) {
                continue;
            }
            let score = line.confidence + (30.0 - at[1] as f64 / 35.0).max(0.0)
                - at[0] as f64 / width as f64 * 10.0;
            if best.is_none_or(|(most, _)| score > most) {
                best = Some((score, at));
            }
        }
    }
    best.map(|(_, at)| at)
}

impl PageText {
    fn grown(&self, at: Pixels, left: f64, right: f64, down: f64) -> Norm {
        let across = |share: f64| (self.width as f64 * share) as i64;
        let pad = (self.height as f64 * down) as i64;
        self.norm([
            (at[0] - across(left)).max(0),
            (at[1] - pad).max(0),
            (at[2] + across(right)).min(self.width),
            (at[3] + pad).min(self.height),
        ])
    }

    /// A label with the line or box to write on beside it; without one, the
    /// space to its right.
    fn field_area(&self, label: Pixels) -> Norm {
        let (width, height) = (self.width as f64, self.height as f64);
        let middle = (label[1] + label[3]) as f64 / 2.0;
        let beside = self
            .writing_lines()
            .into_iter()
            .filter(|line| line[2] as f64 > label[2] as f64 + width * 0.025)
            .filter_map(|line| {
                let off = ((line[1] + line[3]) as f64 / 2.0 - middle).abs();
                let gap = (line[0] - label[2]).max(0) as f64;
                let score = off + gap * 0.18 - (line[2] - line[0]) as f64 * 0.015;
                (off <= height * 0.075).then_some((score, line))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match beside {
            Some((_, line)) => self.grown(union(label, line), 0.018, 0.025, 0.025),
            None => {
                let pad = ((height * 0.018) as i64).max(20);
                let right = (label[2] + (width * 0.45) as i64).max((width * 0.62) as i64);
                self.norm([
                    (label[0] - (width * 0.025) as i64).max(0),
                    (label[1] - pad).max(0),
                    right.min(self.width),
                    (label[3] + pad).min(self.height),
                ])
            }
        }
    }

    /// The name and ID boxes: by their labels, else by lines to write on in
    /// the header.
    fn fields(&self, lines: &[Line], first_question: Option<i64>) -> [Option<Norm>; 2] {
        let by_label = |field| {
            field_label(lines, field, self.width, first_question).map(|at| self.field_area(at))
        };
        let mut name = by_label(Field::Name);
        let mut id = by_label(Field::StudentId);
        let (width, height) = (self.width as f64, self.height as f64);
        let unlabelled = |line: Pixels| self.grown(line, 0.14, 0.025, 0.025);
        if let (Some(name), None) = (name, id) {
            // A line right of the name box or below it.
            let near = self.pixels(name);
            let lowest = first_question.map_or(height * 0.25, |y| y as f64);
            id = self
                .writing_lines()
                .into_iter()
                .filter(|line| {
                    let wide = (line[2] - line[0]) as f64 / width;
                    let top = line[1] as f64;
                    top <= lowest
                        && line[2] > near[0]
                        && top <= near[3] as f64 + height * 0.12
                        && (line[0] as f64 >= near[2] as f64 - width * 0.02
                            || top > near[3] as f64 + height * 0.01)
                        && (0.10..=0.45).contains(&wide)
                })
                .map(|line| {
                    let right = if line[0] as f64 > width * 0.45 {
                        18.0
                    } else {
                        0.0
                    };
                    let below = if line[1] > near[3] { 8.0 } else { 0.0 };
                    let wide = (line[2] - line[0]) as f64 / width * 40.0;
                    (right + below + wide - line[1] as f64 / height * 30.0, line)
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, line)| unlabelled(line));
        }
        let lowest = ((height * 0.22) as i64).min(first_question.unwrap_or(self.height));
        let header: Vec<Pixels> = self
            .writing_lines()
            .into_iter()
            .filter(|line| {
                let wide = (line[2] - line[0]) as f64 / width;
                line[1] <= lowest
                    && line[1] as f64 >= height * 0.025
                    && wide <= 0.45
                    && (line[3] - line[1]) as f64 / height <= 0.025
            })
            .collect();
        let middle = |line: &Pixels| (line[0] + line[2]) as f64 / 2.0;
        let unused = |line: &Pixels, taken: Option<Norm>| {
            taken.is_none_or(|taken| {
                let at = self.pixels(taken);
                let (x, y) = (middle(line), (line[1] + line[3]) as f64 / 2.0);
                !(at[0] as f64 <= x && x <= at[2] as f64 && at[1] as f64 <= y && y <= at[3] as f64)
            })
        };
        if name.is_none() {
            name = header
                .iter()
                .filter(|line| unused(line, id) && middle(line) < width * 0.58)
                .min_by_key(|line| (line[1], line[0]))
                .map(|line| unlabelled(*line));
        }
        if id.is_none() {
            id = header
                .iter()
                .filter(|line| unused(line, name) && middle(line) > width * 0.42)
                .min_by_key(|line| (line[1], -line[2]))
                .map(|line| unlabelled(*line));
        }
        [name, id]
    }
}

/// The drawn box a question's label belongs to.
fn drawn_box(anchor: &Anchor, page: &PageText) -> Option<Norm> {
    let x_at = anchor.line[0] as f64 / page.width as f64;
    let y_at = anchor.line[1] as f64 / page.height as f64;
    page.boxes()
        .into_iter()
        .filter(|&[x, y, width, height]| {
            let down = (y_at - y) / height.max(1e-6);
            width >= 0.28
                && height >= 0.035
                && y >= 0.04
                && (x - 0.04..=x + width + 0.04).contains(&x_at)
                && (-0.14..=0.42).contains(&down)
        })
        .min_by(|a, b| {
            let score = |b: &Norm| (y_at - b[1]).abs() + b[3] * 0.3 - b[2] * 0.06;
            score(a).total_cmp(&score(b))
        })
}

fn shares_column(a: (f64, f64), b: (f64, f64)) -> bool {
    let overlap = (a.1.min(b.1) - a.0.max(b.0)).max(0.0);
    overlap / (a.1 - a.0).min(b.1 - b.0).max(1e-6) >= 0.45
}

/// The box or boxes drawn at the top of a page, above `bottom`.
fn box_at_top(page: &PageText, top: f64, bottom: f64) -> Option<Norm> {
    let mut boxes: Vec<Norm> = page
        .boxes()
        .into_iter()
        .filter_map(|[x, y, width, height]| {
            let seen_from = y.max(top);
            let seen = y + height - seen_from;
            let fits = width >= 0.28
                && height >= SMALLEST_CONTINUATION
                && y <= 0.38
                && !(y <= 0.055 && height >= 0.72)
                && y + height <= bottom
                && seen >= SMALLEST_CONTINUATION
                && shares_column((x, x + width), COLUMN);
            fits.then_some([x, seen_from, width, seen])
        })
        .collect();
    boxes.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    let mut boxes = boxes.into_iter();
    let [mut x, y, width, height] = boxes.next()?;
    let (mut right, mut end) = (x + width, y + height);
    for [left, top, width, height] in boxes {
        if top - end > 0.025 {
            break;
        }
        x = x.min(left);
        right = right.max(left + width);
        end = end.max(top + height);
    }
    Some(clamped([x, y, right - x, end - y]))
}

/// Read the answer areas of a blank assignment, page by page from 1.
///
/// `printed` is for a PDF GraderCraft made: parts get their own boxes, and
/// boxes run right up to the next label and the footer, since the words'
/// places are exact.
///
/// Extra answer pages and what follows them hold no questions: no box is put
/// there, not even the rest of the last question's.
pub fn find(pages: &[PageText], printed: bool) -> FoundAreas {
    let extra = |page: &PageText| {
        let lines = page.lines();
        lines.iter().any(|line| is_extra_page_label(&line.text))
    };
    let end = pages.iter().position(extra).unwrap_or(pages.len());
    let pages = &pages[..end];
    let mut found = FoundAreas::default();
    let Some(first) = pages.first() else {
        return found;
    };
    let lines: BTreeMap<i64, Vec<Line>> = (1..)
        .zip(pages)
        .map(|(number, page)| (number, page.lines()))
        .collect();
    let mut anchors: Vec<Anchor> = (1..)
        .zip(pages)
        .flat_map(|(number, page)| question_anchors(number, page, &lines[&number]))
        .collect();
    let first_question = anchors
        .iter()
        .filter(|anchor| anchor.page == 1)
        .map(|anchor| anchor.line[1])
        .min();
    let on_first = |bbox| RegionBox { page: 1, bbox };
    let [name, student_id] = first.fields(&lines[&1], first_question);
    found.name = name.map(on_first);
    found.student_id = student_id.map(on_first);
    if found.name.is_none() {
        found
            .reasons
            .push("No place for the student's name was found. Draw its box.".into());
    }
    if found.student_id.is_none() {
        found
            .reasons
            .push("No place for the student ID was found. Draw its box if there is one.".into());
    }

    anchors.sort_by_key(|anchor| (anchor.page, anchor.line[1], anchor.line[0]));
    for pair in anchors.windows(2) {
        let (before, after) = (pair[0].number, pair[1].number);
        if after <= before {
            found.reasons.push(format!(
                "The question numbers are out of order: {after} comes after {before}."
            ));
            break;
        }
        if after != before + 1 {
            found.reasons.push(format!(
                "Question {} may be missing: {after} comes after {before}.",
                before + 1
            ));
            break;
        }
    }
    if printed {
        anchors = with_parts(anchors, &lines);
    }
    anchors.sort_by_key(|anchor| (anchor.page, anchor.marker[1], anchor.marker[0]));
    let place = Places::new(pages, &lines, &anchors, printed);
    for index in 0..anchors.len() {
        place.question(index, &mut found);
    }
    found
        .questions
        .sort_by_key(|question| (question.number, question.boxes[0].page));
    found
}

/// What the boxes of the questions are measured with.
struct Places<'a> {
    pages: &'a [PageText],
    anchors: &'a [Anchor],
    /// Where each page's content starts, below a repeated name line.
    tops: Vec<f64>,
    /// Where each page's footer starts, when its words say.
    footers: Vec<Option<f64>>,
    label_gap: f64,
}

impl<'a> Places<'a> {
    fn new(
        pages: &'a [PageText],
        lines: &BTreeMap<i64, Vec<Line>>,
        anchors: &'a [Anchor],
        printed: bool,
    ) -> Self {
        let (mut tops, mut footers) = (Vec::new(), Vec::new());
        for (number, page) in (1..).zip(pages) {
            let height = page.height as f64;
            let first = anchors
                .iter()
                .filter(|anchor| anchor.page == number)
                .map(|anchor| anchor.line[1] as f64)
                .fold(height, f64::min);
            let header = lines[&number]
                .iter()
                .filter(|line| (line.at[1] as f64) < first.min(height * 0.25))
                .filter(|line| HEADER.is_match(&line.text))
                .map(|line| line.at[3] as f64)
                .fold(0.0, f64::max);
            tops.push((header / height + 0.02).max(CONTENT_TOP));
            footers.push(
                lines[&number]
                    .iter()
                    .map(|line| line.at[1] as f64 / height)
                    .filter(|&top| printed && top >= FOOTER_FROM)
                    .min_by(f64::total_cmp)
                    .map(|top| (top - 0.004).max(FOOTER_FROM)),
            );
        }
        Self {
            pages,
            anchors,
            tops,
            footers,
            label_gap: if printed { 0.004 } else { 0.02 },
        }
    }

    fn top_of(&self, anchor: &Anchor) -> f64 {
        anchor.line[1] as f64 / self.pages[anchor.page as usize - 1].height as f64
    }

    /// Where a question near the foot of `page` goes on at the top of the
    /// next one.
    fn continuation(
        &self,
        number: i64,
        page: usize,
        reasons: &mut Vec<String>,
    ) -> Option<RegionBox> {
        let next = self.pages.get(page)?;
        let top = self.tops[page];
        let bottom = self
            .anchors
            .iter()
            .filter(|anchor| anchor.page as usize == page + 1)
            .map(|anchor| self.top_of(anchor) - 0.02)
            .min_by(f64::total_cmp)
            .map_or(PAGE_END, |y| y.clamp(CONTENT_TOP, PAGE_END));
        let region = |bbox| RegionBox {
            page: page as i64 + 1,
            bbox,
        };
        if let Some(drawn) = box_at_top(next, top, bottom) {
            return Some(region(drawn));
        }
        let smallest = if top > CONTENT_TOP {
            0.015
        } else {
            SMALLEST_CONTINUATION
        };
        if bottom - top < smallest {
            return None;
        }
        reasons.push(format!(
            "Question {number} starts low on page {page}, so the top of page {} was added to it. Check that its answer goes on there.",
            page + 1
        ));
        Some(region(clamped([
            COLUMN.0,
            top,
            COLUMN.1 - COLUMN.0,
            bottom - top,
        ])))
    }

    fn question(&self, index: usize, found: &mut FoundAreas) {
        let anchor = &self.anchors[index];
        let page = &self.pages[anchor.page as usize - 1];
        let footer = self.footers[anchor.page as usize - 1];
        let next = self
            .anchors
            .get(index + 1)
            .filter(|next| next.page == anchor.page);
        let mut top = (self.top_of(anchor) - 0.008).max(0.0);
        let mut bottom = footer.unwrap_or(PAGE_END);
        let mut more = None;
        if let Some(next) = next {
            bottom = (self.top_of(next) - self.label_gap).max(top + 0.03);
        } else if top >= CONTINUES_FROM {
            bottom = footer.unwrap_or(0.988);
            more = self.continuation(anchor.number, anchor.page as usize, &mut found.reasons);
        }
        let (mut left, mut right) = COLUMN;
        if let Some([x, y, width, height]) = drawn_box(anchor, page) {
            left = left.min(x);
            right = right.max(x + width);
            top = top.min((y - 0.006).max(0.0));
            let end = y + height + 0.014;
            bottom = bottom.min(if next.is_some() {
                end.max(top + 0.03)
            } else {
                end
            });
        }
        let bbox = clamped([left, top, right - left, (bottom - top).max(0.03)]);
        if !(0.004..=0.90).contains(&(bbox[2] * bbox[3])) {
            found.reasons.push(format!(
                "The box of question {}{} has an unusual size. Check it.",
                anchor.number, anchor.part
            ));
        }
        found.questions.push(FoundQuestion {
            number: anchor.number,
            part: anchor.part.clone(),
            boxes: [RegionBox {
                page: anchor.page,
                bbox,
            }]
            .into_iter()
            .chain(more)
            .collect(),
            label: anchor.label.clone(),
            question_label: anchor.question_label.clone(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page 1000 x 1400 with lines of text at heights given as fractions.
    fn page(lines: &[(f64, &str)], boxes: &[Norm]) -> PageText {
        let mut words = Vec::new();
        for (line, (y, text)) in lines.iter().enumerate() {
            let top = (y * 1400.0).round() as i64;
            for (i, word) in text.split(' ').enumerate() {
                let left = 120 + i as i64 * 80;
                words.push(Word {
                    text: word.into(),
                    confidence: 95.0,
                    at: [left, top, left + 60, top + 28],
                    line,
                });
            }
        }
        PageText {
            width: 1000,
            height: 1400,
            words,
            shapes: Shapes {
                lines: Vec::new(),
                boxes: boxes
                    .iter()
                    .map(|[x, y, w, h]| {
                        [x * 1000.0, y * 1400.0, (x + w) * 1000.0, (y + h) * 1400.0]
                            .map(|v| v.round() as usize)
                    })
                    .collect(),
            },
        }
    }

    const LOW: (f64, &str) = (0.72, "1. (4 pts) One");

    #[test]
    fn a_low_question_goes_on_in_the_box_on_the_next_page() {
        let boxes = [[0.10, 0.08, 0.82, 0.24], [0.10, 0.55, 0.82, 0.24]];
        let found = find(
            &[page(&[LOW], &[]), page(&[(0.55, "2. (4 pts) Two")], &boxes)],
            false,
        );
        assert_eq!(found.questions.len(), 2);
        assert_eq!(
            found.questions[0].boxes[1],
            RegionBox {
                page: 2,
                bbox: boxes[0]
            }
        );
        assert_eq!(found.questions[1].boxes.len(), 1);
        // Without a drawn box the top of the page is taken, and said so.
        let found = find(
            &[page(&[LOW], &[]), page(&[(0.55, "2. (4 pts) Two")], &[])],
            false,
        );
        let more = &found.questions[0].boxes[1];
        assert!(more.page == 2 && more.bbox[1] == 0.04 && more.bbox[3] > 0.40);
        assert!(found.reasons.iter().any(|r| r.contains("top of page 2")));
    }

    #[test]
    fn extra_pages_and_the_formula_sheet_after_them_get_no_box() {
        for printed in [false, true] {
            let found = find(
                &[
                    page(&[LOW], &[]),
                    page(&[(0.1, "EXTRA PAGE 1 of 1"), (0.5, "2. (4 pts) Mine")], &[]),
                    page(&[(0.2, "3. (1 pts) Area of a circle")], &[]),
                ],
                printed,
            );
            assert_eq!(found.questions.len(), 1);
            assert_eq!(found.questions[0].boxes.len(), 1);
        }
    }

    #[test]
    fn a_question_does_not_go_on_from_higher_up_or_into_the_next_ones_box() {
        let found = find(
            &[
                page(&[(0.66, "1. (4 pts) One")], &[]),
                page(&[(0.55, "2. (4 pts) Two")], &[[0.10, 0.08, 0.82, 0.24]]),
            ],
            false,
        );
        assert_eq!(found.questions[0].boxes.len(), 1);
        let found = find(
            &[
                page(&[LOW], &[]),
                page(&[(0.09, "2. (4 pts) Two")], &[[0.10, 0.08, 0.82, 0.24]]),
            ],
            false,
        );
        assert_eq!(found.questions[0].boxes.len(), 1);
    }

    #[test]
    fn a_repeated_name_line_is_not_part_of_the_answer() {
        let found = find(
            &[
                page(&[LOW], &[]),
                page(&[(0.05, "Name: Test"), (0.4, "2. (4 pts) Two")], &[]),
            ],
            false,
        );
        let more = &found.questions[0].boxes[1];
        assert!(more.bbox[1] > 0.07 && more.bbox[1] < 0.12, "{more:?}");
    }

    #[test]
    fn only_printed_question_labels_count() {
        let lines = [
            (0.1, "1. (10 pts) Explain"),
            (0.2, "40"),
            (0.3, "2 (5 points) Explain"),
            (0.4, "5 points"),
            (0.5, "Question 3 Why"),
            (0.6, "q5) What"),
            (0.9, "3"),
        ];
        let found = find(&[page(&lines, &[])], false);
        let numbers: Vec<i64> = found.questions.iter().map(|q| q.number).collect();
        assert_eq!(numbers, [1, 2, 3, 5]);
        assert!(
            found
                .reasons
                .contains(&"Question 4 may be missing: 5 comes after 3.".to_string())
        );
        assert!(found.name.is_none() && found.student_id.is_none());
    }

    #[test]
    fn name_and_id_are_found_by_label_and_line_or_by_line_alone() {
        let mut labelled = page(&[(0.1, "Name"), (0.15, "Student ID"), LOW], &[]);
        labelled.shapes.lines = vec![[300, 165, 700, 168], [300, 236, 700, 239]];
        let found = find(&[labelled.clone()], false);
        let (name, id) = (found.name.unwrap().bbox, found.student_id.unwrap().bbox);
        assert!(name[0] < 0.12 && name[0] + name[2] > 0.70, "{name:?}");
        assert!(name[1] < id[1], "{name:?} {id:?}");
        labelled.words.retain(|word| word.at[1] > 400);
        labelled.shapes.lines = vec![[100, 165, 400, 168], [600, 165, 900, 168]];
        let found = find(&[labelled], false);
        assert!(found.name.unwrap().bbox[0] < 0.1);
        assert!(found.student_id.unwrap().bbox[0] > 0.4);
        assert!(found.reasons.is_empty(), "{:?}", found.reasons);
    }
}
