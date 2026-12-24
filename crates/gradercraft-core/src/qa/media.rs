//! Images and code shown with a question, read from an answer key and
//! written back to it.
//!
//! In the answer key, under a question or a part:
//!
//! ```text
//! - (5 points) What does this print?
//!   - **Code**
//!     ```python
//!     for i in range(3):
//!         print(i)
//!     ```
//!   - **Image**
//!     - ![Graph of f(x)](assets/3f2a....png){width=60%}
//! ```
//!
//! One bullet per image. `width` is the share of the question's width the image
//! takes: 35% (small), 60% (medium, the default), 100% (full), or any size from
//! 10% to 100%. An image path is relative.
//!
//! A picture students draw on, such as blank axes for a sketch, says so with
//! `draw`: `![Axes](assets/axes.png){width=60% draw}`. Its answer box then
//! includes the picture, so the drawing reaches the grader. Other pictures
//! stay out of the box, so printed material is not taken for an answer.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::text::{quoted, strip};

pub const DEFAULT_IMAGE_WIDTH: u32 = 60;
pub const MIN_IMAGE_WIDTH: u32 = 10;
pub const MAX_IMAGE_WIDTH: u32 = 100;
const IMAGE_SUFFIXES: [&str; 4] = [".png", ".jpg", ".jpeg", ".pdf"];

static IMAGE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^!\[(?P<alt>[^\]\n]*)\]\((?P<src>[^)\s]+)\)(?:\{(?P<options>[^}\n]*)\})?$")
        .expect("image regex")
});
/// What may stand in an image's braces: a width, then `draw`, either one
/// alone, with any spaces around them. For example `{width=60% draw}`.
static IMAGE_OPTIONS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:width\s*=\s*(?P<width>[0-9]+(?:\.[0-9]+)?)\s*%)?\s*(?P<draw>draw)?\s*$")
        .expect("image options regex")
});
static FENCE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<fence>`{3,}|~{3,})\s*(?P<language>[\w#+.-]*)\s*$").expect("fence regex")
});

/// A picture shown with a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaImage {
    pub src: String,
    #[serde(default)]
    pub alt: String,
    #[serde(default = "default_image_width")]
    pub width: u32,
    /// Students draw on this picture, so it belongs in the answer box. Left
    /// out when false, so keys and their fingerprints stay as they were.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub draw: bool,
}

/// The width of a picture, in percent of the line, when none is given.
fn default_image_width() -> u32 {
    DEFAULT_IMAGE_WIDTH
}

/// A fenced code block shown with a question.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QaCode {
    pub text: String,
    #[serde(default)]
    pub language: String,
}

/// Why `src` can't be an image path, or `None`. Only relative paths inside the
/// answer key's folder; never a web address or a path that climbs out.
pub fn image_path_error(src: &str) -> Option<&'static str> {
    if src.contains("://")
        || src.starts_with(['/', '\\'])
        || src.starts_with("data:")
        || src.contains(':')
    {
        return Some("Use a path relative to the answer key, such as images/graph.png.");
    }
    let normalized = src.replace('\\', "/");
    // PurePosixPath(...).parts: empty and "." components are dropped.
    let parts: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.is_empty() || parts.contains(&"..") {
        return Some("An image path can't leave the answer key's folder.");
    }
    let name = src
        .split('/')
        .rfind(|part| !part.is_empty() && *part != ".")
        .unwrap_or("");
    let suffix = match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i..].to_lowercase(),
        _ => String::new(),
    };
    if !IMAGE_SUFFIXES.contains(&suffix.as_str()) {
        return Some("Images must be PNG, JPEG or PDF files.");
    }
    None
}

/// An `![alt](path){width=60%}` bullet. The error is the teacher's message
/// (without a line number).
pub fn parse_image(text: &str) -> Result<QaImage, String> {
    let trimmed = strip(text);
    let shape = || {
        format!(
            "write an image as ![description](path){{width=60%}}, or {{width=60% draw}} \
             for a picture students draw on, got {}",
            quoted(trimmed)
        )
    };
    let Some(matched) = IMAGE_RE.captures(trimmed) else {
        return Err(shape());
    };
    let options = match matched.name("options") {
        Some(options) => Some(
            IMAGE_OPTIONS_RE
                .captures(options.as_str())
                .ok_or_else(shape)?,
        ),
        None => None,
    };
    let src = &matched["src"];
    if let Some(error) = image_path_error(src) {
        return Err(format!("image {}: {error}", quoted(src)));
    }
    let percent = match options.as_ref().and_then(|options| options.name("width")) {
        None => DEFAULT_IMAGE_WIDTH as f64,
        Some(width) => width
            .as_str()
            .parse::<f64>()
            .unwrap_or(f64::NAN)
            .round_ties_even(),
    };
    if !(MIN_IMAGE_WIDTH as f64..=MAX_IMAGE_WIDTH as f64).contains(&percent) {
        return Err(format!(
            "image {}: width must be from {MIN_IMAGE_WIDTH}% to {MAX_IMAGE_WIDTH}%",
            quoted(src)
        ));
    }
    Ok(QaImage {
        src: src.to_string(),
        alt: strip(&matched["alt"]).to_string(),
        width: percent as u32,
        draw: options.is_some_and(|options| options.name("draw").is_some()),
    })
}

/// `markdown` with each picture path that is a key of `paths` replaced by its
/// value. Only lines that are a picture bullet change; line endings stay.
pub fn replace_image_paths(markdown: &str, paths: &HashMap<String, String>) -> String {
    markdown
        .split_inclusive('\n')
        .map(|line| {
            let bullet = line.trim_start_matches(['-', '*', '+', ' ', '\t']);
            match parse_image(bullet).ok().and_then(|found| {
                let new = paths.get(&found.src)?;
                // With the brackets, so a description naming the file stays.
                Some(line.replacen(&format!("]({})", found.src), &format!("]({new})"), 1))
            }) {
                Some(changed) => changed,
                None => line.to_string(),
            }
        })
        .collect()
}

/// An image as the answer key writes it: `![alt](src){width=60%}`, with
/// ` draw` before the closing brace for a picture students draw on.
pub fn render_image(image: &QaImage) -> String {
    let alt = image.alt.replace(']', "").replace('\n', " ");
    format!(
        "![{}]({}){{width={}%{}}}",
        strip(&alt),
        image.src,
        image.width,
        if image.draw { " draw" } else { "" }
    )
}

/// Fence lines and body, with a longer fence when the code itself has a fence.
pub fn render_code(code: &QaCode) -> Vec<String> {
    let mut longest = 2usize;
    let mut run = 0usize;
    for c in code.text.chars().chain(std::iter::once(' ')) {
        if c == '`' {
            run += 1;
        } else {
            if run >= 3 {
                longest = longest.max(run);
            }
            run = 0;
        }
    }
    let fence = "`".repeat(3.max(longest + 1));
    let mut lines = vec![format!("{fence}{}", code.language)];
    lines.extend(code.text.split('\n').map(str::to_string));
    lines.push(fence);
    lines
}

/// The fence and language of a line that opens a code block, if it does.
pub fn opening_fence(line: &str) -> Option<(String, String)> {
    let matched = FENCE_RE.captures(strip(line))?;
    Some((
        matched["fence"].to_string(),
        matched["language"].to_string(),
    ))
}

/// Whether `line` closes a block opened with `fence`.
pub fn is_closing_fence(line: &str, fence: &str) -> bool {
    let stripped = strip(line);
    let Some(fence_char) = fence.chars().next() else {
        return false;
    };
    let run = fence.chars().count();
    stripped.chars().all(|c| c == fence_char) && stripped.chars().count() >= run
}

/// A `**Code**` section's text: one fenced block.
pub fn parse_code(text: &str) -> Result<QaCode, String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let opened = opening_fence(lines[0]);
    let Some((fence, language)) = opened else {
        return Err(NOT_FENCED.to_string());
    };
    if lines.len() < 2 || !is_closing_fence(lines[lines.len() - 1], &fence) {
        return Err(NOT_FENCED.to_string());
    }
    let body = lines[1..lines.len() - 1].join("\n");
    if strip(&body).is_empty() {
        return Err("the code block is empty".to_string());
    }
    Ok(QaCode {
        text: body,
        language,
    })
}

const NOT_FENCED: &str = "put code in a fenced block: ``` on the line before and after";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_have_sizes() {
        assert_eq!(
            parse_image("![Graph of f](assets/graph.png){width=35%}").unwrap(),
            QaImage {
                src: "assets/graph.png".into(),
                alt: "Graph of f".into(),
                width: 35,
                draw: false,
            }
        );
        assert_eq!(parse_image("![Table](assets/table.jpg)").unwrap().width, 60);
        assert_eq!(
            parse_image("![x](a.png){ width = 99.6 % }").unwrap().width,
            100
        );
    }

    #[test]
    fn a_picture_students_draw_on_says_so_and_is_written_back() {
        let axes = parse_image("![Axes](assets/axes.png){width=60% draw}").unwrap();
        assert!(axes.draw);
        assert_eq!(axes.width, 60);
        assert_eq!(
            render_image(&axes),
            "![Axes](assets/axes.png){width=60% draw}"
        );
        // Alone it keeps the usual width.
        let alone = parse_image("![Axes](assets/axes.png){ draw }").unwrap();
        assert!(alone.draw && alone.width == DEFAULT_IMAGE_WIDTH);
        // Without it, nothing changes.
        let plain = parse_image("![Table](assets/t.png){width=35%}").unwrap();
        assert!(!plain.draw);
        assert_eq!(render_image(&plain), "![Table](assets/t.png){width=35%}");
        assert!(!serde_json::to_string(&plain).unwrap().contains("draw"));
        // Anything else in the braces is refused, with how to write it.
        for wrong in ["{draw width=60%}", "{width=60% drawn}", "{size=60%}"] {
            let error = parse_image(&format!("![x](a.png){wrong}")).unwrap_err();
            assert!(error.contains("{width=60% draw}"), "{wrong}: {error}");
        }
    }

    #[test]
    fn bad_images_are_refused() {
        let cases = [
            ("![x](https://example.com/a.png)", "relative"),
            ("![x](../a.png)", "leave"),
            ("![x](a.gif)", "PNG, JPEG or PDF"),
            ("![x](a.png){width=5%}", "10% to 100%"),
            ("a.png", "![description]"),
        ];
        for (text, message) in cases {
            let error = parse_image(text).unwrap_err();
            assert!(error.contains(message), "{text}: {error}");
        }
        assert_eq!(
            parse_image("a.png").unwrap_err(),
            "write an image as ![description](path){width=60%}, or {width=60% draw} for a \
             picture students draw on, got 'a.png'"
        );
        assert_eq!(
            parse_image("![x](a.gif)").unwrap_err(),
            "image 'a.gif': Images must be PNG, JPEG or PDF files."
        );
    }

    #[test]
    fn code_is_one_fenced_block() {
        let code = parse_code("```python\nx = 1\n\ny = 2\n```").unwrap();
        assert_eq!(
            code,
            QaCode {
                text: "x = 1\n\ny = 2".into(),
                language: "python".into()
            }
        );
        assert_eq!(parse_code("x = 1").unwrap_err(), NOT_FENCED);
        assert_eq!(parse_code("```").unwrap_err(), NOT_FENCED);
        assert_eq!(
            parse_code("```\n```").unwrap_err(),
            "the code block is empty"
        );
        assert_eq!(
            parse_code("```\n  \n```").unwrap_err(),
            "the code block is empty"
        );
    }

    #[test]
    fn fences_open_and_close() {
        assert_eq!(
            opening_fence("  ````rust "),
            Some(("````".into(), "rust".into()))
        );
        assert_eq!(opening_fence("``"), None);
        assert!(is_closing_fence("  ```` ", "```"));
        assert!(!is_closing_fence("``", "```"));
        assert!(!is_closing_fence("```x", "```"));
    }
}
