//! Visual edits to selected sections of an answer key, without normalizing
//! the rest of the file, and moving whole question blocks.
//!
//! Source lines refer to the baseline text, so edits to several questions
//! never shift one another's targets. The edited text may be an incomplete
//! draft; checking it is the caller's job.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Deserializer};

use super::bullets::{
    BulletItem, parse_bullet_items, parse_frontmatter, section_key, split_version_sections,
};
use super::error::QaEditError;
use super::media::{QaCode, QaImage, QaPlacedImage};
use super::model::{
    NamePosition, PageNumbers, QaChoice, QaDocument, QaQuestion, QaRubricItem, QaSubquestion, Space,
};
use super::parse::{is_part_item, parse_qa_markdown};
use super::points::{Points, format_points};
use super::render::{
    append_bullet, printed_extras, render_choices, render_code_section, render_frontmatter_field,
    render_images, render_layout, render_question, render_rubric, render_select_all,
    render_subquestion,
};
use super::text::{indent_width, is_space, splitlines, splitlines_keepends, strip};

/// The answer space of an edit: leave it alone (`None` in [`QuestionEdit`]),
/// remove it so the question shares what is left of the page, or set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceEdit {
    Auto,
    Space(Space),
}

/// A change to one question or part, or a new one (negative `source_line`).
/// Read from JSON as the editor sends it (`/drafts/edit`): fields after
/// `rubric` may be left out.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct QuestionEdit {
    pub source_line: i64,
    pub prompt: String,
    pub points: Points,
    pub answers: Vec<String>,
    pub rubric: Vec<QaRubricItem>,
    #[serde(default)]
    pub choices: Option<Vec<QaChoice>>,
    #[serde(default)]
    pub correct_choice_labels: Option<Vec<String>>,
    /// Whether the question is "select all that apply". `None` leaves it as
    /// it is; without choices it is never kept.
    #[serde(default)]
    pub select_all: Option<bool>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub remove: bool,
    /// `None` leaves them as they are; an empty list, or code with no text,
    /// removes them.
    #[serde(default)]
    pub images: Option<Vec<QaImage>>,
    #[serde(default)]
    pub code: Option<QaCode>,
    /// The answer as a picture or code; same rules as images and code.
    #[serde(default)]
    pub answer_images: Option<Vec<QaImage>>,
    #[serde(default)]
    pub answer_code: Option<QaCode>,
    /// Answer space: `None` leaves it as it is. In JSON a number
    /// of lines, `"rest"`, `"auto"` or null.
    #[serde(default, deserialize_with = "space_edit")]
    pub space: Option<SpaceEdit>,
    /// `None` leaves it as it is.
    #[serde(default)]
    pub new_page: Option<bool>,
    /// A new part: the question it goes under, saved (a source
    /// line) or new (a negative line of another edit). Parts have no parts.
    #[serde(default)]
    pub parent_source_line: Option<i64>,
    /// The part made when a question was split into parts: it holds what was
    /// the question's answer, so it keeps the question's answer box (lineage).
    #[serde(default)]
    pub from_parent: bool,
}

/// A `space` field: null leaves it, `"auto"` removes it, anything else is a
/// [`Space`].
fn space_edit<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<SpaceEdit>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Auto(AutoWord),
        Space(Space),
    }
    #[derive(Deserialize)]
    enum AutoWord {
        #[serde(rename = "auto")]
        Auto,
    }
    Ok(match Option::<Raw>::deserialize(deserializer)? {
        None => None,
        Some(Raw::Auto(AutoWord::Auto)) => Some(SpaceEdit::Auto),
        Some(Raw::Space(space)) => Some(SpaceEdit::Space(space)),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VersionEdit {
    pub key: String,
    pub original_label: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct QuestionOrder {
    pub version: String,
    pub source_lines: Vec<i64>,
    #[serde(default)]
    pub parent_source_line: Option<i64>,
}

/// The title and everything else around the questions, as the editor leaves
/// it. An optional field that is left out (or null) stays as it is in the
/// key; an empty text, a picture with an empty `src` or 0 pages removes it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct DocumentEdit {
    pub title: String,
    pub instructions: String,
    /// `None` leaves the field as it is (clients that do not edit it).
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub time_limit: Option<String>,
    /// Whether the date and the time limit are printed.
    #[serde(default)]
    pub show_date: Option<bool>,
    #[serde(default)]
    pub show_time_limit: Option<bool>,
    #[serde(default)]
    pub heading: Option<String>,
    #[serde(default)]
    pub heading_image: Option<QaImage>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub page_numbers: Option<PageNumbers>,
    /// The footer line; line breaks become spaces.
    #[serde(default)]
    pub footer: Option<String>,
    #[serde(default)]
    pub instructions_image: Option<QaPlacedImage>,
    /// How many extra answer pages to print.
    #[serde(default)]
    pub blank_pages: Option<u32>,
    /// The path of an uploaded formula sheet.
    #[serde(default)]
    pub formula_sheet: Option<String>,
    /// Where the Name and Student ID lines are printed.
    #[serde(default)]
    pub name_position: Option<NamePosition>,
    /// Whether page 1 is a cover page.
    #[serde(default)]
    pub cover_page: Option<bool>,
    #[serde(default)]
    pub versions: Option<Vec<VersionEdit>>,
    #[serde(default)]
    pub question_orders: Option<Vec<QuestionOrder>>,
}

/// Everything the question editor changed in one draft, against the saved
/// key: sent with a save so the answer boxes can follow their questions.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct QuestionEdits {
    pub edits: Vec<QuestionEdit>,
    /// The title, versions and order; `None` leaves them as they are.
    #[serde(default)]
    pub metadata: Option<DocumentEdit>,
}

/// `document` with the edited fields of [`printed_extras`] in it.
fn with_extras(document: &QaDocument, edit: &DocumentEdit) -> QaDocument {
    let some_text = |text: &String| Some(text.clone()).filter(|text| !strip(text).is_empty());
    let mut changed = document.clone();
    if let Some(show) = edit.show_date {
        changed.show_date = show;
    }
    if let Some(show) = edit.show_time_limit {
        changed.show_time_limit = show;
    }
    if let Some(heading) = &edit.heading {
        // Line breaks as this computer's browser sends them become plain ones.
        changed.heading = some_text(&heading.replace("\r\n", "\n"));
    }
    if let Some(subtitle) = &edit.subtitle {
        changed.subtitle = some_text(&subtitle.replace("\r\n", "\n"));
    }
    if let Some(numbers) = edit.page_numbers {
        changed.page_numbers = numbers;
    }
    if let Some(footer) = &edit.footer {
        let line = footer.split_whitespace().collect::<Vec<_>>().join(" ");
        changed.footer = some_text(&line);
    }
    if let Some(image) = &edit.heading_image {
        changed.heading_image = Some(image.clone()).filter(|image| !strip(&image.src).is_empty());
    }
    if let Some(placed) = &edit.instructions_image {
        changed.instructions_image =
            Some(placed.clone()).filter(|placed| !strip(&placed.image.src).is_empty());
    }
    if let Some(count) = edit.blank_pages {
        changed.blank_pages = count;
    }
    if let Some(sheet) = &edit.formula_sheet {
        changed.formula_sheet = some_text(sheet).map(|sheet| strip(&sheet).to_string());
    }
    if let Some(position) = edit.name_position {
        changed.name_position = position;
    }
    if let Some(cover) = edit.cover_page {
        changed.cover_page = cover;
    }
    changed
}

/// What an edit needs to know about the question or part it changes.
struct Original<'a> {
    prompt: &'a str,
    points: Points,
    code: &'a Option<QaCode>,
    images: &'a [QaImage],
    answer_code: &'a Option<QaCode>,
    answer_images: &'a [QaImage],
    space: Option<Space>,
    new_page: bool,
    rubric: &'a [QaRubricItem],
    choices: &'a [QaChoice],
    correct_choice_label: &'a Option<String>,
    correct_choice_labels: &'a [String],
    select_all: bool,
    answers: &'a [String],
}

impl<'a> Original<'a> {
    fn question(q: &'a QaQuestion) -> Self {
        Self {
            prompt: &q.prompt,
            points: q.points,
            code: &q.code,
            images: &q.images,
            answer_code: &q.answer_code,
            answer_images: &q.answer_images,
            space: q.space,
            new_page: q.new_page,
            rubric: &q.rubric,
            choices: &q.choices,
            correct_choice_label: &q.correct_choice_label,
            correct_choice_labels: &q.correct_choice_labels,
            select_all: q.select_all,
            answers: &q.answers,
        }
    }

    fn part(s: &'a QaSubquestion) -> Self {
        Self {
            prompt: &s.prompt,
            points: s.points,
            code: &s.code,
            images: &s.images,
            answer_code: &s.answer_code,
            answer_images: &s.answer_images,
            space: s.space,
            new_page: s.new_page,
            rubric: &s.rubric,
            choices: &s.choices,
            correct_choice_label: &s.correct_choice_label,
            correct_choice_labels: &s.correct_choice_labels,
            select_all: s.select_all,
            answers: &s.answers,
        }
    }
}

type Patch = (usize, usize, String);

/// Replace `lines[start..end]` with `text`. A range past the end is cut to fit.
fn splice(lines: &mut Vec<String>, start: usize, end: usize, text: String) {
    let start = start.min(lines.len());
    let end = end.max(start).min(lines.len());
    lines.splice(start..end, [text]);
}

/// Whether a new question or part is "select all": only one with choices is.
fn new_select_all(edit: &QuestionEdit) -> bool {
    edit.select_all == Some(true) && edit.choices.as_ref().is_some_and(|c| !c.is_empty())
}

fn text_code(code: &Option<QaCode>) -> Option<QaCode> {
    code.clone().filter(|code| !strip(&code.text).is_empty())
}

/// The state shared by the steps of one edit: the baseline lines and the
/// patches against them.
struct Editor {
    lines: Vec<String>,
    newline: String,
    patches: Vec<Patch>,
    additions: BTreeMap<usize, Vec<String>>,
}

impl Editor {
    /// The line index after a bullet and everything indented under it, without
    /// the blank lines at its end.
    fn end_of(&self, node: &BulletItem) -> usize {
        let mut end = node.line_no;
        while end < self.lines.len() {
            let text = &self.lines[end];
            let prefix = &text[..text.len() - text.trim_start_matches([' ', '\t']).len()];
            if !strip(text).is_empty() && indent_width(prefix) <= node.indent {
                break;
            }
            end += 1;
        }
        while end > node.line_no && strip(&self.lines[end - 1]).is_empty() {
            end -= 1;
        }
        end
    }

    fn replacement(&mut self, start: usize, end: usize, rendered: &[String]) {
        let mut text = rendered.join(&self.newline);
        if !text.is_empty() {
            let last_ends_line = if self.lines.is_empty() {
                false
            } else {
                // The line before `end`; when `end` is 0, the last line.
                let index = if end == 0 {
                    self.lines.len() - 1
                } else {
                    (end - 1).min(self.lines.len() - 1)
                };
                self.lines[index].ends_with('\n')
            };
            if end < self.lines.len() || self.lines.is_empty() || last_ends_line {
                text.push_str(&self.newline);
            }
        }
        self.patches.push((start, end, text));
    }

    /// Replaces the sections of `node` called one of `names` (the first with
    /// `rendered`, the others with nothing), or adds `rendered` at its end.
    fn replace_section(&mut self, node: &BulletItem, names: &[&str], rendered: &[String]) {
        let children: Vec<&BulletItem> = node
            .children
            .iter()
            .filter(|child| names.contains(&section_key(child).as_str()))
            .collect();
        if !children.is_empty() {
            for (index, child) in children.iter().enumerate() {
                let end = self.end_of(child);
                self.replacement(
                    child.line_no - 1,
                    end,
                    if index == 0 { rendered } else { &[] },
                );
            }
        } else if !rendered.is_empty() {
            let end = self.end_of(node);
            self.additions
                .entry(end)
                .or_default()
                .extend(rendered.iter().cloned());
        }
    }
}

fn collect_nodes<'a>(items: &'a [BulletItem], nodes: &mut HashMap<usize, &'a BulletItem>) {
    for item in items {
        nodes.insert(item.line_no, item);
        collect_nodes(&item.children, nodes);
    }
}

/// The parts the editor added under `parent`, written under it.
fn rendered_parts(
    new_parts: &HashMap<i64, Vec<&QuestionEdit>>,
    parent: i64,
    indent: usize,
) -> Vec<String> {
    let mut rendered = Vec::new();
    for part in new_parts.get(&parent).map_or(&[][..], Vec::as_slice) {
        render_subquestion(
            &mut rendered,
            &QaSubquestion {
                id: "new".to_string(),
                prompt: part.prompt.clone(),
                points: part.points,
                label: None,
                answers: part.answers.clone(),
                choices: part.choices.clone().unwrap_or_default(),
                correct_choice_label: None,
                correct_choice_labels: part.correct_choice_labels.clone().unwrap_or_default(),
                select_all: new_select_all(part),
                rubric: part.rubric.clone(),
                images: part.images.clone().unwrap_or_default(),
                code: text_code(&part.code),
                answer_images: part.answer_images.clone().unwrap_or_default(),
                answer_code: text_code(&part.answer_code),
                outcomes: Vec::new(),
                space: match part.space {
                    Some(SpaceEdit::Space(Space::Lines(lines))) => Some(Space::Lines(lines)),
                    _ => None,
                },
                new_page: false,
                source_line: Default::default(),
            },
            indent,
        );
    }
    rendered
}

fn new_question_from(edit: &QuestionEdit) -> QaQuestion {
    QaQuestion {
        id: "new".to_string(),
        prompt: edit.prompt.clone(),
        points: edit.points,
        answers: edit.answers.clone(),
        choices: edit.choices.clone().unwrap_or_default(),
        correct_choice_label: None,
        correct_choice_labels: edit.correct_choice_labels.clone().unwrap_or_default(),
        select_all: new_select_all(edit),
        rubric: edit.rubric.clone(),
        images: edit.images.clone().unwrap_or_default(),
        code: text_code(&edit.code),
        answer_images: edit.answer_images.clone().unwrap_or_default(),
        answer_code: text_code(&edit.answer_code),
        subquestions: Vec::new(),
        outcomes: Vec::new(),
        space: match edit.space {
            Some(SpaceEdit::Space(space)) => Some(space),
            _ => None,
        },
        new_page: edit.new_page.unwrap_or(false),
        source_line: Default::default(),
    }
}

fn question_groups(document: &QaDocument) -> Vec<&Vec<QaQuestion>> {
    if document.version_questions.is_empty() {
        vec![&document.questions]
    } else {
        document.version_questions.values().collect()
    }
}

fn in_removed_section(removed_sections: &[(usize, usize)], node: &BulletItem) -> bool {
    removed_sections
        .iter()
        .any(|&(first, end)| first < node.line_no && node.line_no <= end)
}

/// Renders the changed sections against a valid baseline, allowing incomplete drafts.
pub fn edit_qa_markdown(
    source: &str,
    edits: &[QuestionEdit],
    metadata: Option<&DocumentEdit>,
) -> Result<String, QaEditError> {
    let document = parse_qa_markdown(source)?;
    let mut questions: HashMap<usize, Original<'_>> = HashMap::new();
    for version in question_groups(&document) {
        for parent in version {
            if let Some(line) = parent.source_line.0 {
                questions.insert(line, Original::question(parent));
            }
            for part in &parent.subquestions {
                if let Some(line) = part.source_line.0 {
                    questions.insert(line, Original::part(part));
                }
            }
        }
    }
    let lines = splitlines_keepends(source);
    let source_lines = splitlines(source);
    let (_, start) = parse_frontmatter(&source_lines);
    let (sections, _) = split_version_sections(&source_lines[start..], start + 1)?;
    let roots: Vec<Vec<BulletItem>> = sections
        .iter()
        .map(|(_, content, line)| parse_bullet_items(content, *line))
        .collect::<Result<_, _>>()?;
    let mut nodes: HashMap<usize, &BulletItem> = HashMap::new();
    for items in &roots {
        collect_nodes(items, &mut nodes);
    }

    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
    .to_string();
    let mut ed = Editor {
        lines: lines.iter().map(|line| (*line).to_string()).collect(),
        newline: newline.clone(),
        patches: Vec::new(),
        additions: BTreeMap::new(),
    };
    let mut seen: HashSet<i64> = HashSet::new();
    // New questions go after anything else added at the same place (a last
    // question's new sections and parts), so they never swallow those.
    let mut question_additions: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let version_edits = metadata.and_then(|m| m.versions.as_ref());
    let mut removed_sections: Vec<(usize, usize)> = Vec::new();
    let mut new_version_content: HashMap<String, Vec<String>> = HashMap::new();

    let removed: Vec<&BulletItem> = edits
        .iter()
        .filter(|edit| edit.remove && edit.source_line >= 0)
        .filter(|edit| questions.contains_key(&(edit.source_line as usize)))
        .filter_map(|edit| nodes.get(&(edit.source_line as usize)).copied())
        .collect();
    let top_level: HashSet<i64> = question_groups(&document)
        .into_iter()
        .flatten()
        .filter_map(|question| question.source_line.0.map(|line| line as i64))
        .collect();
    let new_questions: HashSet<i64> = edits
        .iter()
        .filter(|edit| edit.source_line < 0 && edit.parent_source_line.is_none())
        .map(|edit| edit.source_line)
        .collect();
    let removed_lines: HashSet<i64> = edits
        .iter()
        .filter(|edit| edit.remove)
        .map(|edit| edit.source_line)
        .collect();
    // New parts, rendered under their question once its own changes are in.
    let mut new_parts: HashMap<i64, Vec<&QuestionEdit>> = HashMap::new();
    for edit in edits {
        let Some(parent) = edit.parent_source_line else {
            continue;
        };
        if edit.source_line >= 0 || edit.remove {
            continue;
        }
        if !top_level.contains(&parent) && !new_questions.contains(&parent) {
            return Err(QaEditError::value(
                "A new part must go under a question, not under a part.",
            ));
        }
        if !removed_lines.contains(&parent) {
            new_parts.entry(parent).or_default().push(edit);
        }
    }

    if let Some(version_edits) = version_edits {
        let keys: HashSet<&str> = version_edits.iter().map(|v| v.key.as_str()).collect();
        if version_edits.is_empty() || keys.len() != version_edits.len() {
            return Err(QaEditError::value(
                "Keep at least one version, with a unique key for each version.",
            ));
        }
        let labels: Vec<&str> = version_edits.iter().map(|v| strip(&v.label)).collect();
        let unique_labels: HashSet<&str> = labels.iter().copied().collect();
        if unique_labels.len() != labels.len()
            || (labels.len() > 1 && !labels.iter().all(|label| !label.is_empty()))
            || labels
                .iter()
                .any(|label| label.contains('\n') || label.contains('\r'))
        {
            return Err(QaEditError::value(
                "Give each version a different, nonempty name.",
            ));
        }
        let originals: Vec<&str> = version_edits
            .iter()
            .filter_map(|v| v.original_label.as_deref())
            .collect();
        let available: Vec<&str> = if document.versions.is_empty() {
            vec![""]
        } else {
            document.versions.iter().map(String::as_str).collect()
        };
        let unique_originals: HashSet<&str> = originals.iter().copied().collect();
        if unique_originals.len() != originals.len()
            || originals.iter().any(|label| !available.contains(label))
        {
            return Err(QaEditError::value(
                "A version must refer to a different existing version or be new.",
            ));
        }
        for (label, content, line) in &sections {
            let original_label = label.as_deref().unwrap_or("");
            if !available.contains(&original_label) {
                continue;
            }
            let version = version_edits
                .iter()
                .find(|v| v.original_label.as_deref() == Some(original_label));
            match version {
                None => {
                    let first = if label.is_some() { line - 2 } else { line - 1 };
                    let end = line - 1 + content.len();
                    removed_sections.push((first, end));
                    ed.patches.push((first, end, String::new()));
                }
                Some(version) if strip(&version.label) != original_label => {
                    let heading: Vec<String> = if strip(&version.label).is_empty() {
                        Vec::new()
                    } else {
                        vec![format!("## Version {}", strip(&version.label))]
                    };
                    if label.is_none() {
                        let mut parts = heading;
                        parts.push(String::new());
                        parts.push(String::new());
                        ed.patches.push((line - 1, line - 1, parts.join(&newline)));
                    } else {
                        ed.replacement(line - 2, line - 1, &heading);
                    }
                }
                Some(_) => {}
            }
        }
    }

    if let Some(metadata) = metadata {
        let mut additions: Vec<String> = Vec::new();
        let edited = printed_extras(&with_extras(&document, metadata));
        let current = printed_extras(&document);
        let extras = edited
            .iter()
            .zip(&current)
            .map(|((name, value), (_, current))| (*name, Some(value.as_str()), current.as_str()));
        let fields = [
            (
                "title",
                Some(metadata.title.as_str()),
                document.title.as_deref().unwrap_or(""),
            ),
            (
                "instructions",
                Some(metadata.instructions.as_str()),
                document.instructions.as_deref().unwrap_or(""),
            ),
            (
                "date",
                metadata.date.as_deref(),
                document.date.as_deref().unwrap_or(""),
            ),
            (
                "time_limit",
                metadata.time_limit.as_deref(),
                document.time_limit.as_deref().unwrap_or(""),
            ),
        ];
        for (name, value, current) in fields.into_iter().chain(extras) {
            let Some(value) = value else { continue };
            if value == current {
                continue;
            }
            let mut rendered = Vec::new();
            if !value.is_empty() {
                render_frontmatter_field(&mut rendered, name, value);
            }
            let prefix = format!("{name}:");
            let existing =
                (1..start.saturating_sub(1)).find(|&index| ed.lines[index].starts_with(&prefix));
            match existing {
                None => additions.extend(rendered),
                Some(existing) => {
                    let mut end = existing + 1;
                    while end < start.saturating_sub(1)
                        && (strip(&ed.lines[end]).is_empty()
                            || ed.lines[end].chars().next().is_some_and(is_space))
                    {
                        end += 1;
                    }
                    while end > existing + 1 && strip(&ed.lines[end - 1]).is_empty() {
                        end -= 1;
                    }
                    ed.replacement(existing, end, &rendered);
                }
            }
        }
        if !additions.is_empty() {
            if start > 0 {
                ed.patches.push((
                    start - 1,
                    start - 1,
                    format!("{}{newline}", additions.join(&newline)),
                ));
            } else {
                let mut block = vec!["---".to_string()];
                block.extend(additions);
                block.extend(["---".to_string(), String::new(), String::new()]);
                ed.patches.push((0, 0, block.join(&newline)));
            }
        }
    }

    for edit in edits {
        if !seen.insert(edit.source_line) {
            return Err(QaEditError::value(
                "Each edit must identify a different question in the source.",
            ));
        }
        if edit.source_line < 0 && edit.parent_source_line.is_some() {
            continue; // A new part: written with its question (new_parts).
        }
        if edit.source_line < 0 {
            if edit.remove {
                continue;
            }
            let key = edit.version.as_deref().unwrap_or("");
            let target =
                version_edits.and_then(|edits| edits.iter().find(|version| version.key == key));
            if version_edits.is_some() && target.is_none() {
                continue;
            }
            // `target.original_label or None`: an empty label counts as none.
            let original_label: Option<&str> = match target {
                Some(target) => target.original_label.as_deref().filter(|l| !l.is_empty()),
                None => edit.version.as_deref(),
            };
            let mut rendered = Vec::new();
            render_question(&mut rendered, &new_question_from(edit), 0);
            rendered.extend(rendered_parts(&new_parts, edit.source_line, 2));
            if let Some(target) = target.filter(|t| t.original_label.is_none()) {
                let content = new_version_content.entry(target.key.clone()).or_default();
                content.extend(rendered);
                content.push(String::new());
            } else {
                let Some((_, content, line)) = sections
                    .iter()
                    .find(|(label, _, _)| label.as_deref() == original_label)
                else {
                    return Err(QaEditError::value(
                        "Choose an existing version for the new question.",
                    ));
                };
                let insertion = line - 1 + content.len();
                let slot = question_additions.entry(insertion).or_default();
                slot.extend(rendered);
                slot.push(String::new());
            }
            continue;
        }
        let Some(original) = questions.get(&(edit.source_line as usize)) else {
            return Err(QaEditError::value(
                "Each edit must identify a different question in the source.",
            ));
        };
        let node: &BulletItem = nodes[&(edit.source_line as usize)];
        if in_removed_section(&removed_sections, node) {
            continue;
        }
        if removed
            .iter()
            .any(|parent| parent.line_no < node.line_no && node.line_no <= ed.end_of(parent))
        {
            continue;
        }
        if edit.remove {
            let end = ed.end_of(node);
            ed.replacement(node.line_no - 1, end, &[]);
            continue;
        }
        if edit.prompt != original.prompt || edit.points != original.points {
            let mut rendered = Vec::new();
            append_bullet(
                &mut rendered,
                node.indent,
                &format!(
                    "({} points) {}",
                    format_points(edit.points.value()),
                    edit.prompt
                ),
            );
            let mut end = match node.children.first() {
                Some(child) => child.line_no - 1,
                None => ed.end_of(node),
            };
            while end > node.line_no && strip(&ed.lines[end - 1]).is_empty() {
                end -= 1;
            }
            ed.replacement(node.line_no - 1, end, &rendered);
        }

        let inner = node.indent + 2;
        if let Some(edit_code) = &edit.code {
            let code = text_code(&Some(edit_code.clone()));
            if &code != original.code {
                let mut rendered = Vec::new();
                render_code_section(&mut rendered, code.as_ref(), inner, "**Code**");
                ed.replace_section(node, &["code"], &rendered);
            }
        }
        if let Some(images) = &edit.images
            && images.as_slice() != original.images
        {
            let mut rendered = Vec::new();
            render_images(&mut rendered, images, inner, "**Image**");
            ed.replace_section(node, &["image", "images"], &rendered);
        }
        if let Some(edit_code) = &edit.answer_code {
            let code = text_code(&Some(edit_code.clone()));
            if &code != original.answer_code {
                let mut rendered = Vec::new();
                render_code_section(&mut rendered, code.as_ref(), inner, "**Answer code**");
                ed.replace_section(node, &["answer code"], &rendered);
            }
        }
        if let Some(images) = &edit.answer_images
            && images.as_slice() != original.answer_images
        {
            let mut rendered = Vec::new();
            render_images(&mut rendered, images, inner, "**Answer image**");
            ed.replace_section(node, &["answer image", "answer images"], &rendered);
        }
        if let Some(space_edit) = edit.space {
            let space = match space_edit {
                SpaceEdit::Auto => None,
                SpaceEdit::Space(space) => Some(space),
            };
            if space != original.space {
                let mut rendered = Vec::new();
                render_layout(&mut rendered, space, inner, false);
                ed.replace_section(node, &["space"], &rendered);
            }
        }
        if let Some(new_page) = edit.new_page
            && new_page != original.new_page
        {
            let mut rendered = Vec::new();
            render_layout(&mut rendered, None, inner, new_page);
            ed.replace_section(node, &["new page"], &rendered);
        }
        if edit.rubric.as_slice() != original.rubric {
            let mut rendered = Vec::new();
            render_rubric(&mut rendered, &edit.rubric, inner);
            ed.replace_section(node, &["rubric"], &rendered);
        }
        let choices: &[QaChoice] = edit.choices.as_deref().unwrap_or(original.choices);
        let select_all = edit.select_all.unwrap_or(original.select_all) && !choices.is_empty();
        let original_labels: Vec<String> = if !original.correct_choice_labels.is_empty() {
            original.correct_choice_labels.to_vec()
        } else {
            original
                .correct_choice_label
                .iter()
                .filter(|label| !label.is_empty())
                .cloned()
                .collect()
        };
        let labels: &[String] = edit
            .correct_choice_labels
            .as_deref()
            .unwrap_or(&original_labels);
        // A True/False question may be written as only its answer, "True", with
        // the two choices implied. Its answer is about to change to a letter or
        // to nothing, so the choices have to be written down first.
        let implied = !original.choices.is_empty()
            && !node
                .children
                .iter()
                .any(|child| section_key(child) == "choices");
        let write_choices = choices != original.choices
            || (implied && (labels != original_labels.as_slice() || select_all));
        if write_choices || select_all != original.select_all {
            let mut rendered = Vec::new();
            render_select_all(&mut rendered, select_all, inner);
            ed.replace_section(node, &["type"], &rendered);
        }
        if write_choices {
            let mut rendered = Vec::new();
            render_choices(&mut rendered, choices, inner);
            ed.replace_section(node, &["choices"], &rendered);
        }
        if edit.answers.as_slice() != original.answers
            || labels != original_labels.as_slice()
            || choices.is_empty() != original.choices.is_empty()
            // Beside written choices the answer is a letter, not "True".
            || (implied && write_choices)
        {
            let values: &[String] = if choices.is_empty() {
                &edit.answers
            } else {
                labels
            };
            let mut rendered = Vec::new();
            if !values.is_empty() {
                append_bullet(
                    &mut rendered,
                    inner,
                    if choices.is_empty() {
                        "**Answer**"
                    } else {
                        "**Correct**"
                    },
                );
                for value in values {
                    append_bullet(&mut rendered, inner + 2, value);
                }
            }
            ed.replace_section(node, &["correct", "answer", "answers"], &rendered);
        }
    }

    for &parent in new_parts.keys() {
        if parent < 0 {
            continue; // Written with the new question above.
        }
        let node = nodes[&(parent as usize)];
        if in_removed_section(&removed_sections, node) {
            continue;
        }
        // After the question's sections and saved parts, in the order added.
        let end = ed.end_of(node);
        ed.additions.entry(end).or_default().extend(rendered_parts(
            &new_parts,
            parent,
            node.indent + 2,
        ));
    }

    for version in version_edits.into_iter().flatten() {
        if version.original_label.is_none() {
            let label = strip(&version.label);
            let mut rendered = if label.is_empty() {
                vec![String::new()]
            } else {
                vec![String::new(), format!("## Version {label}"), String::new()]
            };
            if let Some(content) = new_version_content.get(&version.key) {
                rendered.extend(content.iter().cloned());
            }
            let end = ed.lines.len();
            ed.additions.entry(end).or_default().extend(rendered);
        }
    }

    for (insertion, rendered) in question_additions {
        ed.additions.entry(insertion).or_default().extend(rendered);
    }

    let additions = std::mem::take(&mut ed.additions);
    for (insertion, rendered) in additions {
        let mut text = format!("{}{newline}", rendered.join(&newline));
        if insertion > 0 && !ed.lines[insertion - 1].ends_with('\n') {
            text = format!("{newline}{text}");
        }
        ed.patches.push((insertion, insertion, text));
    }

    // Later parts of the file first, so earlier line numbers stay true. The
    // sort is stable, so patches at one place keep their order.
    let mut patches = std::mem::take(&mut ed.patches);
    patches.sort_by_key(|patch| std::cmp::Reverse((patch.0, patch.1)));
    for (start, end, text) in patches {
        splice(&mut ed.lines, start, end, text);
    }
    let result = ed.lines.concat();
    match metadata {
        Some(metadata)
            if metadata
                .question_orders
                .as_ref()
                .is_some_and(|o| !o.is_empty()) =>
        {
            reorder_questions(&result, &document, edits, metadata)
        }
        _ => Ok(result),
    }
}

/// Moves complete question blocks, keeping their Markdown formatting.
fn reorder_questions(
    source: &str,
    baseline: &QaDocument,
    edits: &[QuestionEdit],
    metadata: &DocumentEdit,
) -> Result<String, QaEditError> {
    // Match surviving baseline identities to the edited source before moving
    // any blocks. Parsing bullets here also works while rubric values are
    // incomplete.
    let mut lines: Vec<String> = splitlines_keepends(source)
        .into_iter()
        .map(str::to_string)
        .collect();
    let source_lines = splitlines(source);
    let (_, start) = parse_frontmatter(&source_lines);
    let (sections, _) = split_version_sections(&source_lines[start..], start + 1)?;
    let mut roots: HashMap<String, Vec<BulletItem>> = HashMap::new();
    for (label, content, line) in &sections {
        roots.insert(
            label.clone().unwrap_or_default(),
            parse_bullet_items(content, *line)?,
        );
    }
    let removed: HashSet<i64> = edits
        .iter()
        .filter(|edit| edit.remove)
        .map(|edit| edit.source_line)
        .collect();
    type Group<'a> = Vec<(i64, &'a BulletItem)>;
    let mut groups: HashMap<(String, Option<i64>), Group<'_>> = HashMap::new();
    let mut allowed: HashMap<(String, Option<i64>), HashSet<i64>> = HashMap::new();
    // (key, original label, label)
    let versions: Vec<(String, Option<String>, String)> = match &metadata.versions {
        Some(versions) => versions
            .iter()
            .map(|v| {
                (
                    v.key.clone(),
                    v.original_label.clone(),
                    strip(&v.label).to_string(),
                )
            })
            .collect(),
        None => {
            if baseline.versions.is_empty() {
                vec![(String::new(), Some(String::new()), String::new())]
            } else {
                baseline
                    .versions
                    .iter()
                    .map(|label| (label.clone(), Some(label.clone()), label.clone()))
                    .collect()
            }
        }
    };
    let empty: Vec<BulletItem> = Vec::new();
    for (key, original_label, label) in &versions {
        let original: &[QaQuestion] = match original_label {
            None => &[],
            Some(original_label) => match baseline.version_questions.get(original_label) {
                Some(questions) => questions,
                None if original_label.is_empty() => &baseline.questions,
                None => &[],
            },
        };
        let original_ids: Vec<i64> = original
            .iter()
            .filter_map(|q| q.source_line.0.map(|l| l as i64))
            .collect();
        let additions: Vec<i64> = edits
            .iter()
            .filter(|edit| {
                edit.source_line < 0
                    && edit.parent_source_line.is_none()
                    && edit.version.as_deref().unwrap_or("") == key
            })
            .map(|edit| edit.source_line)
            .collect();
        let identities: Vec<i64> = original_ids
            .iter()
            .chain(&additions)
            .copied()
            .filter(|identity| !removed.contains(identity))
            .collect();
        let nodes = roots.get(label).unwrap_or(&empty);
        if nodes.len() != identities.len() {
            return Err(QaEditError::value(
                "Question order no longer matches the draft.",
            ));
        }
        let top: Group<'_> = identities.iter().copied().zip(nodes.iter()).collect();
        groups.insert((key.clone(), None), top.clone());
        allowed.insert(
            (key.clone(), None),
            original_ids.iter().chain(&additions).copied().collect(),
        );
        let saved_parts: HashMap<i64, Vec<i64>> = original
            .iter()
            .filter_map(|q| {
                q.source_line.0.map(|line| {
                    (
                        line as i64,
                        q.subquestions
                            .iter()
                            .filter_map(|p| p.source_line.0.map(|l| l as i64))
                            .collect(),
                    )
                })
            })
            .collect();
        for (identity, parent) in top {
            // Saved parts first, then the parts the editor added,
            // which `edit_qa_markdown` writes after them in that order.
            let parts = saved_parts.get(&identity).cloned().unwrap_or_default();
            let new_parts: Vec<i64> = edits
                .iter()
                .filter(|edit| edit.source_line < 0 && edit.parent_source_line == Some(identity))
                .map(|edit| edit.source_line)
                .collect();
            let identities: Vec<i64> = parts
                .iter()
                .chain(&new_parts)
                .copied()
                .filter(|part| !removed.contains(part))
                .collect();
            if identities.is_empty() {
                continue;
            }
            let children: Vec<&BulletItem> = parent
                .children
                .iter()
                .filter(|child| is_part_item(child))
                .collect();
            if children.len() != identities.len() {
                return Err(QaEditError::value(
                    "Subquestion order no longer matches the draft.",
                ));
            }
            groups.insert(
                (key.clone(), Some(identity)),
                identities.iter().copied().zip(children).collect(),
            );
            allowed.insert(
                (key.clone(), Some(identity)),
                parts.iter().chain(&new_parts).copied().collect(),
            );
        }
    }

    let end_of = |lines: &[String], node: &BulletItem| {
        let mut end = node.line_no;
        while end < lines.len() {
            let text = &lines[end];
            let prefix = &text[..text.len() - text.trim_start_matches([' ', '\t']).len()];
            if !strip(text).is_empty() && indent_width(prefix) <= node.indent {
                break;
            }
            end += 1;
        }
        end
    };
    // Fixed line slots let a parent move include already-reordered children.
    let ranges: HashMap<usize, (usize, usize)> = groups
        .values()
        .flatten()
        .map(|(_, node)| (node.line_no, (node.line_no - 1, end_of(&lines, node))))
        .collect();
    let mut seen: HashSet<(String, Option<i64>)> = HashSet::new();
    let mut orders: Vec<&QuestionOrder> = metadata
        .question_orders
        .as_ref()
        .map_or_else(Vec::new, |orders| orders.iter().collect());
    orders.sort_by_key(|order| order.parent_source_line.is_none());
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    for order in orders {
        let key = (order.version.clone(), order.parent_source_line);
        if !seen.insert(key.clone()) {
            return Err(QaEditError::value("Specify each question order once."));
        }
        let Some(group) = groups.get(&key) else {
            let parent_removed = order
                .parent_source_line
                .is_some_and(|parent| removed.contains(&parent));
            if parent_removed || !versions.iter().any(|v| v.0 == order.version) {
                continue;
            }
            return Err(QaEditError::value(
                "Choose an existing question group to reorder.",
            ));
        };
        let distinct: HashSet<i64> = order.source_lines.iter().copied().collect();
        if distinct.len() != order.source_lines.len() || !distinct.is_subset(&allowed[&key]) {
            return Err(QaEditError::value(
                "Reorder questions only within their version or parent question.",
            ));
        }
        let mut identities: Vec<i64> = order
            .source_lines
            .iter()
            .copied()
            .filter(|identity| group.iter().any(|(id, _)| id == identity))
            .collect();
        let rest: Vec<i64> = group
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| !identities.contains(id))
            .collect();
        identities.extend(rest);
        if identities == group.iter().map(|(id, _)| *id).collect::<Vec<_>>() {
            continue;
        }
        let blocks: HashMap<i64, String> = group
            .iter()
            .map(|(identity, node)| {
                let (first, end) = ranges[&node.line_no];
                (*identity, lines[first..end].concat())
            })
            .collect();
        for ((_, node), identity) in group.iter().zip(&identities) {
            let (first, end) = ranges[&node.line_no];
            let mut block = blocks[identity].clone();
            if !block.is_empty() && !block.ends_with('\n') && end < lines.len() {
                block.push_str(newline);
            }
            lines[first] = block;
            for slot in &mut lines[first + 1..end] {
                slot.clear();
            }
        }
    }
    Ok(lines.concat())
}
