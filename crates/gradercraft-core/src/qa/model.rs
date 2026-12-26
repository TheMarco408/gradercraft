//! The answer key as data.
//!
//! Field names are part of the API contract, because these types go into API
//! JSON. `source_line` never takes part in equality: the same question on
//! another line is still the same question.

use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::media::{QaCode, QaImage, QaPlacedImage};
use super::points::Points;
use super::scoring::{RubricOptionKind, RubricSelectionMode};

/// The most extra answer pages an assignment may have.
pub const MAX_BLANK_PAGES: u32 = 20;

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

/// Whether a yes/no field has its usual value "no", so JSON leaves it out and
/// a key that does not use it reads and hashes as it always did.
fn is_no(value: &bool) -> bool {
    !*value
}

/// One line of a rubric: a category (Correct, Partially Correct, Incorrect,
/// Bonus), a criterion under one, or a named group of criteria under
/// Partially Correct.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct QaRubricItem {
    pub label: String,
    /// This item is a group, such as Syntax: `label` is its name, `subitems`
    /// are its criteria, and it has no points of its own.
    #[serde(default, skip_serializing_if = "is_no")]
    pub group: bool,
    /// At most one criterion of this group may be chosen for an answer.
    #[serde(default, skip_serializing_if = "is_no")]
    pub pick_one: bool,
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

impl QaRubricItem {
    /// What a grader can choose under this item: its criteria, with those of
    /// its groups in their place. Empty for an item without criteria.
    pub fn criteria(&self) -> impl Iterator<Item = &QaRubricItem> {
        self.subitems.iter().flat_map(|item| {
            // A criterion stands for itself, a group for what is in it.
            let (own, grouped) = if item.group {
                (None, item.subitems.as_slice())
            } else {
                (Some(item), &[][..])
            };
            own.into_iter().chain(grouped)
        })
    }

    /// [`Self::criteria`], to change them.
    pub fn criteria_mut(&mut self) -> impl Iterator<Item = &mut QaRubricItem> {
        self.subitems.iter_mut().flat_map(|item| {
            let (own, grouped) = if item.group {
                (None, item.subitems.as_mut_slice())
            } else {
                (Some(item), &mut [][..])
            };
            own.into_iter().chain(grouped)
        })
    }
}

/// A rubric option as the grading sidebar lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QaRubricFlatOption {
    pub label: String,
    pub points_delta: f64,
    pub kind: RubricOptionKind,
    pub selection_mode: RubricSelectionMode,
    pub default_comment: Option<String>,
    /// The group this criterion is in; left out for one in no group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Only one criterion of its group may be chosen.
    #[serde(default, skip_serializing_if = "is_no")]
    pub pick_one: bool,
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
    /// The correct choice, when there is exactly one. A choice question with
    /// neither this nor `correct_choice_labels` has no correct choice yet.
    pub correct_choice_label: Option<String>,
    /// The correct choices, when there are several or `select_all` is set.
    pub correct_choice_labels: Vec<String>,
    /// Marked "select all that apply", which is printed with the question.
    /// Left out of JSON when it is not, so other keys stay as they were.
    #[serde(default, skip_serializing_if = "is_no")]
    pub select_all: bool,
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
    /// The correct choice, when there is exactly one. A choice question with
    /// neither this nor `correct_choice_labels` has no correct choice yet.
    pub correct_choice_label: Option<String>,
    /// The correct choices, when there are several or `select_all` is set.
    pub correct_choice_labels: Vec<String>,
    /// Marked "select all that apply", which is printed with the question.
    /// Left out of JSON when it is not, so other keys stay as they were.
    #[serde(default, skip_serializing_if = "is_no")]
    pub select_all: bool,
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
    // What follows is left out of JSON while a key does not use it.
    /// Whether the date is printed; when false it is only kept.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub show_date: bool,
    /// Whether the time limit is printed; when false it is only kept.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub show_time_limit: bool,
    /// Text printed above the title; may have several lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// A picture printed above the title and the heading text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_image: Option<QaImage>,
    /// Text printed right below the title; may have several lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    /// A picture printed by the instructions, and on which side of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions_image: Option<QaPlacedImage>,
    /// Extra answer pages printed after the questions.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blank_pages: u32,
    /// How the pages are numbered at the bottom.
    #[serde(default, skip_serializing_if = "PageNumbers::is_default")]
    pub page_numbers: PageNumbers,
    /// One line of text printed at the bottom of every page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
    /// The PDF whose pages are printed at the very end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula_sheet: Option<String>,
    /// Where students write their name and ID on page 1.
    #[serde(default, skip_serializing_if = "NamePosition::is_default")]
    pub name_position: NamePosition,
    /// Whether page 1 holds only the title, name lines and instructions, so
    /// that the questions start on page 2.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cover_page: bool,
}

/// Where the Name and Student ID lines are printed on page 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NamePosition {
    /// Centered under the title: what a key that says nothing prints.
    #[default]
    Center,
    /// In the top left corner.
    Left,
    /// In the top right corner.
    Right,
}

impl NamePosition {
    /// The word the answer key uses.
    pub fn name(self) -> &'static str {
        match self {
            NamePosition::Center => "center",
            NamePosition::Left => "left",
            NamePosition::Right => "right",
        }
    }

    /// The choice written as `name`; `None` when it is not one of them.
    pub fn from_name(name: &str) -> Option<NamePosition> {
        [Self::Center, Self::Left, Self::Right]
            .into_iter()
            .find(|position| position.name() == name)
    }

    /// Whether this is the usual choice, so it is not written anywhere.
    pub fn is_default(&self) -> bool {
        *self == NamePosition::Center
    }
}

/// How the pages of a printed assignment are numbered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageNumbers {
    /// The number alone, such as "3": what a key that says nothing prints.
    #[default]
    Number,
    /// "Page 3".
    Page,
    /// "Page 3 of 5".
    PageOf,
    /// No page number.
    None,
}

impl PageNumbers {
    /// The word the answer key and the printed footer's settings use.
    pub fn name(self) -> &'static str {
        match self {
            PageNumbers::Number => "number",
            PageNumbers::Page => "page",
            PageNumbers::PageOf => "page_of",
            PageNumbers::None => "none",
        }
    }

    /// The choice written as `name`; `None` when it is not one of them.
    pub fn from_name(name: &str) -> Option<PageNumbers> {
        [Self::Number, Self::Page, Self::PageOf, Self::None]
            .into_iter()
            .find(|numbers| numbers.name() == name)
    }

    /// Whether this is the usual choice, so it is not written anywhere.
    pub fn is_default(&self) -> bool {
        *self == PageNumbers::Number
    }
}

/// The most characters of the footer line.
pub const MAX_KEY_FOOTER: usize = 120;

/// A date and a time limit are printed unless the key says otherwise.
fn yes() -> bool {
    true
}

/// Whether a yes/no field has its usual value "yes", so JSON leaves it out.
fn is_yes(value: &bool) -> bool {
    *value
}

/// Whether a count is 0, so JSON leaves it out.
fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl QaDocument {
    /// The date to print: `None` when there is none or it is hidden.
    pub fn printed_date(&self) -> Option<&str> {
        self.date
            .as_deref()
            .filter(|text| self.show_date && !text.trim().is_empty())
    }

    /// The time limit to print: `None` when there is none or it is hidden.
    pub fn printed_time_limit(&self) -> Option<&str> {
        self.time_limit
            .as_deref()
            .filter(|text| self.show_time_limit && !text.trim().is_empty())
    }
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

    /// Whether the question is marked "select all that apply".
    pub fn select_all(&self) -> bool {
        match self {
            QaItem::Question(q) => q.select_all,
            QaItem::Subquestion(s) => s.select_all,
        }
    }

    /// Whether this is a choice question whose correct choice is not chosen
    /// yet. Nothing can score it until it is.
    pub fn awaits_choice(&self) -> bool {
        !self.choices().is_empty()
            && self.correct_choice_label().is_none()
            && self.correct_choice_labels().is_empty()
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
