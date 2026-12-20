//! Formatted text in question text.
//!
//! The markup is Markdown's emphasis plus Pandoc-style attributes:
//!
//! * `**bold**`, `*italic*` and `***both***`;
//! * `[text]{.underline}`, `[text]{color=blue}`, or both.
//!
//! Text that was never meant as markup prints as typed: a `*` only opens when
//! the next character is not a space and the one before is not a letter or
//! digit, and only closes the other way round, so `2*3*4` and `a * b` stay as
//! they are; nothing between `$` signs is formatted; a backslash escapes `*`,
//! `[`, `]`, `{`, `}`, `$` and `\`; a bracket with unknown attributes prints as
//! typed.

use super::constants::Color;
use super::fonts::Fonts;

pub const COLORS: [(&str, Color); 7] = [
    ("black", (0.0, 0.0, 0.0)),
    ("gray", (0.33, 0.33, 0.33)),
    ("red", (0.73, 0.11, 0.11)),
    ("blue", (0.11, 0.31, 0.85)),
    ("green", (0.08, 0.5, 0.24)),
    ("purple", (0.49, 0.13, 0.81)),
    ("orange", (0.76, 0.25, 0.05)),
];
const ESCAPABLE: &str = "*[]{}$\\";
/// The slant of italic drawn from an upright font (Computer Modern has no
/// bundled italic): x moves right by this share of the height above the baseline.
pub const FAUX_ITALIC_SLANT: f64 = 0.21;

pub fn color_named(name: &str) -> Option<Color> {
    COLORS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// A stretch of text drawn the same way.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Option<String>,
}

impl Run {
    pub fn plain(text: impl Into<String>) -> Run {
        Run {
            text: text.into(),
            ..Run::default()
        }
    }

    fn is_plain(&self) -> bool {
        !(self.bold || self.italic || self.underline || self.color.is_some())
    }

    fn same_look(&self, other: &Run) -> bool {
        self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && self.color == other.color
    }

    fn with_text(&self, text: String) -> Run {
        Run {
            text,
            ..self.clone()
        }
    }
}

pub type Line = Vec<Run>;

fn starts_with_at(text: &[char], index: usize, pat: &str) -> bool {
    pat.chars()
        .enumerate()
        .all(|(offset, c)| text.get(index + offset) == Some(&c))
}

fn opens(text: &[char], index: usize, width: usize) -> bool {
    let after = index + width;
    if after >= text.len() || text[after].is_whitespace() || text[after] == '*' {
        return false;
    }
    index == 0 || !text[index - 1].is_alphanumeric()
}

fn closes(text: &[char], index: usize, width: usize, start: usize) -> bool {
    if index <= start || text[index - 1].is_whitespace() {
        return false;
    }
    let after = index + width;
    after >= text.len() || !(text[after].is_alphanumeric() || text[after] == '*')
}

/// Where a `$…$` starting at `index` ends (the closing `$`), if it does.
fn math_end(text: &[char], index: usize) -> Option<usize> {
    let mut j = index + 1;
    while j < text.len() {
        if text[j] == '\\' {
            j += 2;
            continue;
        }
        if text[j] == '$' {
            return if j > index + 1 { Some(j) } else { None };
        }
        j += 1;
    }
    None
}

fn find_closer(text: &[char], start: usize, delimiter: &str) -> Option<usize> {
    let width = delimiter.len();
    let mut j = start;
    while j < text.len() {
        let c = text[j];
        if c == '\\' {
            j += 2;
            continue;
        }
        if c == '$'
            && let Some(end) = math_end(text, j)
        {
            j = end + 1;
            continue;
        }
        if c == '*' {
            if width < 3 && starts_with_at(text, j, "***") {
                // Three stars after text close an inner emphasis and this one
                // together (`**bold *both***`): this one ends with the last
                // stars. After a space they open bold italic: step over them.
                let last = j + 3 - width;
                if j > start && !text[j - 1].is_whitespace() && closes(text, last, width, start) {
                    return Some(last);
                }
                let inner = if opens(text, j, 3) {
                    find_closer(text, j + 3, "***")
                } else {
                    None
                };
                j = inner.map_or(j + 3, |i| i + 3);
                continue;
            }
            if delimiter == "*" && starts_with_at(text, j, "**") {
                // A bold pair inside italic text: step over both stars.
                j += 2;
                continue;
            }
            if starts_with_at(text, j, delimiter) && closes(text, j, width, start) {
                return Some(j);
            }
        }
        j += 1;
    }
    None
}

/// The `]` matching the `[` at `index`.
fn bracket_end(text: &[char], index: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut j = index;
    while j < text.len() {
        match text[j] {
            '\\' => {
                j += 2;
                continue;
            }
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(j);
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

#[derive(Default)]
struct Look {
    underline: bool,
    color: Option<String>,
}

/// `.underline color=red` as a look, or `None` when anything is unknown.
fn attributes(raw: &str) -> Option<Look> {
    let mut look = Look::default();
    let mut any = false;
    for token in raw.split_whitespace() {
        if token == ".underline" {
            look.underline = true;
        } else if let Some(name) = token.strip_prefix("color=")
            && color_named(name).is_some()
        {
            look.color = Some(name.to_string());
        } else {
            return None;
        }
        any = true;
    }
    any.then_some(look)
}

fn parse(text: &[char], look: &Run, out: &mut Vec<Run>) {
    let mut buffer = String::new();
    let flush = |buffer: &mut String, out: &mut Vec<Run>| {
        if !buffer.is_empty() {
            out.push(look.with_text(std::mem::take(buffer)));
        }
    };
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c == '\\' && i + 1 < text.len() && ESCAPABLE.contains(text[i + 1]) {
            buffer.push(text[i + 1]);
            i += 2;
            continue;
        }
        if c == '$'
            && let Some(end) = math_end(text, i)
        {
            buffer.extend(&text[i..=end]);
            i = end + 1;
            continue;
        }
        if c == '*' {
            let delimiter = if starts_with_at(text, i, "***") {
                "***"
            } else if starts_with_at(text, i, "**") {
                "**"
            } else {
                "*"
            };
            let width = delimiter.len();
            if opens(text, i, width)
                && let Some(close) = find_closer(text, i + width, delimiter)
            {
                flush(&mut buffer, out);
                let inner = Run {
                    bold: look.bold || width >= 2,
                    italic: look.italic || width == 1 || width == 3,
                    ..look.clone()
                };
                parse(&text[i + width..close], &inner, out);
                i = close + width;
                continue;
            }
            buffer.extend(&text[i..i + width]);
            i += width;
            continue;
        }
        if c == '['
            && let Some(end) = bracket_end(text, i)
            && text.get(end + 1) == Some(&'{')
            && let Some(rel) = text[end + 2..].iter().position(|&ch| ch == '}')
        {
            let attr_end = end + 2 + rel;
            let raw: String = text[end + 2..attr_end].iter().collect();
            if let Some(attrs) = attributes(&raw) {
                flush(&mut buffer, out);
                let inner = Run {
                    underline: look.underline || attrs.underline,
                    color: attrs.color.or_else(|| look.color.clone()),
                    ..look.clone()
                };
                parse(&text[i + 1..end], &inner, out);
                i = attr_end + 1;
                continue;
            }
        }
        buffer.push(c);
        i += 1;
    }
    flush(&mut buffer, out);
}

fn merge(runs: impl IntoIterator<Item = Run>) -> Line {
    let mut merged: Line = Vec::new();
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        match merged.last_mut() {
            Some(last) if last.same_look(&run) => last.text.push_str(&run.text),
            _ => merged.push(run),
        }
    }
    merged
}

/// The runs `text` prints as.
pub fn parse_rich(text: &str) -> Line {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    parse(&chars, &Run::default(), &mut out);
    merge(out)
}

/// `text` as printed, without markup.
pub fn plain_text(text: &str) -> String {
    parse_rich(text).iter().map(|r| r.text.as_str()).collect()
}

/// Whether `text` prints differently from how it is typed.
pub fn has_markup(text: &str) -> bool {
    if !text.contains(['*', '[', '\\']) {
        return false;
    }
    let runs = parse_rich(text);
    runs.iter().any(|r| !r.is_plain())
        || runs.iter().map(|r| r.text.as_str()).collect::<String>() != text
}

/// Attribute brackets that look intended but are not understood
/// (`rich_text_errors`). Question text keeps such brackets as typed; a
/// style's header rows refuse them, so a typo in a colour shows up while the
/// style is made.
pub fn rich_text_errors(text: &str) -> Vec<String> {
    let names: Vec<&str> = COLORS.iter().map(|(name, _)| *name).collect();
    let mut errors = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find("]{") {
        let start = from + found;
        if let Some(close) = text[start + 2..].find('}') {
            let raw = &text[start + 2..start + 2 + close];
            if attributes(raw).is_none() {
                errors.push(format!(
                    "{{{}}} is not a format GraderCraft knows. Use {{.underline}} or {{color=…}} with one of: {}.",
                    raw.trim(),
                    names.join(", ")
                ));
            }
        }
        from = start + 2;
    }
    errors
}

// Measuring and drawing.

/// The face of a run, and whether italic must be drawn slanted (always:
/// no italic is bundled).
pub fn run_is_bold(run: &Run) -> bool {
    run.bold
}

pub fn run_width(run: &Run, fontsize: f64, fonts: &Fonts) -> f64 {
    fonts.width(&run.text, fontsize, run.bold)
}

pub fn line_width(line: &[Run], fontsize: f64, fonts: &Fonts) -> f64 {
    line.iter().map(|r| run_width(r, fontsize, fonts)).sum()
}

/// Split runs into words (lists of runs), dropping the spaces between.
fn words(runs: &[Run]) -> Vec<Vec<Run>> {
    let mut words: Vec<Vec<Run>> = Vec::new();
    let mut current: Vec<Run> = Vec::new();
    for run in runs {
        let mut piece = String::new();
        for ch in run.text.chars() {
            if ch.is_whitespace() {
                if !piece.is_empty() {
                    current.push(run.with_text(std::mem::take(&mut piece)));
                }
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            } else {
                piece.push(ch);
            }
        }
        if !piece.is_empty() {
            current.push(run.with_text(piece));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// The space between two words: underlined or coloured only when both sides are.
fn space(before: &Run, after: &Run) -> Run {
    if before.same_look(after) {
        before.with_text(" ".to_string())
    } else {
        Run {
            bold: before.bold && after.bold,
            ..Run::plain(" ")
        }
    }
}

/// Cut a line that is too wide and end it with "...".
fn truncate(line: &[Run], max_width: f64, fontsize: f64, fonts: &Fonts) -> Vec<Run> {
    let mut runs: Vec<Run> = line.to_vec();
    while let Some(last) = runs.last().cloned() {
        let mut candidate = runs[..runs.len() - 1].to_vec();
        candidate.push(last.with_text(format!("{}...", last.text)));
        if line_width(&candidate, fontsize, fonts) <= max_width {
            return candidate;
        }
        if last.text.chars().count() > 1 {
            let mut shorter: String = last.text.clone();
            shorter.pop();
            let n = runs.len();
            runs[n - 1] = last.with_text(shorter.trim_end().to_string());
        } else {
            runs.pop();
        }
    }
    Vec::new()
}

/// Wrap runs into lines no wider than `max_width`; a word too long for a line
/// is cut and ends with "...".
pub fn wrap_runs(runs: &[Run], max_width: f64, fontsize: f64, fonts: &Fonts) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut current: Vec<Run> = Vec::new();
    for word in words(runs) {
        let candidate: Vec<Run> = match current.last() {
            Some(last) => {
                let mut c = current.clone();
                c.push(space(last, &word[0]));
                c.extend(word.iter().cloned());
                c
            }
            None => word.clone(),
        };
        if current.is_empty() || line_width(&candidate, fontsize, fonts) <= max_width {
            current = candidate;
            continue;
        }
        lines.push(merge(current));
        current = word;
    }
    if !current.is_empty() {
        lines.push(merge(current));
    }
    lines
        .into_iter()
        .map(|line| {
            if line_width(&line, fontsize, fonts) <= max_width {
                line
            } else {
                merge(truncate(&line, max_width, fontsize, fonts))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(text: &str) -> Vec<(String, bool, bool, bool, Option<String>)> {
        parse_rich(text)
            .into_iter()
            .map(|r| (r.text, r.bold, r.italic, r.underline, r.color))
            .collect()
    }

    #[test]
    fn plain_text_is_one_plain_run() {
        assert_eq!(
            look("just words"),
            [("just words".into(), false, false, false, None)]
        );
        assert!(!has_markup("just words"));
        assert!(!has_markup("2*3*4 and a * b"));
        assert_eq!(plain_text("2*3*4 and a * b"), "2*3*4 and a * b");
    }

    #[test]
    fn emphasis_underline_and_colour() {
        assert_eq!(
            look("a **b** *c* ***d***"),
            [
                ("a ".into(), false, false, false, None),
                ("b".into(), true, false, false, None),
                (" ".into(), false, false, false, None),
                ("c".into(), false, true, false, None),
                (" ".into(), false, false, false, None),
                ("d".into(), true, true, false, None),
            ]
        );
        assert_eq!(
            look("[x]{.underline color=red}"),
            [("x".into(), false, false, true, Some("red".into()))]
        );
        assert!(has_markup("**b**"));
    }

    #[test]
    fn math_escapes_and_unknown_attributes_print_as_typed() {
        assert_eq!(plain_text("$a*b*c$ and \\*star\\*"), "$a*b*c$ and *star*");
        assert_eq!(plain_text("[x]{color=pink}"), "[x]{color=pink}");
        assert!(!has_markup("[x]{color=pink}"));
        assert!(has_markup("\\*x"));
    }

    #[test]
    fn wrapping_breaks_between_words_and_cuts_a_word_too_long() {
        let fonts = Fonts::new();
        let runs = parse_rich("**one** two three four five six seven eight nine ten");
        let lines = wrap_runs(&runs, 80.0, 11.0, &fonts);
        assert!(lines.len() > 2);
        for line in &lines {
            assert!(line_width(line, 11.0, &fonts) <= 80.0 + 1e-6);
        }
        assert!(lines[0][0].bold);
        let cut = wrap_runs(
            &parse_rich("Supercalifragilisticexpialidocious"),
            40.0,
            11.0,
            &fonts,
        );
        assert_eq!(cut.len(), 1);
        assert!(cut[0].last().unwrap().text.ends_with("..."));
    }
}
