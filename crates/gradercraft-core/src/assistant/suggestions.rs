//! What the assistant thinks is wrong with the answer key, and how to fix it.
//! It never changes the key: the teacher accepts or dismisses each one.

use super::folder::Folder;
use super::{AssistantError, Done, KEY_FILE, refuse, safe_folder, write_within};
use crate::ai_work::Class;
use crate::answer_key::replace_key;
use crate::assignments;
use crate::course::Course;
use crate::qa::scoring::{RubricOptionKind, RubricSelectionMode};
use crate::qa::{
    QaRubricFlatOption, answer_fields, answers::answer_edit, edit_qa_markdown, find_qa_question,
    flatten_rubric_options, format_g, parse_qa_markdown, render_qa_markdown,
    replace_qa_rubric_options,
};
use crate::registry::utc_now_iso;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const SUGGESTIONS: &str = "suggestions.jsonl";
const DECISIONS: &str = "decisions.json";
const ACCEPTED: &str = "accepted";
const DISMISSED: &str = "dismissed";
const PARTIAL: &str = "Partially Correct";
const MESSAGE_LIMIT: usize = 2000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SuggestionKind {
    /// A correct answer is wrong or missing.
    Answer,
    /// The rubric does not fit what students wrote.
    Rubric,
    /// The question can fairly be read in two ways.
    Question,
    #[default]
    Other,
}

/// A mistake worth part of the points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartialCredit {
    pub label: String,
    pub points: f64,
}

impl std::str::FromStr for PartialCredit {
    type Err = String;

    /// `Forgot the base case=-3`
    fn from_str(text: &str) -> Result<Self, String> {
        let found = text
            .rsplit_once('=')
            .and_then(|(label, points)| Some((label.trim(), points.trim().parse().ok()?)));
        match found {
            Some((label, points)) if !label.is_empty() => Ok(Self {
                label: label.to_string(),
                points,
            }),
            _ => Err(format!(
                "{text:?}: write it as \"label=points\", for example \"Off by one=-2\""
            )),
        }
    }
}

/// What the assistant suggests.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub kind: SuggestionKind,
    pub question: String,
    /// For a key with versions.
    #[serde(default)]
    pub version: String,
    pub message: String,
    /// The answers the key should accept (letters for multiple choice).
    #[serde(default)]
    pub correct: Vec<String>,
    /// A complete set of partial credit.
    #[serde(default)]
    pub partial: Vec<PartialCredit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Line {
    id: String,
    at: String,
    #[serde(flatten)]
    fix: Fix,
}

/// The contract's `AssistantSuggestion`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    pub id: String,
    pub kind: SuggestionKind,
    pub question: String,
    pub version: String,
    pub message: String,
    /// What accepting it does; empty when there is nothing to apply.
    pub fix: String,
    pub fixable: bool,
    /// `accepted`, `dismissed` or empty.
    pub decision: String,
    #[serde(skip)]
    change: Fix,
}

impl Suggestion {
    pub fn decided(&self) -> bool {
        !self.decision.is_empty()
    }
}

impl Fix {
    fn describe(&self) -> String {
        if !self.correct.is_empty() {
            return format!("accept: {}", self.correct.join("; "));
        }
        if self.partial.is_empty() {
            return String::new();
        }
        let options: Vec<String> = self
            .partial
            .iter()
            .map(|one| {
                let sign = if one.points < 0.0 { "" } else { "+" };
                format!("{} ({sign}{})", one.label, format_g(one.points))
            })
            .collect();
        format!("partial credit: {}", options.join("; "))
    }

    /// The key with this fix in it; nothing else of it changes.
    fn applied(&self, key: &str) -> Done<String> {
        if self.correct.is_empty() {
            self.with_partial_credit(key)
        } else {
            self.with_answers(key)
        }
    }

    fn version(&self) -> Option<&str> {
        Some(self.version.as_str()).filter(|version| !version.is_empty())
    }

    fn with_answers(&self, key: &str) -> Done<String> {
        let wrong = |e: &dyn std::fmt::Display| AssistantError::Refused(e.to_string());
        let document = parse_qa_markdown(key).map_err(|e| wrong(&e))?;
        let question =
            find_qa_question(&document, &self.question, self.version()).map_err(|e| wrong(&e))?;
        let fields = answer_fields(key).map_err(|e| wrong(&e))?;
        let Some(field) = fields
            .iter()
            .find(|field| field.key == self.question && field.version == self.version)
        else {
            return refuse(format!("{} takes no answer of its own.", self.question));
        };
        match answer_edit(field, question, &self.correct).map_err(|e| wrong(&e))? {
            Some(edit) => edit_qa_markdown(key, &[edit], None).map_err(|e| wrong(&e)),
            None => Ok(key.to_string()),
        }
    }

    fn with_partial_credit(&self, key: &str) -> Done<String> {
        let wrong = |e: &dyn std::fmt::Display| {
            AssistantError::Refused(format!("That rubric would not be valid: {e}"))
        };
        let mut document = parse_qa_markdown(key).map_err(|e| wrong(&e))?;
        let question =
            find_qa_question(&document, &self.question, self.version()).map_err(|e| wrong(&e))?;
        let several = self.partial.len() > 1;
        let partial = self.partial.iter().map(|one| QaRubricFlatOption {
            label: if several {
                format!("{PARTIAL} - {}", one.label)
            } else {
                PARTIAL.to_string()
            },
            points_delta: one.points,
            kind: RubricOptionKind::Partial,
            selection_mode: if several {
                RubricSelectionMode::Checklist
            } else {
                RubricSelectionMode::Exclusive
            },
            // One option keeps the plain label; what the mistake is becomes
            // its comment.
            default_comment: (!several).then(|| one.label.clone()),
            group: None,
            pick_one: false,
        });
        let mut existing = flatten_rubric_options(question.rubric());
        if existing.is_empty() {
            let points = question.points().value();
            let awards = self.partial.iter().any(|one| one.points > 0.0);
            let plain = |label: &str, points_delta, kind| QaRubricFlatOption {
                label: label.into(),
                points_delta,
                kind,
                selection_mode: RubricSelectionMode::Exclusive,
                default_comment: None,
                group: None,
                pick_one: false,
            };
            let (correct, incorrect) = if awards {
                (points, 0.0)
            } else {
                (0.0, -points)
            };
            existing = vec![
                plain("Correct", correct, RubricOptionKind::Correct),
                plain("Incorrect", incorrect, RubricOptionKind::Incorrect),
            ];
        }
        let (correct, rest): (Vec<_>, Vec<_>) = existing
            .into_iter()
            .filter(|option| option.kind != RubricOptionKind::Partial)
            .partition(|option| option.kind == RubricOptionKind::Correct);
        let options: Vec<_> = correct.into_iter().chain(partial).chain(rest).collect();
        replace_qa_rubric_options(&mut document, &self.question, &options, self.version())
            .map_err(|e| wrong(&e))?;
        let text = render_qa_markdown(&document);
        // Reading it again is the last check.
        parse_qa_markdown(&text).map_err(|e| wrong(&e))?;
        Ok(text)
    }
}

impl Folder {
    fn decisions(&self) -> BTreeMap<String, String> {
        std::fs::read_to_string(self.hidden(DECISIONS))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn suggestions(&self) -> Vec<Suggestion> {
        let decisions = self.decisions();
        let text = std::fs::read_to_string(self.hidden(SUGGESTIONS)).unwrap_or_default();
        text.lines()
            .filter_map(|line| serde_json::from_str::<Line>(line).ok())
            .map(|Line { id, fix, .. }| Suggestion {
                decision: decisions.get(&id).cloned().unwrap_or_default(),
                id,
                kind: fix.kind,
                question: fix.question.clone(),
                version: fix.version.clone(),
                message: fix.message.clone(),
                fix: fix.describe(),
                fixable: !(fix.correct.is_empty() && fix.partial.is_empty()),
                change: fix,
            })
            .collect()
    }

    /// Tell the teacher something about the key is wrong. A fix that cannot
    /// work is refused now, while the assistant can still change it.
    pub fn suggest(&self, mut fix: Fix) -> Done<Suggestion> {
        fix.message = fix.message.split_whitespace().collect::<Vec<_>>().join(" ");
        fix.correct.retain(|answer| !answer.trim().is_empty());
        if fix.message.is_empty() {
            return refuse("Say what is wrong in the message.");
        }
        if fix.message.chars().count() > MESSAGE_LIMIT {
            return refuse("Keep the message short.");
        }
        if !fix.correct.is_empty() && fix.kind != SuggestionKind::Answer {
            return refuse("Correct answers go with the kind \"answer\".");
        }
        if !fix.partial.is_empty() && fix.kind != SuggestionKind::Rubric {
            return refuse("Partial credit goes with the kind \"rubric\".");
        }
        let text = self.key_text()?;
        let key = self.key()?;
        if fix.version.is_empty() && !key.version_questions.is_empty() {
            let versions: Vec<&str> = key.version_questions.keys().map(String::as_str).collect();
            return refuse(format!(
                "This answer key has versions ({}). Say which one.",
                versions.join(", ")
            ));
        }
        if find_qa_question(&key, &fix.question, fix.version()).is_err() {
            return refuse(format!(
                "The answer key has no question {:?}.",
                fix.question
            ));
        }
        if !(fix.correct.is_empty() && fix.partial.is_empty()) {
            fix.applied(&text)?;
        }
        let id = format!("s{}", self.suggestions().len() + 1);
        let line = Line {
            id: id.clone(),
            at: utc_now_iso(),
            fix,
        };
        self.add_line(SUGGESTIONS, &line)?;
        self.suggestion(&id)
    }

    fn suggestion(&self, id: &str) -> Done<Suggestion> {
        self.suggestions()
            .into_iter()
            .find(|one| one.id == id)
            .map_or_else(
                || {
                    Err(AssistantError::NotFound(format!(
                        "There is no suggestion {id} in this copy."
                    )))
                },
                Ok,
            )
    }

    /// A suggestion nobody has decided on.
    fn waiting(&self, id: &str) -> Done<Suggestion> {
        let found = self.suggestion(id)?;
        if found.decided() {
            return refuse(format!("{id} was already {}.", found.decision));
        }
        Ok(found)
    }

    fn decide(&self, id: &str, decision: &str) -> Done<()> {
        let mut decisions = self.decisions();
        decisions.insert(id.to_string(), decision.to_string());
        write_within(
            self.root(),
            &self.hidden(DECISIONS),
            super::pretty(&decisions),
        )
    }

    pub(super) fn dismiss(&self, id: &str) -> Done<()> {
        self.waiting(id)?;
        self.decide(id, DISMISSED)
    }

    /// Put a suggested fix in the assignment's key, and say what it did. The
    /// copy gets the new key too, so the rest is graded with it.
    pub(super) fn accept(&self, course: &Course, assignment_id: &str, id: &str) -> Done<String> {
        let found = self.waiting(id)?;
        if !found.fixable {
            return refuse(format!(
                "{id} has no fix to apply. Read it and change the key yourself."
            ));
        }
        let current = assignments::source(course, assignment_id)?;
        let fixed = found.change.applied(&current)?;
        // The decision is written into the assistant's folder after the key
        // changes; check that folder first, so a refusal leaves the key alone.
        let decisions = self.hidden(DECISIONS);
        safe_folder(self.root(), decisions.parent().unwrap_or(self.root()))?;
        if fixed != current {
            replace_key(course, assignment_id, &fixed, &current, None)?;
        }
        self.decide(id, ACCEPTED)?;
        let class = Class::of(course, assignment_id)?;
        if super::names_nobody(&class, &fixed).is_ok() {
            write_within(self.root(), &self.root().join(KEY_FILE), &fixed)?;
        }
        let question = &found.question;
        Ok(if found.change.correct.is_empty() {
            format!("{question} has new partial credit.")
        } else {
            format!(
                "{question} now accepts {}.",
                found.change.correct.join("; ")
            )
        })
    }
}
