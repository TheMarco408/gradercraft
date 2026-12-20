//! Which choice a student marked on each multiple-choice question, measured
//! against the blank assignment without AI.
//!
//! The choices are found in the blank PDF's own text by the question's
//! wording; the student's page is laid on it, and
//! [`gradercraft_vision::marked_choice`] says what was marked. Any doubt, or
//! an assignment without a text layer, leaves the question for a person.

use crate::crop::Crop;
use crate::page_match::in_parallel;
use crate::pdf::{PageWord, PdfDocument, PdfError};
use crate::qa::question_types::QuestionType;
use crate::qa::{QaItem, QaQuestion, qa_question_type};
use gradercraft_vision::{
    Gray, MARKS_DPI, Marked, PageFeatures, Rgb, align, laid_on, marked_choice, page_features,
};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

/// How much of a question's wording is looked for, the longer first, and
/// the least that says enough.
const WORDING: [usize; 2] = [60, 30];
const LEAST_WORDING: usize = 20;

/// How sure a reading is, from 0 to 100: less when other choices are
/// crossed out.
const SURE: f64 = 90.0;
const SURE_WITH_CROSSED: f64 = 80.0;

/// A printed choice: its letter, and where it is as fractions of the page.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    letter: char,
    bounds: [f64; 4],
}

/// A choice read from a student's mark.
#[derive(Debug, Clone, PartialEq)]
pub struct ChoiceReading {
    pub letter: char,
    pub confidence: f64,
}

/// The multiple-choice questions of a version, as (id, wording).
pub fn choice_questions(questions: &[QaQuestion]) -> Vec<(String, String)> {
    let one_choice = |item: QaItem<'_>| qa_question_type(item) == QuestionType::MultipleChoice;
    let mut found = Vec::new();
    for question in questions {
        if question.subquestions.is_empty() && one_choice(QaItem::Question(question)) {
            found.push((question.id.clone(), question.prompt.clone()));
        }
        for part in &question.subquestions {
            if one_choice(QaItem::Subquestion(part)) {
                found.push((part.id.clone(), part.prompt.clone()));
            }
        }
    }
    found
}

/// Words only, in lower case: how wording is compared.
fn squashed(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn lines(words: &[PageWord]) -> Vec<Vec<&PageWord>> {
    let mut lines: BTreeMap<usize, Vec<&PageWord>> = BTreeMap::new();
    for word in words {
        lines.entry(word.line).or_default().push(word);
    }
    lines.into_values().collect()
}

/// Choices lettered A, B, C, ... in reading order, two or more.
fn choice_groups(words: &[PageWord]) -> Vec<Vec<Choice>> {
    static LETTER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\(?([A-Ea-e])[).:]$").expect("a pattern"));
    let letter = |word: &PageWord| -> Option<char> {
        let found = LETTER.captures(&word.text)?;
        Some(found[1].chars().next()?.to_ascii_uppercase())
    };
    let mut choices: Vec<Choice> = Vec::new();
    for line in lines(words) {
        let mut open = false;
        for word in line {
            if let Some(letter) = letter(word) {
                choices.push(Choice {
                    letter,
                    bounds: word.bounds,
                });
                open = true;
            } else if let Some(choice) = choices.last_mut().filter(|_| open) {
                let [left, top, right, bottom] = word.bounds;
                let at = &mut choice.bounds;
                *at = [
                    at[0].min(left),
                    at[1].min(top),
                    at[2].max(right),
                    at[3].max(bottom),
                ];
            }
        }
    }
    // Choices side by side stand on one line, give or take.
    let row = |choice: &Choice| (choice.bounds[1] * 264.0).round() as i64;
    choices.sort_by(|a, b| {
        row(a)
            .cmp(&row(b))
            .then(a.bounds[0].total_cmp(&b.bounds[0]))
    });
    let mut groups: Vec<Vec<Choice>> = Vec::new();
    for choice in choices {
        match groups.last_mut() {
            Some(group)
                if group
                    .last()
                    .is_some_and(|last| choice.letter as u32 == last.letter as u32 + 1) =>
            {
                group.push(choice);
            }
            _ if choice.letter == 'A' => groups.push(vec![choice]),
            // Not a choice: what follows does not go on the last group.
            _ => groups.push(Vec::new()),
        }
    }
    groups.retain(|group| group.len() >= 2);
    groups
}

/// The choices printed under the question that starts with `wording`.
fn choices_under(words: &[PageWord], wording: &str) -> Option<Vec<Choice>> {
    let top = lines(words)
        .into_iter()
        .filter(|line| {
            let text: Vec<&str> = line.iter().map(|word| word.text.as_str()).collect();
            squashed(&text.join(" ")).contains(wording)
        })
        .filter_map(|line| {
            line.iter()
                .map(|word| word.bounds[1])
                .min_by(f64::total_cmp)
        })
        .max_by(f64::total_cmp)?;
    choice_groups(words)
        .into_iter()
        .find(|group| group[0].bounds[1] >= top - 1.0 / 792.0)
}

/// The page (from 0) and choices of a question.
fn locate(pages: &[Vec<PageWord>], prompt: &str) -> Option<(usize, Vec<Choice>)> {
    // Printed as "(2 pts)" where the key says "(2 points)".
    static POINTS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^\s*(?:\d+[.)]\s*)?\(\s*\d+(?:\.\d+)?\s*(?:points?|pts?\.?|marks?)\s*\)\s*",
        )
        .expect("a pattern")
    });
    let prompt = POINTS.replace(prompt, "");
    let prompt = prompt.trim();
    WORDING.iter().find_map(|&length| {
        let start: String = prompt.chars().take(length).collect();
        if start.chars().count() < length.min(LEAST_WORDING) {
            return None;
        }
        let wording = squashed(&start);
        if wording.is_empty() {
            return None;
        }
        pages
            .iter()
            .enumerate()
            .find_map(|(index, words)| Some((index, choices_under(words, &wording)?)))
    })
}

/// A page drawn at the size marks are measured at.
fn drawn(document: &PdfDocument, index: usize) -> Result<(Gray, PageFeatures), PdfError> {
    let page = document.render_page(index, MARKS_DPI)?;
    let gray = Rgb {
        width: page.width as usize,
        height: page.height as usize,
        data: page.rgb,
    }
    .to_gray();
    let features = page_features(&gray);
    Ok((gray, features))
}

/// Pages drawn several at a time: finding a page's features is the slow part.
fn draw_all(
    document: &PdfDocument,
    pages: BTreeSet<usize>,
) -> Result<BTreeMap<usize, (Gray, PageFeatures)>, PdfError> {
    let pages: Vec<usize> = pages.into_iter().collect();
    in_parallel(&pages, |&page| Ok((page, drawn(document, page)?)))
        .into_iter()
        .collect()
}

/// A version's blank assignment, ready to read papers against.
pub struct ChoiceReader {
    /// Each question whose choices were found: its page and choices.
    questions: HashMap<String, (usize, Vec<Choice>)>,
    pages: BTreeMap<usize, (Gray, PageFeatures)>,
}

impl ChoiceReader {
    /// `None` when no question's choices can be found on the PDF.
    pub fn new(
        template: Vec<u8>,
        questions: &[(String, String)],
    ) -> Result<Option<Self>, PdfError> {
        if questions.is_empty() {
            return Ok(None);
        }
        let document = PdfDocument::open(template)?;
        let words = (0..document.page_count())
            .map(|page| document.page_words(page))
            .collect::<Result<Vec<_>, _>>()?;
        let questions: HashMap<_, _> = questions
            .iter()
            .filter_map(|(id, prompt)| Some((id.clone(), locate(&words, prompt)?)))
            .collect();
        let wanted: BTreeSet<usize> = questions.values().map(|(page, _)| *page).collect();
        let pages = draw_all(&document, wanted)?;
        Ok((!questions.is_empty()).then_some(Self { questions, pages }))
    }

    /// Read a paper's marked choices: the questions with a clear mark.
    pub fn read(
        &self,
        pdf: &[u8],
        answers: &[(String, Option<Crop>)],
    ) -> Result<HashMap<String, ChoiceReading>, PdfError> {
        let document = PdfDocument::open(pdf.to_vec())?;
        let wanted: BTreeSet<usize> = answers
            .iter()
            .filter(|(id, _)| self.questions.contains_key(id))
            .filter_map(|(_, crop)| crop.as_ref())
            .flat_map(|crop| &crop.segments)
            .map(|segment| segment.page_number as usize - 1)
            .collect();
        let students = draw_all(&document, wanted)?;
        let mut aligned: HashMap<(usize, usize), Option<Gray>> = HashMap::new();
        let mut found = HashMap::new();
        for (id, crop) in answers {
            let (Some((on, choices)), Some(crop)) = (self.questions.get(id), crop) else {
                continue;
            };
            let (template, reference) = &self.pages[on];
            for segment in &crop.segments {
                let page = segment.page_number as usize - 1;
                let student = aligned.entry((page, *on)).or_insert_with(|| {
                    let (gray, features) = &students[&page];
                    let alignment = align(features, reference)?;
                    Some(laid_on(gray, &alignment, template.width, template.height))
                });
                // Not the page with the choices: the answer's next box may be.
                let Some(student) = student else {
                    continue;
                };
                let (width, height) = (template.width as f64, template.height as f64);
                let places: Vec<[f64; 4]> = choices
                    .iter()
                    .map(|choice| {
                        let [left, top, right, bottom] = choice.bounds;
                        [left * width, top * height, right * width, bottom * height]
                    })
                    .collect();
                if let Marked::Choice {
                    index,
                    others_crossed,
                } = marked_choice(student, template, &places)
                {
                    let reading = ChoiceReading {
                        letter: choices[index].letter,
                        confidence: if others_crossed {
                            SURE_WITH_CROSSED
                        } else {
                            SURE
                        },
                    };
                    found.insert(id.clone(), reading);
                }
                break;
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qa::parse_qa_markdown;
    use crate::submissions::SourceSegment;

    fn sample(path: &str) -> Vec<u8> {
        let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
        std::fs::read(samples.join(path)).unwrap()
    }

    fn words(lines: &[(f64, &str)]) -> Vec<PageWord> {
        lines
            .iter()
            .enumerate()
            .flat_map(|(line, (top, text))| {
                text.split(' ').enumerate().map(move |(i, word)| PageWord {
                    text: word.into(),
                    bounds: [
                        0.1 + i as f64 * 0.1,
                        *top,
                        0.18 + i as f64 * 0.1,
                        top + 0.015,
                    ],
                    line,
                })
            })
            .collect()
    }

    #[test]
    fn choices_are_found_under_their_question() {
        let page = words(&[
            (0.10, "1. First question"),
            (0.13, "A) one"),
            (0.16, "B) two"),
            (0.19, "C) three"),
            (0.30, "2. Second question"),
            (0.33, "(a) red (b) green (c) blue"),
        ]);
        let letters = |wording: &str| -> Option<String> {
            Some(
                choices_under(&page, wording)?
                    .iter()
                    .map(|c| c.letter)
                    .collect(),
            )
        };
        assert_eq!(letters("first question").as_deref(), Some("ABC"));
        let side = choices_under(&page, "second question").unwrap();
        assert_eq!(side.len(), 3);
        assert!(side[0].bounds[2] < side[1].bounds[0]);
        assert_eq!(letters("not on the page"), None);
        // "B) D)" is no list of choices.
        let odd = words(&[(0.1, "Why this one"), (0.2, "B) two"), (0.3, "D) four")]);
        assert_eq!(choices_under(&odd, "why this one"), None);
    }

    /// Read off the sample papers by eye: what each student circled on
    /// questions 5 and 6.
    const CIRCLED: [[char; 2]; 5] = [['B', 'B'], ['B', 'C'], ['B', 'B'], ['B', 'C'], ['B', 'C']];

    #[test]
    fn the_sample_students_choices_are_read() {
        let key = String::from_utf8(sample("Answer Key/course-default-answer-key.md")).unwrap();
        let questions = choice_questions(&parse_qa_markdown(&key).unwrap().questions);
        assert_eq!(questions.len(), 2);
        let template = sample("Assignment Template/Course Default Assignment.pdf");
        let reader = ChoiceReader::new(template, &questions).unwrap().unwrap();
        assert_eq!(reader.questions.len(), 2);
        for (student, circled) in CIRCLED.iter().enumerate() {
            let paper = sample(&format!(
                "Course Assignment Scan/student-pdfs/submission-000{}.pdf",
                student + 1
            ));
            // The first paper misses a page before these questions.
            let pages = PdfDocument::open(paper.clone()).unwrap().page_count();
            let answers: Vec<(String, Option<Crop>)> = questions
                .iter()
                .zip([4, 5])
                .map(|((id, _), printed)| {
                    let segment = SourceSegment {
                        page_number: printed + pages as i64 - 8,
                        bbox_norm: [0.0, 0.0, 1.0, 1.0],
                    };
                    let crop = Crop {
                        image: Rgb::filled(1, 1, [255; 3]),
                        segments: vec![segment],
                    };
                    (id.clone(), Some(crop))
                })
                .collect();
            let read = reader.read(&paper, &answers).unwrap();
            for ((id, _), letter) in questions.iter().zip(circled) {
                assert_eq!(
                    read.get(id).map(|reading| reading.letter),
                    Some(*letter),
                    "student {} {id}",
                    student + 1
                );
            }
        }
    }
}
