//! The PDF a student gets back: their paper, the score of each question as a
//! comment beside its answer, and a grade summary at the end.
//!
//! Text uses the bundled Computer Modern fonts; a
//! character they lack (Chinese, emoji) is shown as "?" on the summary page,
//! but is whole in the comment beside the answer.

use crate::pdf::generate::PageOps;
use crate::pdf::generate::canvas::render_pdf;
use crate::pdf::generate::constants::{COLOR_BLACK, Color, LETTER_H, LETTER_W};
use crate::pdf::generate::fonts::{FontKind, Fonts};
use crate::pdf::{Note, PdfError, add_notes, merge_pdfs, shown_sizes};
use crate::qa::format_g;
use crate::qa::question_types::humanize_question_label;
use crate::submissions::{SubmissionDocument, SubmissionQuestion};

const MARGIN: f64 = 54.0;
const RED: Color = (0.8, 0.0, 0.0);

fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "?".into(), format_g)
}

/// Points added up. Starting from 0 matters: `sum` of nothing is -0, which
/// would be written as "-0".
pub(crate) fn added(points: impl Iterator<Item = f64>) -> f64 {
    points.fold(0.0, |sum, points| sum + points)
}

fn totals(paper: &SubmissionDocument) -> (f64, f64) {
    (
        added(paper.questions.iter().filter_map(|q| q.points_awarded)),
        added(paper.questions.iter().filter_map(|q| q.possible_points)),
    )
}

/// What the comment beside an answer says; empty when there is nothing to.
fn comment(question: &SubmissionQuestion) -> String {
    let mut parts = Vec::new();
    if let Some(points) = question.points_awarded {
        let possible = question
            .possible_points
            .map(|p| format!("/{}", format_g(p)));
        parts.push(format!(
            "Score: {}{}",
            format_g(points),
            possible.unwrap_or_default()
        ));
    }
    let analysis = question.analysis.trim();
    if !analysis.is_empty() {
        parts.push(analysis.to_string());
    }
    parts.join("\n\n")
}

/// How far apart notes at the same spot are put, in points.
const NOTE_STEP: f64 = 26.0;

/// `paper`'s PDF with its grades on it.
pub fn feedback_pdf(source: &[u8], paper: &SubmissionDocument) -> Result<Vec<u8>, PdfError> {
    let sizes = shown_sizes(source)?;
    let (awarded, possible) = totals(paper);
    let score = format!(
        "Total Score: {} / {}",
        format_g(awarded),
        format_g(possible)
    );
    let width = sizes.first().map_or(LETTER_W, |size| size.0);
    let mut notes = vec![Note::Line {
        page: 0,
        area: [width - 160.0, 20.0, width - 10.0, 50.0],
        // About 22 letters fit at 14 points.
        size: (14.0 * 22.0 / score.len() as f64).min(14.0),
        text: score,
        color: [0.8, 0.0, 0.0],
    }];
    for question in &paper.questions {
        let text = comment(question);
        let Some(place) = question
            .source_segments
            .first()
            .filter(|_| !text.is_empty())
        else {
            continue;
        };
        let page = usize::try_from(place.page_number - 1).unwrap_or(usize::MAX);
        let (width, height) = *sizes
            .get(page)
            .ok_or(PdfError::NoPage(page.saturating_add(1)))?;
        let [x, y, ..] = place.bbox_norm;
        let mut at = (
            (x * width - 28.0).max(12.0),
            (y * height + 4.0).clamp(12.0, height - 24.0),
        );
        // Questions shown as whole pages all start at the same corner: each
        // note goes below the one before, so every one can be opened.
        while at.1 + NOTE_STEP < height - 24.0
            && notes.iter().any(|note| {
                matches!(note, Note::Comment { page: other, at: taken, .. }
                    if *other == page && *taken == at)
            })
        {
            at.1 += NOTE_STEP;
        }
        notes.push(Note::Comment { page, at, text });
    }
    let summary = summary_pages(paper)?;
    merge_pdfs(&[&add_notes(source, &notes)?, &summary])
}

/// Draws lines down a page, and starts the next one when it is full.
struct Writer<'a> {
    fonts: &'a Fonts,
    pages: Vec<PageOps>,
    y: f64,
}

type Line = (String, f64, FontKind, Color);

impl Writer<'_> {
    /// `text` cut into lines that fit between the margins.
    fn lines(&self, text: &str, size: f64, font: FontKind, color: Color) -> Vec<Line> {
        let face = self.fonts.face(font);
        let text = face.drawable(text);
        let fits = |text: &str| face.text_length(text, size) <= LETTER_W - 2.0 * MARGIN;
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let line = lines.last_mut().expect("there is always a line");
            let longer = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if fits(&longer) {
                *line = longer;
                continue;
            }
            // A word longer than a line (a web address) is cut.
            let mut rest = if line.is_empty() {
                std::mem::take(line)
            } else {
                String::new()
            };
            for letter in word.chars() {
                rest.push(letter);
                if !fits(&rest) {
                    rest.pop();
                    lines.push(std::mem::replace(&mut rest, letter.to_string()));
                }
            }
            lines.push(rest);
            lines.retain(|line| !line.is_empty());
        }
        lines
            .into_iter()
            .map(|line| (line, size, font, color))
            .collect()
    }

    fn room(&mut self, height: f64) {
        if self.y + height > LETTER_H - MARGIN && self.y > MARGIN {
            self.pages.push(PageOps::default());
            self.y = MARGIN;
        }
    }

    fn write(&mut self, lines: &[Line]) {
        for (text, size, font, color) in lines {
            self.room(size * 1.4);
            let page = self.pages.last_mut().expect("there is always a page");
            page.text(MARGIN, self.y + size, text, *size, *font, *color);
            self.y += size * 1.4;
        }
    }
}

fn student_label(paper: &SubmissionDocument) -> String {
    let (name, id) = (paper.student_name.trim(), paper.student_id.trim());
    match (name.is_empty(), id.is_empty()) {
        (true, true) => "Unidentified student".into(),
        (true, false) => format!("Student ID: {id}"),
        (false, true) => name.into(),
        (false, false) => format!("{name} · ID: {id}"),
    }
}

fn summary_lines(paper: &SubmissionDocument, fonts: &Fonts) -> Vec<PageOps> {
    use FontKind::{Bold, Regular};
    let mut writer = Writer {
        fonts,
        pages: vec![PageOps::default()],
        y: MARGIN,
    };
    let title = match paper.assignment_title.as_str() {
        "" => "Assignment",
        title => title,
    };
    let title = match paper.assignment_version.as_deref() {
        None | Some("") => title.to_string(),
        Some(version) => format!("{title} ({version})"),
    };
    let (awarded, possible) = totals(paper);
    let total = format!("Total: {} / {}", format_g(awarded), format_g(possible));
    writer.write(&writer.lines("Grade Summary", 18.0, Bold, COLOR_BLACK));
    writer.y += 4.0;
    for (text, size, font, color) in [
        (title, 12.0, Regular, (0.3, 0.3, 0.3)),
        (student_label(paper), 11.0, Regular, COLOR_BLACK),
        (total, 13.0, Bold, RED),
    ] {
        writer.write(&writer.lines(&text, size, font, color));
    }
    writer.y += 6.0;
    let y = writer.y;
    writer.pages[0].line(MARGIN, y, LETTER_W - MARGIN, y, (0.7, 0.7, 0.7), 0.8);
    writer.y += 12.0;

    for question in &paper.questions {
        let label = humanize_question_label(&question.question_id);
        let possible = number(question.possible_points);
        let head = match question.points_awarded {
            Some(points) => format!("{label}: {} / {possible}", format_g(points)),
            None => format!("{label}: not yet graded (out of {possible})"),
        };
        let mut block = writer.lines(&head, 11.0, Bold, COLOR_BLACK);
        if !question.rubric_labels.is_empty() {
            let rubric = format!("Rubric: {}", question.rubric_labels.join(", "));
            block.extend(writer.lines(&rubric, 10.0, Regular, (0.25, 0.25, 0.25)));
        }
        let analysis = question.analysis.trim();
        if !analysis.is_empty() {
            let comment = format!("Comment: {analysis}");
            block.extend(writer.lines(&comment, 10.0, Regular, (0.15, 0.15, 0.15)));
        }
        // A question stays on one page when it fits on one.
        writer.room(block.iter().map(|(_, size, ..)| size * 1.4).sum::<f64>() + 8.0);
        writer.write(&block);
        writer.y += 8.0;
    }
    writer.pages
}

fn summary_pages(paper: &SubmissionDocument) -> Result<Vec<u8>, PdfError> {
    let fonts = Fonts::new();
    let pages = summary_lines(paper, &fonts);
    render_pdf(&pages, LETTER_W, LETTER_H, &fonts).map_err(PdfError::Damaged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::PdfDocument;
    use crate::submissions::SourceSegment;

    fn paper() -> SubmissionDocument {
        SubmissionDocument {
            student_name: "Ann Li".into(),
            student_id: "7".into(),
            assignment_title: "Quiz".into(),
            assignment_version: Some("B".into()),
            questions: vec![
                SubmissionQuestion {
                    question_id: "q1".into(),
                    possible_points: Some(4.0),
                    points_awarded: Some(2.5),
                    rubric_labels: vec!["Partial".into()],
                    analysis: "Good start.\nSee 好.".into(),
                    source_segments: vec![SourceSegment {
                        page_number: 1,
                        bbox_norm: [0.1, 0.3, 0.5, 0.1],
                    }],
                    ..SubmissionQuestion::default()
                },
                SubmissionQuestion {
                    question_id: "q2".into(),
                    possible_points: Some(6.0),
                    ..SubmissionQuestion::default()
                },
            ],
            ..SubmissionDocument::default()
        }
    }

    #[test]
    fn the_summary_names_the_student_and_every_question() {
        let pages = summary_lines(&paper(), &Fonts::new());
        assert_eq!(pages.len(), 1);
        assert_eq!(
            pages[0].texts(),
            [
                "Grade Summary",
                "Quiz (B)",
                "Ann Li · ID: 7",
                "Total: 2.5 / 10",
                "Question 1: 2.5 / 4",
                "Rubric: Partial",
                "Comment: Good start. See ?.",
                "Question 2: not yet graded (out of 6)",
            ]
        );
        assert_eq!(
            comment(&paper().questions[0]),
            "Score: 2.5/4\n\nGood start.\nSee 好."
        );
    }

    #[test]
    fn a_long_comment_goes_on_over_pages_and_long_words_are_cut() {
        let mut paper = paper();
        paper.questions[0].analysis = format!("{} {}", "word ".repeat(4000), "x".repeat(400));
        let fonts = Fonts::new();
        let pages = summary_lines(&paper, &fonts);
        assert!(pages.len() > 2);
        let mut letters = 0;
        for text in pages.iter().flat_map(PageOps::texts) {
            assert!(
                fonts.width(text, 10.0, false) <= LETTER_W - 2.0 * MARGIN + 1.0,
                "{text}"
            );
            letters += text.matches('x').count();
        }
        assert_eq!(letters, 400);
    }

    #[test]
    fn the_paper_keeps_its_pages_and_gets_a_summary() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../samples/Course Assignment Scan/student-pdfs/submission-0002.pdf"
        );
        let source = std::fs::read(path).unwrap();
        let made = feedback_pdf(&source, &paper()).unwrap();
        let made = PdfDocument::open(made).unwrap();
        assert_eq!(made.page_count(), 9);
        let before = PdfDocument::open(source).unwrap();
        // Page 2 has no note: it is as it was. Page 1 has.
        assert_eq!(
            made.render_page(1, 50).unwrap(),
            before.render_page(1, 50).unwrap()
        );
        assert_ne!(
            made.render_page(0, 50).unwrap(),
            before.render_page(0, 50).unwrap()
        );
    }
}
