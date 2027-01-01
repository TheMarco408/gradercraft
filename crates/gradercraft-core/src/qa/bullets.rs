//! The outline of an answer key: front matter, `## Version` sections and the
//! tree of `- ` bullets.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::error::{Fail, QaParseError};
use super::media::{is_closing_fence, opening_fence};
use super::text::{expandtabs, indent_width, lstrip, quoted_list, rstrip, strip};

/// The front matter keys the parser knows (`FrontmatterMarker`).
pub(crate) const FRONTMATTER_KEYS: [&str; 18] = [
    "title",
    "instructions",
    "continued_page_header",
    "questions_start_page",
    "date",
    "show_date",
    "time_limit",
    "show_time_limit",
    "heading",
    "heading_image",
    "instructions_image",
    "blank_pages",
    "formula_sheet",
    "subtitle",
    "page_numbers",
    "footer",
    "name_position",
    "cover_page",
];

static VERSION_HEADER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*##\s+(.+?)\s*$").expect("version header regex"));
static VERSION_LABEL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^version\s+(.+)$").expect("version label regex"));

/// A front matter value: text, or a list when every line was a `- item`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FrontValue {
    Text(String),
    List(Vec<String>),
}

impl FrontValue {
    /// The value as an error message shows it: a list as `['a', 'b']`.
    pub(crate) fn to_message(&self) -> String {
        match self {
            FrontValue::Text(text) => text.clone(),
            FrontValue::List(items) => quoted_list(items),
        }
    }

    /// The value as one text: a list is joined with line breaks.
    pub(crate) fn to_text(&self) -> String {
        match self {
            FrontValue::Text(text) => text.clone(),
            FrontValue::List(items) => items.join("\n"),
        }
    }
}

pub(crate) type Frontmatter = HashMap<String, FrontValue>;

fn is_frontmatter_fence(line: &str) -> bool {
    strip(line) == "---"
}

/// The `---` block at the top, and the index of the first line after it.
pub(crate) fn parse_frontmatter(lines: &[&str]) -> (Frontmatter, usize) {
    let mut frontmatter = Frontmatter::new();
    if lines.len() < 2 || !is_frontmatter_fence(lines[0]) {
        return (frontmatter, 0);
    }

    let mut i = 1;
    let mut block: Vec<&str> = Vec::new();
    let mut closed = false;
    while i < lines.len() {
        if is_frontmatter_fence(lines[i]) {
            i += 1;
            closed = true;
            break;
        }
        block.push(lines[i]);
        i += 1;
    }
    if !closed {
        return (frontmatter, 0);
    }

    let mut key: Option<String> = None;
    let mut value_lines: Vec<&str> = Vec::new();
    let mut literal_block = false;

    fn flush(
        frontmatter: &mut Frontmatter,
        key: &mut Option<String>,
        value_lines: &mut Vec<&str>,
        literal_block: &mut bool,
    ) {
        if let Some(name) = key.take() {
            let value = if *literal_block {
                let normalized: Vec<&str> = value_lines
                    .iter()
                    .map(|line| line.strip_prefix("  ").unwrap_or(line))
                    .collect();
                let joined: Vec<&str> = normalized.iter().map(|line| rstrip(line)).collect();
                FrontValue::Text(rstrip(&joined.join("\n")).to_string())
            } else {
                let stripped: Vec<&str> = value_lines
                    .iter()
                    .map(|line| strip(line))
                    .filter(|line| !line.is_empty())
                    .collect();
                if !stripped.is_empty() && stripped.iter().all(|line| line.starts_with("- ")) {
                    FrontValue::List(
                        stripped
                            .iter()
                            .map(|line| strip(&line[2..]).to_string())
                            .collect(),
                    )
                } else {
                    FrontValue::Text(rstrip(&stripped.join("\n")).to_string())
                }
            };
            frontmatter.insert(name, value);
        }
        value_lines.clear();
        *literal_block = false;
    }

    for raw in block {
        let line = raw.trim_end_matches('\n');

        if line == lstrip(line)
            && let Some((name, value)) = line.split_once(':')
        {
            let name = strip(name);
            if !name.is_empty() {
                flush(
                    &mut frontmatter,
                    &mut key,
                    &mut value_lines,
                    &mut literal_block,
                );
                key = Some(name.to_string());
                let value = strip(value);

                if value == "|" {
                    literal_block = true;
                    value_lines.clear();
                    continue;
                }
                if !value.is_empty() {
                    frontmatter.insert(name.to_string(), FrontValue::Text(value.to_string()));
                    key = None;
                    value_lines.clear();
                    literal_block = false;
                    continue;
                }
                literal_block = false;
                value_lines.clear();
                continue;
            }
        }

        if key.is_some() {
            value_lines.push(line);
        }
    }
    flush(
        &mut frontmatter,
        &mut key,
        &mut value_lines,
        &mut literal_block,
    );
    (frontmatter, i)
}

/// One version's lines: its label, the lines and the line number of the first.
pub(crate) type VersionSection = (Option<String>, Vec<String>, usize);

fn parse_version_label(header_text: &str) -> Result<String, Fail> {
    let mut label = strip(header_text);
    if let Some(matched) = VERSION_LABEL_RE.captures(label) {
        label = strip(matched.get(1).map_or("", |m| m.as_str()));
    }
    if label.is_empty() {
        return Err(Fail::value("empty version header"));
    }
    Ok(label.to_string())
}

/// Splits the body at `## Version X` headers (not inside code blocks). The flag
/// says whether there were any headers.
pub(crate) fn split_version_sections(
    lines: &[&str],
    start_line: usize,
) -> Result<(Vec<VersionSection>, bool), Fail> {
    let mut sections: Vec<VersionSection> = Vec::new();
    let mut current_label: Option<String> = None;
    let mut current_lines: Vec<String> = Vec::new();
    let mut current_start = start_line;
    let mut saw_header = false;

    let mut fence: Option<String> = None;
    for (offset, line) in lines.iter().enumerate() {
        let line_no = start_line + offset;
        if let Some(open) = &fence {
            if is_closing_fence(line, open) {
                fence = None;
            }
            current_lines.push((*line).to_string());
            continue;
        }
        let opened = opening_fence(line);
        if let Some((open, _)) = &opened {
            fence = Some(open.clone());
        }
        let matched = if opened.is_some() {
            None
        } else {
            VERSION_HEADER_RE.captures(line)
        };
        let Some(matched) = matched else {
            current_lines.push((*line).to_string());
            continue;
        };

        saw_header = true;
        if current_label.is_some() || !current_lines.is_empty() {
            sections.push((
                current_label.take(),
                std::mem::take(&mut current_lines),
                current_start,
            ));
        }
        current_label = Some(parse_version_label(&matched[1])?);
        current_lines = Vec::new();
        current_start = line_no + 1;
    }

    if current_label.is_some() || !current_lines.is_empty() {
        sections.push((current_label, current_lines, current_start));
    }

    if !saw_header {
        let all = lines.iter().map(|line| (*line).to_string()).collect();
        return Ok((vec![(None, all, start_line)], false));
    }

    let mut cleaned = Vec::new();
    for (label, section_lines, section_start) in sections {
        if label.is_none() {
            if section_lines.iter().any(|line| !strip(line).is_empty()) {
                return Err(Fail::value(
                    "content found before the first version header; \
                     start versioned QA files with '## Version X'",
                ));
            }
            continue;
        }
        cleaned.push((label, section_lines, section_start));
    }
    Ok((cleaned, true))
}

/// A `- ` bullet with the bullets nested under it.
#[derive(Debug, Clone)]
pub(crate) struct BulletItem {
    pub text: String,
    pub indent: usize,
    pub line_no: usize,
    pub children: Vec<BulletItem>,
    pub continuation_lines: Vec<usize>,
}

struct Flat {
    text: String,
    indent: usize,
    line_no: usize,
    children: Vec<usize>,
    continuation_lines: Vec<usize>,
}

fn flat(arena: &mut [Option<Flat>], index: usize) -> &mut Flat {
    arena[index].as_mut().expect("bullet in arena")
}

fn build(arena: &mut [Option<Flat>], index: usize) -> BulletItem {
    let flat = arena[index].take().expect("each bullet is built once");
    let children = flat
        .children
        .iter()
        .map(|child| build(arena, *child))
        .collect();
    BulletItem {
        text: flat.text,
        indent: flat.indent,
        line_no: flat.line_no,
        children,
        continuation_lines: flat.continuation_lines,
    }
}

/// `^([ \t]*)-\s+(.*)$`: the indent and the text of a bullet line.
fn list_item(line: &str) -> Option<(&str, &str)> {
    let body = line.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - body.len()];
    let rest = body.strip_prefix('-')?;
    let text = lstrip(rest);
    if text.len() == rest.len() {
        return None;
    }
    // `.` does not match a line break; the lines have none left.
    Some((indent, text))
}

/// Reads the bullets of a block of lines into a tree. Code blocks keep their
/// lines as written, even blank ones and ones that look like bullets.
pub(crate) fn parse_bullet_items<S: AsRef<str>>(
    lines: &[S],
    start_line: usize,
) -> Result<Vec<BulletItem>, Fail> {
    let mut arena: Vec<Option<Flat>> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut fence: Option<String> = None;
    let mut fence_indent = 0usize;
    let mut fence_line = 0usize;

    for (offset, raw_line) in lines.iter().enumerate() {
        let raw_line = raw_line.as_ref();
        let line_no = start_line + offset;

        if let Some(open) = &fence {
            let raw_line = raw_line.trim_end_matches('\r');
            let top = *stack.last().expect("a code block belongs to a bullet");
            if is_closing_fence(raw_line, open) {
                let item = flat(&mut arena, top);
                item.text.push('\n');
                item.text.push_str(strip(raw_line));
                fence = None;
            } else {
                let expanded = expandtabs(raw_line);
                let spaces = expanded.len() - expanded.trim_start_matches(' ').len();
                let cut = fence_indent.min(spaces);
                let item = flat(&mut arena, top);
                item.text.push('\n');
                item.text.push_str(rstrip(&expanded[cut..]));
            }
            continue;
        }

        if strip(raw_line).is_empty() {
            continue;
        }

        if let Some((indent_text, text)) = list_item(raw_line) {
            let indent = indent_width(indent_text);
            let index = arena.len();
            arena.push(Some(Flat {
                text: strip(text).to_string(),
                indent,
                line_no,
                children: Vec::new(),
                continuation_lines: Vec::new(),
            }));

            while let Some(&top) = stack.last() {
                if flat(&mut arena, top).indent >= indent {
                    stack.pop();
                } else {
                    break;
                }
            }
            match stack.last() {
                Some(&parent) => flat(&mut arena, parent).children.push(index),
                None => roots.push(index),
            }
            stack.push(index);
            continue;
        }

        let Some(&top) = stack.last() else {
            return Err(Fail::value(format!(
                "expected list item ('- ...') at line {line_no}, got: {}",
                super::text::quoted(raw_line)
            )));
        };

        let leading = &raw_line[..raw_line.len() - raw_line.trim_start_matches([' ', '\t']).len()];
        let current_indent = indent_width(leading);
        if current_indent <= flat(&mut arena, top).indent {
            return Err(Fail::value(format!(
                "expected list item ('- ...') at line {line_no}, got: {}",
                super::text::quoted(raw_line)
            )));
        }

        if let Some((open, _)) = opening_fence(raw_line) {
            fence = Some(open);
            fence_indent = current_indent;
            fence_line = line_no;
            let item = flat(&mut arena, top);
            item.text.push('\n');
            item.text.push_str(strip(raw_line));
            continue;
        }

        let continuation = strip(raw_line);
        if !continuation.is_empty() {
            let item = flat(&mut arena, top);
            item.continuation_lines.push(line_no);
            if item.text.is_empty() {
                item.text = continuation.to_string();
            } else {
                item.text.push('\n');
                item.text.push_str(continuation);
            }
        }
    }

    if let Some(open) = fence {
        return Err(Fail::Parse(QaParseError::at_line(
            format!("the code block that starts at line {fence_line} is never closed with {open}"),
            fence_line,
        )));
    }
    Ok(roots
        .into_iter()
        .map(|root| build(&mut arena, root))
        .collect())
}

/// `**Name**` or `Name:` as a lowercase section name.
pub(crate) fn normalize_section_name(text: &str) -> String {
    let cleaned = strip_bold(text);
    strip(cleaned.trim_end_matches(':')).to_lowercase()
}

/// The text without `**` around it.
pub(crate) fn strip_bold(text: &str) -> String {
    let cleaned = strip(text);
    if cleaned.starts_with("**") && cleaned.ends_with("**") && cleaned.len() >= 4 {
        strip(&cleaned[2..cleaned.len() - 2]).to_string()
    } else {
        cleaned.to_string()
    }
}

/// `**Type** select all` on one line, or "select all that apply".
static SELECT_ALL_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\*\*\s*type\s*:?\s*\*\*\s*:?\s*select[\s_-]+all(\s+that\s+apply)?$")
        .expect("select all regex")
});

/// Whether a `**Type**` item says "select all" on its own line instead of in a
/// bullet under it.
pub(crate) fn is_select_all_line(item: &BulletItem) -> bool {
    item.children.is_empty() && SELECT_ALL_LINE.is_match(strip(&item.text))
}

/// An item's section name; a `**Code**` item's own lines are its code.
pub(crate) fn section_key(item: &BulletItem) -> String {
    let head = item.text.split('\n').next().unwrap_or("");
    let head_name = normalize_section_name(head);
    if head_name == "code" || head_name == "answer code" {
        return head_name;
    }
    if is_select_all_line(item) {
        return "type".to_string();
    }
    normalize_section_name(&item.text)
}

/// The non-empty texts of an item's children.
pub(crate) fn section_values(item: &BulletItem) -> Vec<String> {
    item.children
        .iter()
        .filter(|child| !strip(&child.text).is_empty())
        .map(|child| strip(&child.text).to_string())
        .collect()
}
