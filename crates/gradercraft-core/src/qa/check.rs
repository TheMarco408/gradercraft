//! Checking an answer key: what stops it loading, and what is probably a
//! mistake. Warnings are never refusals:
//! a teacher may mean any of them.

use super::model::{QaDocument, QaItem, QaQuestion, QaRubricItem};
use super::parse::parse_qa_markdown;
use super::points::format_points;
use super::rubric::flatten_rubric_options;
use super::scoring::{ScoringMode, rubric_scoring_mode};
use super::text::quoted;

const TOLERANCE: f64 = 1e-6;

/// What checking a key found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyCheck {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// The warnings that belong to one question or part, as
    /// `(version, id, what is wrong)`.
    pub located: Vec<(String, String, String)>,
}

impl KeyCheck {
    fn warn(&mut self, id: &str, line: Option<usize>, version: &str, text: &str) {
        self.warnings
            .push(format!("{} {text}", where_is(id, line, version)));
        self.located
            .push((version.to_string(), id.to_string(), text.to_string()));
    }

    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

fn where_is(id: &str, line: Option<usize>, version: &str) -> String {
    let line = match line {
        Some(line) if line != 0 => format!(" (line {line})"),
        _ => String::new(),
    };
    let prefix = if version.is_empty() {
        String::new()
    } else {
        format!("version {version}, ")
    };
    format!("{prefix}{id}{line}")
}

fn versions(document: &QaDocument) -> Vec<(String, &Vec<QaQuestion>)> {
    if document.version_questions.is_empty() {
        vec![(String::new(), &document.questions)]
    } else {
        document
            .version_questions
            .iter()
            .map(|(name, questions)| (name.clone(), questions))
            .collect()
    }
}

/// The deltas of a rubric's standard items (criteria when it has them).
fn standard_deltas(rubric: &[QaRubricItem]) -> Vec<f64> {
    rubric
        .iter()
        .filter(|item| item.label != "Bonus")
        .flat_map(|item| {
            if item.subitems.is_empty() {
                vec![item.points_delta.unwrap_or(0.0)]
            } else {
                item.criteria()
                    .map(|sub| sub.points_delta.unwrap_or(0.0))
                    .collect()
            }
        })
        .collect()
}

/// Standard items that both award (+) and deduct (-).
fn mixed_signs(rubric: &[QaRubricItem]) -> bool {
    let values = standard_deltas(rubric);
    values.iter().any(|v| *v > TOLERANCE) && values.iter().any(|v| *v < -TOLERANCE)
}

/// Partial credit that gives what Correct or Incorrect already gives.
fn partial_credit_problem(rubric: &[QaRubricItem], points: f64) -> Option<String> {
    let partial = rubric
        .iter()
        .filter(|item| item.label != "Bonus")
        .find(|item| item.label == "Partially Correct")?;
    if !partial.subitems.is_empty() || points == 0.0 {
        return None;
    }
    let delta = partial.points_delta?;
    let positive = rubric_scoring_mode(&standard_deltas(rubric)) == ScoringMode::PositiveAwards;
    let awarded = if positive { delta } else { points + delta };
    if (awarded - points).abs() < TOLERANCE {
        return Some(format!(
            "gives full credit ({} pts) for Partially Correct, the same as Correct",
            format_points(points)
        ));
    }
    if awarded.abs() < TOLERANCE {
        return Some("gives no credit for Partially Correct, the same as Incorrect".into());
    }
    None
}

/// Every graded item of a question: its parts, or itself.
struct Graded<'a> {
    id: &'a str,
    line: Option<usize>,
    prompt: &'a str,
    points: f64,
    rubric: &'a [QaRubricItem],
    has_answer: bool,
    /// A choice question without a correct choice.
    awaits_choice: bool,
}

fn graded(question: &QaQuestion) -> Vec<Graded<'_>> {
    if question.subquestions.is_empty() {
        return vec![Graded {
            id: &question.id,
            line: question.source_line.0,
            prompt: &question.prompt,
            points: question.points.value(),
            rubric: &question.rubric,
            has_answer: !question.answers.is_empty()
                || question.correct_choice_label.is_some()
                || !question.correct_choice_labels.is_empty(),
            awaits_choice: QaItem::Question(question).awaits_choice(),
        }];
    }
    question
        .subquestions
        .iter()
        .map(|part| Graded {
            id: &part.id,
            line: part.source_line.0,
            prompt: &part.prompt,
            points: part.points.value(),
            rubric: &part.rubric,
            has_answer: !part.answers.is_empty()
                || part.correct_choice_label.is_some()
                || !part.correct_choice_labels.is_empty(),
            awaits_choice: QaItem::Subquestion(part).awaits_choice(),
        })
        .collect()
}

/// What is wrong with an answer key, or probably wrong.
pub fn check_answer_key(text: &str) -> KeyCheck {
    let mut result = KeyCheck::default();
    let document = match parse_qa_markdown(text) {
        Ok(document) => document,
        Err(error) => {
            result.errors.push(match error.location.line {
                Some(line) if line != 0 => format!("line {line}: {}", error.message),
                _ => error.message,
            });
            return result;
        }
    };
    let groups = versions(&document);
    if groups.iter().all(|(_, questions)| questions.is_empty()) {
        result.errors.push("the answer key has no questions".into());
        return result;
    }

    let mut shapes: Vec<(String, usize)> = Vec::new();
    for (version, questions) in &groups {
        let mut seen: Vec<(String, String)> = Vec::new();
        for question in questions.iter() {
            for item in graded(question) {
                let prompt = item
                    .prompt
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase();
                if !prompt.is_empty() {
                    match seen.iter().find(|(text, _)| *text == prompt) {
                        Some((_, first)) => {
                            let message = format!(
                                "has the same text as {first}: two copies of one question?"
                            );
                            result.warn(item.id, item.line, version, &message);
                        }
                        None => seen.push((prompt, item.id.to_string())),
                    }
                }
                if item.points == 0.0 {
                    result.warn(item.id, item.line, version, "is worth 0 points");
                }
                let labels: Vec<String> = flatten_rubric_options(item.rubric)
                    .iter()
                    .map(|option| option.label.to_lowercase())
                    .collect();
                let mut duplicates: Vec<&String> = labels
                    .iter()
                    .filter(|label| labels.iter().filter(|other| other == label).count() > 1)
                    .collect();
                duplicates.sort();
                duplicates.dedup();
                if !duplicates.is_empty() {
                    let names: Vec<String> = duplicates.iter().map(|d| quoted(d)).collect();
                    let message = format!(
                        "has the rubric option(s) {} more than once",
                        names.join(", ")
                    );
                    result.warn(item.id, item.line, version, &message);
                }
                if mixed_signs(item.rubric) {
                    result.warn(
                        item.id,
                        item.line,
                        version,
                        "has a rubric that both awards (+) and deducts (-) points; use one scoring method",
                    );
                }
                if let Some(problem) = partial_credit_problem(item.rubric, item.points) {
                    result.warn(item.id, item.line, version, &problem);
                }
                if item.awaits_choice {
                    result.warn(
                        item.id,
                        item.line,
                        version,
                        "has no correct choice yet, so its answers are not scored until you \
                         choose one",
                    );
                } else if !item.has_answer && item.rubric.is_empty() {
                    result.warn(
                        item.id,
                        item.line,
                        version,
                        "has no correct answer and no rubric, so nothing can grade it but you",
                    );
                }
            }
        }
        shapes.push((version.clone(), questions.len()));
    }

    if shapes.len() > 1 {
        let (reference_version, reference) = shapes[0].clone();
        for (version, count) in &shapes {
            if *count != reference {
                result.warnings.push(format!(
                    "version {version} has {count} question(s) and version \
                     {reference_version} has {reference}"
                ));
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUBRIC: &str =
        "  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-2)\n    - Incorrect (-5)\n";

    fn rubric(lines: &str) -> String {
        format!(
            "---\ntitle: Q\n---\n- (4 points) What?\n  - **Answer**\n    - x\n  - **Rubric**\n{lines}"
        )
    }

    #[test]
    fn a_key_that_does_not_load_says_where() {
        let result = check_answer_key(
            "---\ntitle: x\n---\n\n- (5 points) Q\n  - **Rubric**\n    - Correct (+0)\n",
        );
        assert!(!result.ok());
        assert!(
            result.errors[0].starts_with("line 5:"),
            "{:?}",
            result.errors
        );
    }

    #[test]
    fn likely_mistakes_are_warnings() {
        let key = format!(
            "---\ntitle: x\n---\n\n- (5 points) What is 2+2?\n  - **Correct**\n    - 4\n{RUBRIC}\n\
             - (5 points) What is 2+2?\n  - **Correct**\n    - 4\n{RUBRIC}\n\
             - (0 points) Name a prime.\n"
        );
        let result = check_answer_key(&key);
        assert!(result.ok(), "{:?}", result.errors);
        let text = result.warnings.join("\n");
        assert!(text.contains("same text as q1"), "{text}");
        assert!(text.contains("worth 0 points"));
        assert!(text.contains("no correct answer and no rubric"));
    }

    #[test]
    fn warnings_are_also_listed_by_question() {
        let key = format!(
            "---\ntitle: x\n---\n\n- (5 points) What is 2+2?\n  - **Correct**\n    - 4\n{RUBRIC}\n\
             - (0 points) Name a prime.\n"
        );
        let result = check_answer_key(&key);
        let located = |text: &str| ("".to_string(), "q2".to_string(), text.to_string());
        assert!(result.located.contains(&located("is worth 0 points")));
        assert!(result.located.contains(&located(
            "has no correct answer and no rubric, so nothing can grade it but you"
        )));
        assert!(result.located.iter().all(|item| item.1 != "q1"));
    }

    #[test]
    fn partial_credit_worth_full_or_no_credit_is_flagged() {
        let full = check_answer_key(&rubric(
            "    - Correct (0)\n    - Partially Correct (0)\n    - Incorrect (-4)\n",
        ));
        let none = check_answer_key(&rubric(
            "    - Correct (+4)\n    - Partially Correct (0)\n    - Incorrect (0)\n",
        ));
        let fine = check_answer_key(&rubric(
            "    - Correct (0)\n    - Partially Correct (-2)\n    - Incorrect (-4)\n",
        ));
        let only = |check: &KeyCheck| {
            check
                .located
                .iter()
                .map(|l| l.2.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            only(&full),
            ["gives full credit (4 pts) for Partially Correct, the same as Correct"]
        );
        assert_eq!(
            only(&none),
            ["gives no credit for Partially Correct, the same as Incorrect"]
        );
        assert!(fine.located.is_empty() && fine.ok());
    }

    #[test]
    fn criteria_need_not_add_up_to_the_points() {
        let under = check_answer_key(&rubric(
            "    - Correct (0)\n    - Partially Correct\n      - units (-1)\n      - sign (-1)\n    - Incorrect (-4)\n",
        ));
        assert!(under.ok() && under.warnings.is_empty(), "{under:?}");
    }

    #[test]
    fn criteria_that_mix_awards_and_deductions_are_refused() {
        let result = check_answer_key(&rubric(
            "    - Correct (0)\n    - Partially Correct\n      - units (-1)\n      - effort (+1)\n    - Incorrect (-4)\n",
        ));
        assert!(!result.ok());
        assert!(result.errors[0].contains("mixes awards (+) and deductions (-)"));
    }

    #[test]
    fn a_plain_item_of_the_other_sign_is_a_warning() {
        let result = check_answer_key(&rubric(
            "    - Correct (0)\n    - Partially Correct (+1)\n    - Incorrect (-4)\n",
        ));
        assert!(result.ok());
        assert_eq!(
            result.located[0].2,
            "has a rubric that both awards (+) and deducts (-) points; use one scoring method"
        );
    }

    #[test]
    fn a_key_with_no_questions_is_an_error() {
        let result = check_answer_key("---\ntitle: x\n---\n");
        assert!(!result.ok(), "{result:?}");
    }

    #[test]
    fn a_choice_question_without_a_correct_choice_is_said_before_grading() {
        let result = check_answer_key(super::super::tests::OPEN_CHOICES);
        assert!(result.ok(), "{:?}", result.errors);
        let open: Vec<&str> = result
            .located
            .iter()
            .filter(|(_, _, text)| text.starts_with("has no correct choice yet"))
            .map(|(_, id, _)| id.as_str())
            .collect();
        assert_eq!(open, ["q1", "q2", "q3a", "q3b"]);
        // Said once, not also as a question without an answer.
        assert_eq!(result.located.len(), 4, "{:?}", result.located);
    }
}
