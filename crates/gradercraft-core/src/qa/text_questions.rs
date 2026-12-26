//! Questions with their answers, written as plain text: the text2qti format
//! with GraderCraft's additions ("1)", "Q1.", parts "1a)", points on the
//! question's own line, "Answer: ..." lines), and the answer key they make.

use super::points::format_points;
use super::render::render_frontmatter_field;
use super::text::{rstrip, splitlines, strip};
use regex::Regex;
use std::sync::LazyLock;

/// What a question is worth when the text states no points.
const DEFAULT_QUESTION_POINTS: f64 = 10.0;

macro_rules! patterns {
    ($($name:ident = $pattern:expr;)*) => {
        $(static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("a valid pattern"));)*
    };
}

patterns! {
    TITLE = r"(?i)^\s*Quiz\s+title\s*:\s*(.*)$";
    DESCRIPTION = r"(?i)^\s*Quiz\s+description\s*:\s*(.*)$";
    OUTCOME = r"(?i)^\s*Outcomes?\s*:\s*(.*)$";
    POINTS = r"(?i)^\s*Points(?:\s+possible)?\s*:\s*([0-9]+(?:\.[0-9]+)?)\s*$";
    GROUP_TITLE = r"^\s*Title\s*:\s*(.*)$";
    // A bare "1:" is no question: that is how a time or a ratio starts.
    QUESTION = r"(?i)^\s*(?:(?:Q|Question|Problem)\s*([0-9]+)\s*[.):]|([0-9]+)\s*[.)])\s+(.+?)\s*$";
    // The number is what makes a part: a bare "a)" is an option. The closing
    // mark is required, so "1. a quick question" is still question 1.
    PART = r"(?i)^\s*(?:(?:Q|Question|Problem)\s*)?([0-9]+)\s*(?:\.?([a-z])[.)]|\(([a-z])\)[.:]?)\s+(.+?)\s*$";
    INLINE_POINTS = r"(?i)\s*[(\[]\s*([0-9]+(?:\.[0-9]+)?)\s*(?:points?|pts?|marks?)\s*[)\]]\s*";
    OPTION = r"^\s*(\*?)([a-zA-Z])\)\s+(.+?)\s*$";
    CHECK_OPTION = r"^\s*\[([ *xX])\]\s+(.+?)\s*$";
    NUMERIC = r"^\s*=\s+(.+?)\s*$";
    SHORT = r"^\s*\*\s+(.+?)\s*$";
    FREE_RESPONSE = r"^\s*_{3,}\s*$";
    ANSWER = r"(?i)^\s*(?:Answers?|Ans|Solution)\s*:\s*(.*?)\s*$";
    CHOICE_LETTERS = r"^[a-zA-Z]\)?(?:\s*(?:,|/|&|\band\b|\s)\s*[a-zA-Z]\)?)*$";
    CODE_FENCE = r"^\s*(```|~~~)";
}

#[derive(Debug, Clone, PartialEq)]
struct Choice {
    label: String,
    text: String,
    correct: bool,
}

/// A question, or a part of one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextQuestion {
    pub number: u64,
    /// A part's letter; empty for a whole question.
    pub label: String,
    /// The points on its own line, else those of the `Points:` line above.
    pub points: Option<f64>,
    points_inline: bool,
    prompt: Vec<String>,
    choices: Vec<Choice>,
    short_answers: Vec<String>,
    numeric_answer: Option<String>,
    free_response: bool,
    outcomes: Vec<String>,
    pub parts: Vec<TextQuestion>,
}

impl TextQuestion {
    fn new(number: u64, label: &str, text: &str, points: Option<f64>) -> Self {
        let (inline, prompt) = split_inline_points(text);
        Self {
            number,
            label: label.to_string(),
            points: inline.or(points),
            points_inline: inline.is_some(),
            prompt: vec![prompt],
            ..Self::default()
        }
    }

    fn has_answer_block(&self) -> bool {
        !self.choices.is_empty()
            || !self.short_answers.is_empty()
            || self.numeric_answer.is_some()
            || self.free_response
    }

    /// The accepted answers; for multiple choice, the correct letters.
    pub fn correct(&self) -> Vec<String> {
        if !self.choices.is_empty() {
            return self
                .choices
                .iter()
                .filter(|choice| choice.correct)
                .map(|choice| choice.label.to_uppercase())
                .collect();
        }
        match &self.numeric_answer {
            Some(answer) => vec![answer.clone()],
            None => self.short_answers.clone(),
        }
    }

    /// Record an "Answer:" line: the correct letters under a list of
    /// choices, else one accepted answer. Gives where the answer went, so a
    /// plain line after it can continue it.
    fn add_answer(&mut self, answer: &str) -> OpenAnswer {
        if answer.is_empty() {
            self.free_response = true;
            return OpenAnswer::Empty;
        }
        if !self.choices.is_empty() && CHOICE_LETTERS.is_match(answer) {
            let letters: Vec<String> = answer
                .replace("and", " ")
                .chars()
                .filter(char::is_ascii_alphabetic)
                .map(|c| c.to_ascii_lowercase().to_string())
                .collect();
            let is_choice = |letter: &String| {
                self.choices
                    .iter()
                    .any(|c| c.label.to_lowercase() == *letter)
            };
            if letters.iter().all(is_choice) {
                for choice in &mut self.choices {
                    choice.correct |= letters.contains(&choice.label.to_lowercase());
                }
                return OpenAnswer::None;
            }
        }
        if let Some(index) = self.short_answers.iter().position(|a| a == answer) {
            return OpenAnswer::At(index);
        }
        self.short_answers.push(answer.to_string());
        OpenAnswer::At(self.short_answers.len() - 1)
    }
}

/// The answer a plain line right after it continues.
#[derive(Clone, Copy, PartialEq)]
enum OpenAnswer {
    None,
    /// An "Answer:" line left empty.
    Empty,
    At(usize),
}

/// Take "(10 points)" out of a question's line, wherever it is written.
fn split_inline_points(text: &str) -> (Option<f64>, String) {
    let Some(found) = INLINE_POINTS.captures(text) else {
        return (None, strip(text).to_string());
    };
    let whole = found.get(0).expect("the whole match");
    let rest = format!("{} {}", &text[..whole.start()], &text[whole.end()..]);
    (
        found[1].parse().ok(),
        rest.split_whitespace().collect::<Vec<_>>().join(" "),
    )
}

/// The questions in `text`, in order.
pub fn parse_text_questions(text: &str) -> Vec<TextQuestion> {
    let mut questions: Vec<TextQuestion> = Vec::new();
    let mut points: Option<f64> = None;
    let mut outcomes: Vec<String> = Vec::new();
    let mut fence: Option<String> = None;
    let mut open = OpenAnswer::None;

    for raw in splitlines(text) {
        let line = rstrip(raw);
        let continued = std::mem::replace(&mut open, OpenAnswer::None);
        // Whatever this line is, the last part is what it adds to.
        let target = questions.last_mut().map(|question| {
            if question.parts.is_empty() {
                question
            } else {
                question.parts.last_mut().expect("a part")
            }
        });
        if let Some(target) = target {
            if let Some(marker) = &fence {
                target.prompt.push(line.to_string());
                if line.trim_start().starts_with(marker.as_str()) {
                    fence = None;
                }
                continue;
            }
            if let Some(found) = CODE_FENCE.captures(line)
                && !target.has_answer_block()
            {
                fence = Some(found[1].to_string());
                target.prompt.push(line.to_string());
                continue;
            }
        }
        if TITLE.is_match(line)
            || DESCRIPTION.is_match(line)
            || (questions.is_empty() && GROUP_TITLE.is_match(line))
        {
            continue;
        }
        if let Some(found) = POINTS.captures(line) {
            points = found[1].parse().ok();
            continue;
        }
        if let Some(found) = OUTCOME.captures(line) {
            let named = questions
                .last_mut()
                .map_or(&mut outcomes, |question| &mut question.outcomes);
            for name in found[1].split(',').map(strip).filter(|n| !n.is_empty()) {
                if !named.iter().any(|known| known == name) {
                    named.push(name.to_string());
                }
            }
            continue;
        }
        if let Some(found) = PART.captures(line)
            && let Ok(number) = found[1].parse()
        {
            let letter = found.get(2).or(found.get(3)).map_or("", |m| m.as_str());
            if questions.last().is_none_or(|q| q.number != number) {
                // "2a)" with no "2." above it: a question of parts only.
                questions.push(TextQuestion {
                    outcomes: outcomes.clone(),
                    ..TextQuestion::new(number, "", "", None)
                });
            }
            let part = TextQuestion::new(number, &letter.to_lowercase(), &found[4], points);
            questions.last_mut().expect("a question").parts.push(part);
            continue;
        }
        if let Some(found) = QUESTION.captures(line)
            && let Ok(number) = found
                .get(1)
                .or(found.get(2))
                .map_or("", |m| m.as_str())
                .parse()
        {
            questions.push(TextQuestion {
                outcomes: outcomes.clone(),
                ..TextQuestion::new(number, "", &found[3], points)
            });
            continue;
        }
        let Some(question) = questions.last_mut() else {
            continue;
        };
        let target = match question.parts.is_empty() {
            true => question,
            false => question.parts.last_mut().expect("a part"),
        };
        if let Some(found) = OPTION.captures(line) {
            target.choices.push(Choice {
                label: found[2].to_string(),
                text: found[3].to_string(),
                correct: !found[1].is_empty(),
            });
        } else if let Some(found) = CHECK_OPTION.captures(line) {
            let letter = char::from(b'a' + (target.choices.len() % 26) as u8);
            target.choices.push(Choice {
                label: letter.to_string(),
                text: found[2].to_string(),
                correct: &found[1] != " ",
            });
        } else if let Some(found) = NUMERIC.captures(line) {
            target.numeric_answer = Some(found[1].to_string());
        } else if let Some(found) = SHORT.captures(line) {
            target.short_answers.push(found[1].to_string());
        } else if let Some(found) = ANSWER.captures(line) {
            open = target.add_answer(&found[1]);
        } else if FREE_RESPONSE.is_match(line) {
            target.free_response = true;
        } else if continued != OpenAnswer::None && !strip(line).is_empty() {
            let index = match continued {
                OpenAnswer::At(index) => {
                    let answer = &mut target.short_answers[index];
                    answer.push(' ');
                    answer.push_str(strip(line));
                    index
                }
                _ => {
                    target.free_response = false;
                    target.short_answers.push(strip(line).to_string());
                    target.short_answers.len() - 1
                }
            };
            open = OpenAnswer::At(index);
        } else if !target.has_answer_block() {
            target.prompt.push(line.to_string());
        }
    }
    questions
}

/// `total` over `count` parts in whole points, the first parts taking any
/// remainder; `None` when a part would get nothing.
fn whole_split(total: f64, count: usize) -> Option<Vec<f64>> {
    if count < 1 || total.fract() != 0.0 || total < count as f64 {
        return None;
    }
    let (total, count) = (total as u64, count as u64);
    Some(
        (0..count)
            .map(|index| (total / count + u64::from(index < total % count)) as f64)
            .collect(),
    )
}

/// Each part's points: its own, else its share of what the question states
/// on its line, else the `Points:` line above, else the default.
fn part_points(question: &TextQuestion) -> Vec<f64> {
    let unstated = question.parts.iter().filter(|p| !p.points_inline).count();
    let claimed: f64 = question
        .parts
        .iter()
        .filter(|part| part.points_inline)
        .filter_map(|part| part.points)
        .sum();
    let mut shared = question
        .points
        .filter(|_| question.points_inline)
        .and_then(|points| whole_split(points - claimed, unstated))
        .map(Vec::into_iter);
    question
        .parts
        .iter()
        .map(|part| match (&mut shared, part.points) {
            (_, Some(points)) if part.points_inline => points,
            (Some(shares), _) => shares.next().unwrap_or(DEFAULT_QUESTION_POINTS),
            (None, points) => points.unwrap_or(DEFAULT_QUESTION_POINTS),
        })
        .collect()
}

fn render_prompt(lines: &mut Vec<String>, question: &TextQuestion, points: f64, indent: &str) {
    let mut prompt = question.prompt.iter();
    let first = prompt.next().map_or("", |line| strip(line));
    let bullet = format!("{indent}- ({} points) {first}", format_points(points));
    lines.push(rstrip(&bullet).to_string());
    for line in prompt {
        if strip(line).is_empty() {
            lines.push(String::new());
        } else {
            lines.push(format!("{indent}  {line}"));
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
}

fn render_answers(lines: &mut Vec<String>, question: &TextQuestion, points: f64, indent: &str) {
    if !question.choices.is_empty() {
        lines.push(format!("{indent}- **Choices**"));
        for choice in &question.choices {
            let letter = choice.label.to_uppercase();
            lines.push(format!("{indent}  - {letter}) {}", choice.text));
        }
    }
    let correct = question.correct();
    if !correct.is_empty() {
        lines.push(format!("{indent}- **Correct**"));
        lines.extend(correct.iter().map(|answer| format!("{indent}  - {answer}")));
    } else if question.choices.is_empty() {
        // Choices with none marked stay a question without a correct choice.
        lines.push(format!("{indent}- **Correct**"));
        lines.push(format!("{indent}  - (free response — manual grading)"));
    }
    lines.push(format!("{indent}- **Rubric**"));
    lines.push(format!("{indent}  - Correct (+0)"));
    let (half, all) = (format_points(points / 2.0), format_points(points));
    lines.push(format!("{indent}  - Partially Correct (-{half})"));
    lines.push(format!("{indent}  - Incorrect (-{all})"));
}

/// The answer key these questions make, each with a standard rubric.
pub fn render_text_questions(questions: &[TextQuestion], title: Option<&str>) -> String {
    let mut lines = vec!["---".to_string()];
    if let Some(title) = title.filter(|title| !title.is_empty()) {
        render_frontmatter_field(&mut lines, "title", title);
    }
    lines.extend(["questions_start_page: 1", "---", ""].map(str::to_string));
    for question in questions {
        if question.parts.is_empty() {
            let points = question.points.unwrap_or(DEFAULT_QUESTION_POINTS);
            render_prompt(&mut lines, question, points, "");
            render_answers(&mut lines, question, points, "  ");
        } else {
            let points = part_points(question);
            render_prompt(&mut lines, question, points.iter().sum(), "");
            for (part, points) in question.parts.iter().zip(points) {
                render_prompt(&mut lines, part, points, "  ");
                render_answers(&mut lines, part, points, "    ");
            }
        }
        let outcomes = question.outcomes.iter();
        lines.extend(outcomes.map(|outcome| format!("  - **Outcome** {outcome}")));
        lines.push(String::new());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qa::parse_qa_markdown;

    fn correct(text: &str) -> Vec<Vec<String>> {
        parse_text_questions(text)
            .iter()
            .map(TextQuestion::correct)
            .collect()
    }

    #[test]
    fn answers_are_read_however_they_are_marked() {
        assert_eq!(
            correct(
                "1. Water?\nAnswer: H2O\nAnswer: Water\n2) Pick\na) 3\n*b) 4\n\
                 Q3. Pick\na) x\nb) y\nc) z\nAnswer: a and c\n4. How many?\n= 5\n\
                 5. Long one\nAnswer:\nit runs\non\n\nProblem 6: free\n____\n"
            ),
            [
                vec!["H2O", "Water"],
                vec!["B"],
                vec!["A", "C"],
                vec!["5"],
                vec!["it runs on"],
                vec![],
            ]
        );
    }

    #[test]
    fn a_code_block_is_part_of_the_question() {
        let questions =
            parse_text_questions("1. Prints?\n```python\n2. not a question\n```\n* 7\n");
        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].prompt.len(), 4);
        assert_eq!(questions[0].correct(), ["7"]);
    }

    #[test]
    fn points_are_shared_over_parts_and_the_key_is_valid() {
        let questions = parse_text_questions(
            "1. Do these (10 points)\n1a) one (2 pts)\nAnswer: x\n1b) two\nAnswer: y\n1c) three\nAnswer: z\n\
             Points: 3\n2. Last\n*a) p\nb) q\n3a) only parts\nAnswer: r\n",
        );
        let key = render_text_questions(&questions, Some("Chapter 1: water"));
        let document = parse_qa_markdown(&key).unwrap_or_else(|e| panic!("{}\n{key}", e.message));
        assert_eq!(document.title.as_deref(), Some("Chapter 1: water"));
        let parts = |index: usize| -> Vec<f64> {
            let parts = &document.questions[index].subquestions;
            parts.iter().map(|part| part.points.value()).collect()
        };
        assert_eq!(parts(0), [2.0, 4.0, 4.0]);
        assert_eq!(document.questions[0].points.value(), 10.0);
        assert_eq!(document.questions[1].points.value(), 3.0);
        assert_eq!(document.questions[1].choices.len(), 2);
        assert_eq!(parts(2), [3.0]);
    }

    #[test]
    fn choices_with_none_marked_make_an_open_choice_question() {
        let questions = parse_text_questions("1. Pick\na) 3\nb) 4\nAnswer:\n");
        let key = parse_qa_markdown(&render_text_questions(&questions, None)).unwrap();
        assert_eq!(key.questions[0].choices.len(), 2);
        assert!(crate::qa::QaItem::Question(&key.questions[0]).awaits_choice());
    }
}
