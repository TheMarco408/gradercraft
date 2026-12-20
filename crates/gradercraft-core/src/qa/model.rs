//! The answer key as data.
//!
//! Field names are part of the API contract, because these types go into API
//! JSON. `source_line` never takes part in equality: the same question on
//! another line is still the same question.

use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::media::{QaCode, QaImage};
use super::points::Points;
use super::scoring::{RubricOptionKind, RubricSelectionMode};

/// The longest writing space a question may ask for; a letter page holds about 30.
pub const MAX_SPACE_LINES: u32 = 60;

/// The one-based line a question, part or rubric item starts on. Equal to every
/// other line number, so it does not take part in semantic equality.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceLine(pub Option<usize>);

impl PartialEq for SourceLine {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

/// Writing space under a question: ruled lines, or the rest of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Lines(u32),
    RestOfPage,
}

impl Serialize for Space {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Space::Lines(lines) => serializer.serialize_u32(*lines),
            Space::RestOfPage => serializer.serialize_str("rest"),
        }
    }
}

impl<'de> Deserialize<'de> for Space {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Lines(u32),
            Rest(String),
        }
        match Raw::deserialize(deserializer)? {
            Raw::Lines(lines) => Ok(Space::Lines(lines)),
            Raw::Rest(text) if text == "rest" => Ok(Space::RestOfPage),
            Raw::Rest(text) => Err(serde::de::Error::custom(format!(
                "space must be a number of lines or \"rest\", got {text:?}"
            ))),
        }
    }
}

/// A JSON object that keeps the order things were added in.
/// Equality ignores the order.
#[derive(Debug, Clone, Default)]
pub struct OrderedMap<V>(pub Vec<(String, V)>);

impl<V> OrderedMap<V> {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        self.0.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Sets `key`; a key already there keeps its place.
    pub fn insert(&mut self, key: String, value: V) {
        match self.get_mut(&key) {
            Some(slot) => *slot = value,
            None => self.0.push((key, value)),
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.0.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.0.iter().map(|(_, v)| v)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.0.iter().map(|(k, v)| (k, v))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<V: PartialEq> PartialEq for OrderedMap<V> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

impl<V: Serialize> Serialize for OrderedMap<V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de, V: Deserialize<'de>> Deserialize<'de> for OrderedMap<V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MapVisitor<V>(std::marker::PhantomData<V>);
        impl<'de, V: Deserialize<'de>> Visitor<'de> for MapVisitor<V> {
            type Value = OrderedMap<V>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
                let mut map = OrderedMap::new();
                while let Some((key, value)) = access.next_entry::<String, V>()? {
                    map.insert(key, value);
                }
                Ok(map)
            }
        }
        deserializer.deserialize_map(MapVisitor(std::marker::PhantomData))
    }
}

/// One line of a rubric: a category (Correct, Partially Correct, Incorrect,
/// Bonus) or a criterion under one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QaRubricItem {
    pub label: String,
    // Clients may leave these out.
    #[serde(default)]
    pub points_delta: Option<f64>,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub subitems: Vec<QaRubricItem>,
    #[serde(default)]
    pub default_comment: Option<String>,
    #[serde(default)]
    pub source_line: SourceLine,
}

/// A rubric option as the grading sidebar lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QaRubricFlatOption {
    pub label: String,
    pub points_delta: f64,
    pub kind: RubricOptionKind,
    pub selection_mode: RubricSelectionMode,
    pub default_comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaChoice {
    pub label: String,
    pub text: String,
}

/// A part of a question (`q2a`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QaSubquestion {
    pub id: String,
    pub prompt: String,
    pub points: Points,
    pub label: Option<String>,
    pub answers: Vec<String>,
    pub choices: Vec<QaChoice>,
    pub correct_choice_label: Option<String>,
    pub correct_choice_labels: Vec<String>,
    pub rubric: Vec<QaRubricItem>,
    pub images: Vec<QaImage>,
    pub code: Option<QaCode>,
    /// A picture or code that is the answer; never printed for students.
    pub answer_images: Vec<QaImage>,
    pub answer_code: Option<QaCode>,
    pub outcomes: Vec<String>,
    /// Writing space in ruled lines; `None` shares what is left.
    pub space: Option<Space>,
    /// Always false: only a question starts a new page (the parser refuses it on
    /// a part). Kept so a part has the same shape as a question in the API.
    pub new_page: bool,
    #[serde(default)]
    pub source_line: SourceLine,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QaQuestion {
    pub id: String,
    pub prompt: String,
    pub points: Points,
    pub answers: Vec<String>,
    pub choices: Vec<QaChoice>,
    pub correct_choice_label: Option<String>,
    pub correct_choice_labels: Vec<String>,
    pub rubric: Vec<QaRubricItem>,
    pub images: Vec<QaImage>,
    pub code: Option<QaCode>,
    pub answer_images: Vec<QaImage>,
    pub answer_code: Option<QaCode>,
    pub subquestions: Vec<QaSubquestion>,
    pub outcomes: Vec<String>,
    /// Writing space in ruled lines, or the rest of the page.
    pub space: Option<Space>,
    /// Start this question at the top of a new page.
    pub new_page: bool,
    #[serde(default)]
    pub source_line: SourceLine,
}

impl QaQuestion {
    /// The outcomes this question's grading counts: its own, or its parts'
    /// (a part without its own takes the question's), without repeats.
    pub fn graded_outcomes(&self) -> Vec<String> {
        if self.subquestions.is_empty() {
            return self.outcomes.clone();
        }
        let mut merged: Vec<String> = Vec::new();
        for subquestion in &self.subquestions {
            let outcomes = if subquestion.outcomes.is_empty() {
                &self.outcomes
            } else {
                &subquestion.outcomes
            };
            for outcome in outcomes {
                if !merged.contains(outcome) {
                    merged.push(outcome.clone());
                }
            }
        }
        merged
    }

    /// The outcomes of the question or part `question_id`.
    pub fn outcomes_for(&self, question_id: &str) -> Vec<String> {
        if self.subquestions.is_empty() {
            return if question_id == self.id {
                self.outcomes.clone()
            } else {
                Vec::new()
            };
        }
        for subquestion in &self.subquestions {
            if subquestion.id == question_id {
                return if subquestion.outcomes.is_empty() {
                    self.outcomes.clone()
                } else {
                    subquestion.outcomes.clone()
                };
            }
        }
        Vec::new()
    }
}

/// A whole answer key. With `## Version` sections, `questions` is the first
/// version's and `version_questions` has them all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QaDocument {
    pub questions: Vec<QaQuestion>,
    pub title: Option<String>,
    pub instructions: Option<String>,
    pub continued_page_header: Option<String>,
    pub versions: Vec<String>,
    pub version_questions: OrderedMap<Vec<QaQuestion>>,
    pub questions_start_page: u32,
    pub date: Option<String>,
    pub time_limit: Option<String>,
}

/// A question or a part, for the lookups that return either.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QaItem<'a> {
    Question(&'a QaQuestion),
    Subquestion(&'a QaSubquestion),
}

impl<'a> QaItem<'a> {
    pub fn id(&self) -> &'a str {
        match self {
            QaItem::Question(q) => &q.id,
            QaItem::Subquestion(s) => &s.id,
        }
    }

    pub fn prompt(&self) -> &'a str {
        match self {
            QaItem::Question(q) => &q.prompt,
            QaItem::Subquestion(s) => &s.prompt,
        }
    }

    pub fn source_line(&self) -> Option<usize> {
        match self {
            QaItem::Question(q) => q.source_line.0,
            QaItem::Subquestion(s) => s.source_line.0,
        }
    }

    pub fn points(&self) -> Points {
        match self {
            QaItem::Question(q) => q.points,
            QaItem::Subquestion(s) => s.points,
        }
    }

    pub fn answers(&self) -> &'a [String] {
        match self {
            QaItem::Question(q) => &q.answers,
            QaItem::Subquestion(s) => &s.answers,
        }
    }

    pub fn choices(&self) -> &'a [QaChoice] {
        match self {
            QaItem::Question(q) => &q.choices,
            QaItem::Subquestion(s) => &s.choices,
        }
    }

    pub fn correct_choice_label(&self) -> Option<&'a str> {
        match self {
            QaItem::Question(q) => q.correct_choice_label.as_deref(),
            QaItem::Subquestion(s) => s.correct_choice_label.as_deref(),
        }
    }

    pub fn correct_choice_labels(&self) -> &'a [String] {
        match self {
            QaItem::Question(q) => &q.correct_choice_labels,
            QaItem::Subquestion(s) => &s.correct_choice_labels,
        }
    }

    pub fn rubric(&self) -> &'a [QaRubricItem] {
        match self {
            QaItem::Question(q) => &q.rubric,
            QaItem::Subquestion(s) => &s.rubric,
        }
    }

    /// Whether this is a question with parts.
    pub fn has_subquestions(&self) -> bool {
        matches!(self, QaItem::Question(q) if !q.subquestions.is_empty())
    }
}

/// A line of the answer key the parser read in a way the teacher may not expect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QaLineNoteKind {
    Continuation,
    Ignored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaLineNote {
    pub line: usize,
    pub kind: QaLineNoteKind,
    pub message: String,
}
