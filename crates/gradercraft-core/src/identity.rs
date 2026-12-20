//! Whose paper it is: reading the name and ID boxes on this computer, and
//! matching what was read to the roster.
//!
//! Never a guess: two students who fit about as well are both offered to
//! the teacher, and a match on part of a name gets a score low enough to be
//! checked.

use crate::course::{Course, IdentityCandidate};
use crate::crop;
use crate::page_match::in_parallel;
use crate::scans::ScanStudent;
use crate::submissions::{
    self, SubmissionDocument, SubmissionError, Suggestion, asset_path, suggest_student,
};
use gradercraft_vision::{ReadLine, Rgb, read_text};
use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Small pictures are put on a white page this large: the reader finds text
/// best near this size.
const SMALLEST_PICTURE: usize = 736;
/// An ID of this many digits in the name box is taken as the ID.
const ID_DIGITS: usize = 7;

/// The best ID and name score together, and how far ahead it must be.
const ID_SCORE: f64 = 0.6;
const ID_MARGIN: f64 = 0.08;
/// The same for a whole name.
const NAME_SCORE: f64 = 0.85;
const NAME_MARGIN: f64 = 0.1;
/// What a match on part of a name scores: low enough to be checked.
const PARTIAL_NAME_SCORE: f64 = 0.75;
/// Two words this alike are the same word.
const SAME_WORD: f64 = 0.8;

// ----- Reading -----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    StudentId,
}

/// What a paper's name and ID boxes say, each with how sure the reader is
/// from 0 to 100.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    pub name: String,
    pub name_confidence: Option<f64>,
    pub student_id: String,
    pub id_confidence: Option<f64>,
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// The text written in a box, from the lines the reader found in it: without
/// the printed label, from left to right.
fn field_text(lines: &[ReadLine], field: Field, width: f64) -> (String, Option<f64>) {
    static LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:\s*(?:name|student\s*id|id)\b\s*(?::|$)|(?:name|student\s*id|id)\b\s*:?)",
        )
        .expect("a pattern")
    });
    let mut pieces: Vec<(f64, String, f64)> = lines
        .iter()
        .filter_map(|line| {
            let whole = [(line.text.as_str(), line.bounds[0])];
            let words: Vec<(&str, f64)> = if line.words.is_empty() {
                whole.to_vec()
            } else {
                line.words
                    .iter()
                    .map(|word| (word.text.as_str(), word.bounds[0]))
                    .collect()
            };
            // Past the edge is the white page the picture lies on.
            let kept: Vec<_> = words
                .into_iter()
                .filter(|(_, left)| *left < width - 3.0)
                .collect();
            let text = kept
                .iter()
                .map(|(word, _)| *word)
                .collect::<Vec<_>>()
                .join(" ");
            let text = text.trim();
            let written = LABEL.find(text).map_or(text, |label| &text[label.end()..]);
            let written = written.trim();
            (!written.is_empty())
                .then(|| Some((kept.first()?.1, written.to_string(), f64::from(line.score))))
                .flatten()
        })
        .collect();
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let text = pieces
        .iter()
        .map(|(_, text, _)| text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let text = match field {
        Field::StudentId => digits(&text),
        Field::Name => text
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_string(),
    };
    let sure = pieces
        .iter()
        .map(|(_, _, score)| *score)
        .min_by(f64::total_cmp)
        .filter(|_| !text.is_empty())
        .map(|score| score * 100.0);
    (text, sure)
}

/// Read one box. One that cannot be read is blank: the teacher names the
/// paper.
fn read_field(picture: &Rgb, field: Field) -> (String, Option<f64>) {
    let mut page = Rgb::filled(
        picture.width.max(SMALLEST_PICTURE),
        picture.height.max(SMALLEST_PICTURE),
        [255; 3],
    );
    page.paste(picture, 0, 0);
    read_text(&page).map_or_else(
        |_| (String::new(), None),
        |lines| field_text(&lines, field, picture.width as f64),
    )
}

/// Read a paper's name and ID boxes.
pub fn read(name: Option<&Rgb>, student_id: Option<&Rgb>) -> Reading {
    let field = |picture: Option<&Rgb>, field| {
        picture.map_or((String::new(), None), |picture| read_field(picture, field))
    };
    let (name, name_confidence) = field(name, Field::Name);
    let (student_id, id_confidence) = field(student_id, Field::StudentId);
    let in_name = digits(&name);
    if student_id.is_empty() && in_name.len() >= ID_DIGITS {
        return Reading {
            student_id: in_name,
            id_confidence: name_confidence,
            ..Reading::default()
        };
    }
    Reading {
        name,
        name_confidence,
        student_id,
        id_confidence,
    }
}

// ----- Names -----

/// The longest run of equal items that is in both lists, as (where it starts in
/// `a`, where it starts in `b`, its length); the first one when several are as
/// long, and length 0 when nothing is shared.
pub(crate) fn longest_run<T: PartialEq>(a: &[T], b: &[T]) -> (usize, usize, usize) {
    let mut best = (0, 0, 0);
    // `runs[j + 1]` is how long the run ending at the previous item of `a` and
    // at `b[j]` is, so each run is one longer than the one diagonally before it.
    let mut runs = vec![0; b.len() + 1];
    for (i, x) in a.iter().enumerate() {
        let mut above = 0;
        for (j, y) in b.iter().enumerate() {
            let run = if x == y { above + 1 } else { 0 };
            above = std::mem::replace(&mut runs[j + 1], run);
            if run > best.2 {
                best = (i + 1 - run, j + 1 - run, run);
            }
        }
    }
    best
}

/// How alike two texts are, from 0 to 1: twice the length of what they
/// share in order, over both lengths (the Ratcliff/Obershelp measure).
pub(crate) fn likeness(a: &str, b: &str) -> f64 {
    fn shared(a: &[char], b: &[char]) -> usize {
        let (i, j, run) = longest_run(a, b);
        if run == 0 {
            return 0;
        }
        run + shared(&a[..i], &b[..j]) + shared(&a[i + run..], &b[j + run..])
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    2.0 * shared(&a, &b) as f64 / (a.len() + b.len()) as f64
}

/// The words of a name in lower case, without accents, and with the digits a
/// reader takes for letters put back.
pub(crate) fn name_words(name: &str) -> Vec<String> {
    let plain: String = name
        .nfkd()
        .filter(|c| !is_combining_mark(*c) && !matches!(c, '\'' | '’' | '`'))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '0' => 'o',
            '1' | '|' | '!' => 'l',
            '2' => 'z',
            '3' => 'e',
            '4' | '@' => 'a',
            '5' | '$' => 's',
            '6' | '9' => 'g',
            '7' => 't',
            '8' => 'b',
            c => c,
        })
        .collect();
    plain
        .split(|c: char| !c.is_ascii_lowercase())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

fn same_word(a: &str, b: &str) -> bool {
    a == b || (a.len().min(b.len()) >= 3 && likeness(a, b) >= SAME_WORD)
}

/// Whether what was read is part of a roster name: one of its names, or the
/// last name with the first name's initial.
fn is_part(read: &[String], roster: &[String]) -> bool {
    if let [word] = read {
        return word.len() >= 3 && roster.iter().any(|name| same_word(word, name));
    }
    let [first, .., last] = roster else {
        return false;
    };
    if last.len() < 2 {
        return false;
    }
    let Some(at) = read.iter().position(|word| same_word(word, last)) else {
        return false;
    };
    read.iter()
        .enumerate()
        .any(|(index, word)| index != at && word.as_bytes()[0] == first.as_bytes()[0])
}

/// How alike two names are, and whether one is only part of the other. The
/// order of the words does not matter.
fn name_likeness(read: &str, roster: &str) -> (f64, bool) {
    let (mut a, mut b) = (name_words(read), name_words(roster));
    if a.is_empty() || b.is_empty() {
        return (0.0, false);
    }
    let part = is_part(&a, &b);
    let as_written = likeness(&a.join(" "), &b.join(" "));
    a.sort();
    b.sort();
    (as_written.max(likeness(&a.join(" "), &b.join(" "))), part)
}

// ----- The roster -----

/// Who on the roster a paper belongs to.
#[derive(Debug, Clone, PartialEq)]
pub enum RosterMatch<'a> {
    /// This student, and how sure from 0 to 1.
    Matched(&'a ScanStudent, f64),
    /// Any of these.
    Ambiguous(Vec<&'a ScanStudent>),
    Unmatched,
}

/// An ID as it is compared: its digits, or all of it when it has few.
fn id_key(id: &str) -> String {
    let digits = digits(id);
    if digits.len() >= 4 {
        digits
    } else {
        id.trim().to_lowercase()
    }
}

fn distinct<'a>(students: impl Iterator<Item = &'a ScanStudent>) -> Vec<&'a ScanStudent> {
    let mut seen = HashSet::new();
    students
        .filter(|student| seen.insert(student.student_id.as_str()))
        .collect()
}

/// Who on the roster has the ID and name read from a paper.
pub fn match_student<'a>(
    student_id: &str,
    name: &str,
    roster: &'a [ScanStudent],
) -> RosterMatch<'a> {
    let everyone: Vec<&ScanStudent> = roster.iter().collect();
    if digits(student_id).len() >= 4 && !roster.is_empty() {
        let key = id_key(student_id);
        let exact: Vec<_> = roster
            .iter()
            .filter(|student| id_key(&student.student_id) == key)
            .collect();
        if let [student] = exact[..] {
            let alike = name_likeness(name, &student.name).0;
            return RosterMatch::Matched(student, 0.7 + 0.3 * alike);
        }
        let mut scored: Vec<(&ScanStudent, f64)> = roster
            .iter()
            .map(|student| {
                let id = likeness(&key, &id_key(&student.student_id));
                (
                    student,
                    0.7 * id + 0.3 * name_likeness(name, &student.name).0,
                )
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (student, best) = scored[0];
        if best >= ID_SCORE {
            let close = distinct(
                scored
                    .iter()
                    .filter(|(_, score)| best - score < ID_MARGIN)
                    .map(|(student, _)| *student),
            );
            if close.len() == 1 {
                return RosterMatch::Matched(student, best);
            }
            // IDs about as near: the name may tell them apart.
            return match match_name(name, &close) {
                RosterMatch::Matched(student, score) => RosterMatch::Matched(student, score),
                _ => RosterMatch::Ambiguous(close),
            };
        }
    }
    match_name(name, &everyone)
}

fn match_name<'a>(name: &str, students: &[&'a ScanStudent]) -> RosterMatch<'a> {
    let mut scored: Vec<(&ScanStudent, (f64, bool))> = students
        .iter()
        .map(|student| (*student, name_likeness(name, &student.name)))
        .collect();
    scored.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    if let Some(&(student, (best, _))) = scored.first()
        && best >= NAME_SCORE
    {
        let close = distinct(
            scored
                .iter()
                .filter(|(_, (score, _))| *score >= NAME_SCORE && best - score < NAME_MARGIN)
                .map(|(student, _)| *student),
        );
        return if close.len() == 1 {
            RosterMatch::Matched(student, best)
        } else {
            RosterMatch::Ambiguous(close)
        };
    }
    let part = distinct(
        scored
            .iter()
            .filter(|(_, (_, part))| *part)
            .map(|(student, _)| *student),
    );
    match part[..] {
        [] => RosterMatch::Unmatched,
        [student] => RosterMatch::Matched(student, PARTIAL_NAME_SCORE),
        _ => RosterMatch::Ambiguous(part),
    }
}

/// What a reading says with the roster: a student, or who it could be.
fn suggestion(reading: &Reading, roster: &[ScanStudent]) -> Suggestion {
    match match_student(&reading.student_id, &reading.name, roster) {
        RosterMatch::Matched(student, score) => Suggestion {
            name: student.name.clone(),
            student_id: student.student_id.clone(),
            match_percent: Some((score * 100.0).round_ties_even()),
            candidates: Vec::new(),
        },
        RosterMatch::Ambiguous(students) => Suggestion {
            candidates: students
                .into_iter()
                .map(|student| IdentityCandidate {
                    student_id: student.student_id.clone(),
                    name: student.name.clone(),
                })
                .collect(),
            ..Suggestion::default()
        },
        RosterMatch::Unmatched => Suggestion::default(),
    }
}

/// Say on a new paper whose it is, from its name and ID boxes: the roster's
/// student, or without a roster what the boxes say, marked to be checked.
pub(crate) fn name_paper(
    document: &mut SubmissionDocument,
    reading: Reading,
    roster: &[ScanStudent],
) {
    if !roster.is_empty() {
        let found = suggestion(&reading, roster);
        document.student_name = found.name;
        document.student_id = found.student_id;
        document.name_confidence = found.match_percent;
        document.id_candidates = found.candidates;
    } else if !(reading.name.is_empty() && reading.student_id.is_empty()) {
        document.student_name = reading.name;
        document.student_id = reading.student_id;
        document.name_confidence = reading.name_confidence;
        document.id_confidence = reading.id_confidence;
        document.identity_read = true;
    }
}

/// How many papers were matched to the roster (the contract's
/// `RosterMatches`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RosterMatches {
    pub matched: usize,
    pub ambiguous: usize,
    pub unmatched: usize,
}

/// Match every paper nobody named yet to the roster.
pub fn match_papers(
    course: &Course,
    assignment_id: &str,
) -> Result<RosterMatches, SubmissionError> {
    let roster = crop::roster(course)?;
    if roster.is_empty() {
        return Err(SubmissionError::Conflict(
            "Add students to the roster on the People page first.".into(),
        ));
    }
    // What was read from the page is matched again; a person's choice or an
    // earlier match is kept.
    let waiting: Vec<i64> = course
        .submissions(assignment_id)?
        .into_iter()
        .filter(|paper| paper.student_name.is_empty() || paper.read_from_page)
        .map(|paper| paper.id)
        .collect();
    let readings = in_parallel(&waiting, |&id| -> Result<_, SubmissionError> {
        let document = submissions::document(course, assignment_id, id)?;
        let picture = |path: &Option<String>| -> Option<Rgb> {
            let bytes = std::fs::read(asset_path(course, path.as_deref()?)?).ok()?;
            let image = image::load_from_memory(&bytes).ok()?.to_rgb8();
            Some(Rgb {
                width: image.width() as usize,
                height: image.height() as usize,
                data: image.into_raw(),
            })
        };
        let (name, id) = (
            picture(&document.name_image_path),
            picture(&document.id_image_path),
        );
        Ok(read(name.as_ref(), id.as_ref()))
    });
    let mut counts = RosterMatches::default();
    for (id, reading) in waiting.into_iter().zip(readings) {
        let reading = match reading {
            Ok(reading) => reading,
            // Removed meanwhile.
            Err(SubmissionError::NotFound(_)) => continue,
            Err(e) => return Err(e),
        };
        let found = suggestion(&reading, &roster);
        let count = match (found.name.is_empty(), found.candidates.is_empty()) {
            (true, true) => {
                counts.unmatched += 1;
                continue;
            }
            (true, false) => &mut counts.ambiguous,
            (false, _) => &mut counts.matched,
        };
        if suggest_student(course, assignment_id, id, &found)? {
            *count += 1;
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gradercraft_vision::ReadWord;

    fn student(id: &str, name: &str) -> ScanStudent {
        ScanStudent {
            student_id: id.into(),
            name: name.into(),
        }
    }

    fn class() -> Vec<ScanStudent> {
        vec![
            student("111111111", "Tommy Liu"),
            student("222222222", "Andrew Cortes"),
            student("333333333", "John Smith"),
            student("444444444", "John Smith"),
            student("555555555", "Amy Liu"),
            student("666666666", "Tommy Park"),
        ]
    }

    fn matched(id: &str, name: &str, roster: &[ScanStudent]) -> Vec<String> {
        match match_student(id, name, roster) {
            RosterMatch::Matched(student, _) => vec![student.student_id.clone()],
            RosterMatch::Ambiguous(students) => {
                let mut ids: Vec<_> = students.iter().map(|s| s.student_id.clone()).collect();
                ids.sort();
                ids
            }
            RosterMatch::Unmatched => Vec::new(),
        }
    }

    #[test]
    fn likeness_is_the_share_of_text_in_common() {
        for (a, b, expected) in [
            ("", "", 1.0),
            ("abcd", "bcde", 0.75),
            ("tommy liu", "tommy llu", 16.0 / 18.0),
            ("123456789", "123456780", 16.0 / 18.0),
            ("andy", "andrew", 0.6),
        ] {
            assert!((likeness(a, b) - expected).abs() < 1e-12, "{a} {b}");
        }
    }

    #[test]
    fn names_are_compared_without_order_accents_or_misread_digits() {
        assert_eq!(name_words("T0mmy L1u"), ["tommy", "llu"]);
        assert_eq!(
            name_words("José O'Brien-Smith"),
            ["jose", "obrien", "smith"]
        );
        for read in ["Liu, Tommy", "Liu Tommy", "TOMMY LIU", "tommy  liu"] {
            assert_eq!(name_likeness(read, "Tommy Liu").0, 1.0, "{read}");
        }
        assert!(name_likeness("T0mmy L1u", "Tommy Liu").0 >= NAME_SCORE);
        for (read, name, part) in [
            ("Tommy", "Tommy Liu", true),
            ("T. Liu", "Tommy Liu", true),
            ("Liu T", "Tommy Liu", true),
            ("Andy Cortes", "Andrew Cortes", true),
            ("T", "Tommy Liu", false),
            ("Amy Smith", "Tommy Liu", false),
            ("Tommy Smith", "Andrew Liu", false),
            ("", "Tommy Liu", false),
        ] {
            assert_eq!(name_likeness(read, name).1, part, "{read}");
        }
    }

    #[test]
    fn a_paper_goes_to_one_student_or_to_a_person_to_choose() {
        let class = class();
        for (id, name, expected) in [
            ("111111111", "Tommy Liu", &["111111111"][..]),
            ("111-111 111", "", &["111111111"]),
            ("", "T0mmy L1u", &["111111111"]),
            ("1", "Andy Cortes", &["222222222"]),
            ("", "John Smith", &["333333333", "444444444"]),
            ("", "Liu", &["111111111", "555555555"]),
            ("", "Nobody Here", &[]),
            ("", "", &[]),
        ] {
            assert_eq!(matched(id, name, &class), expected, "{id} {name}");
        }
        // Part of a name is a match to check.
        assert_eq!(
            match_student("", "Andy Cortes", &class),
            RosterMatch::Matched(&class[1], PARTIAL_NAME_SCORE)
        );
        // One digit misread, between two students: only the name decides.
        let near = [
            student("123456780", "Ana Park"),
            student("123456781", "Ben Ortiz"),
        ];
        assert_eq!(matched("123456789", "", &near).len(), 2);
        assert_eq!(matched("123456789", "Ben Ortiz", &near), ["123456781"]);
    }

    #[test]
    fn a_box_gives_what_was_written_without_its_label() {
        let line = |text: &str, left: f64, score: f32| ReadLine {
            text: text.into(),
            bounds: [left, 0.0, left + 100.0, 20.0],
            score,
            words: text
                .split(' ')
                .enumerate()
                .map(|(i, word)| ReadWord {
                    text: word.into(),
                    start: 0,
                    bounds: [
                        left + i as f64 * 30.0,
                        0.0,
                        left + i as f64 * 30.0 + 20.0,
                        20.0,
                    ],
                })
                .collect(),
        };
        let name = [line("Tommy Liu.", 200.0, 0.9), line("Name:", 10.0, 0.99)];
        let (text, sure) = field_text(&name, Field::Name, 500.0);
        assert_eq!(text, "Tommy Liu");
        assert!((sure.unwrap() - 90.0).abs() < 1e-3);
        let id = [line("Student ID: 14 20769", 10.0, 0.8)];
        assert_eq!(field_text(&id, Field::StudentId, 500.0).0, "1420769");
        let blank = [line("Name:", 10.0, 0.99)];
        assert_eq!(
            field_text(&blank, Field::Name, 500.0),
            (String::new(), None)
        );
    }
}
