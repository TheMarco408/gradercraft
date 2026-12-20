//! Working with the teacher's own AI assistant (Claude, ChatGPT, Codex, ...).
//!
//! The assistant works in a folder made for it, never in the course:
//!
//! - a *copy* of an assignment ([`copies`]) holds the answers still to grade,
//!   with a code in place of each student, and the assistant reads, grades
//!   and suggests there ([`folder`], [`suggestions`]);
//! - an *answer-key folder* ([`key_folder`]) holds the key and no student
//!   work.
//!
//! Nothing it writes counts before the teacher takes it into the course.

pub mod copies;
pub mod folder;
pub mod key_folder;
pub mod suggestions;

#[cfg(test)]
mod tests;

use crate::ai_work::Class;
use crate::ai_work::identities::Scrubber;
use crate::assignments::AssignmentError;
use crate::course::CourseError;
use crate::submissions::SubmissionError;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

/// The service an assistant's grades and readings are kept under.
pub const PROVIDER: &str = "agent";
pub const KEY_FILE: &str = "qa.md";
const INSTRUCTIONS: &str = "AGENTS.md";
const HIDDEN: &str = ".gradercraft";
const FORMAT: u32 = 1;

/// Why something about an assistant's work was refused.
#[derive(Debug, thiserror::Error)]
pub enum AssistantError {
    /// 422; written for whoever asked, the teacher or the assistant.
    #[error("{0}")]
    Refused(String),
    /// 404.
    #[error("{0}")]
    NotFound(String),
    #[error(transparent)]
    Course(#[from] SubmissionError),
}

impl From<CourseError> for AssistantError {
    fn from(e: CourseError) -> Self {
        Self::Course(e.into())
    }
}

impl From<AssignmentError> for AssistantError {
    fn from(e: AssignmentError) -> Self {
        Self::Course(e.into())
    }
}

type Done<T> = Result<T, AssistantError>;

fn refuse<T>(message: impl Into<String>) -> Done<T> {
    Err(AssistantError::Refused(message.into()))
}

fn not_written(path: &Path) -> impl FnOnce(std::io::Error) -> AssistantError + '_ {
    move |e| AssistantError::Refused(format!("Could not write {}: {e}", path.display()))
}

fn write(path: &Path, content: impl AsRef<[u8]>) -> Done<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(not_written(folder))?;
    }
    std::fs::write(path, content).map_err(not_written(path))
}

// ----- What the folder is -----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Grading,
    AnswerKey,
}

/// What a copy of an assignment is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Purpose {
    #[default]
    Grading,
    /// Only drafting partial credit: nothing is graded.
    Rubrics,
}

/// Says what an assistant's folder is, in `.gradercraft/assistant.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    format: u32,
    pub kind: Kind,
    #[serde(default)]
    pub purpose: Purpose,
    #[serde(default)]
    name: String,
    /// For an answer-key folder: which assignment it is for, and the key it
    /// started from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<key_folder::Origin>,
}

impl Marker {
    fn path(folder: &Path) -> PathBuf {
        folder.join(HIDDEN).join("assistant.json")
    }

    pub fn read(folder: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(Self::path(folder)).ok()?;
        let marker: Self = serde_json::from_str(&text).ok()?;
        (marker.format == FORMAT).then_some(marker)
    }

    fn write(&self, folder: &Path) -> Done<()> {
        write(&Self::path(folder), pretty(self))
    }
}

fn pretty(value: &impl Serialize) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

// ----- Instructions -----

const GRADING_GUIDE: &str = include_str!("../../../../guides/agent-packet.md");
const RUBRICS_GUIDE: &str = include_str!("../../../../guides/agent-rubrics.md");
const KEY_GUIDE: &str = include_str!("../../../../guides/agent-answer-key.md");
const KEY_FORMAT_GUIDE: &str = include_str!("../../../../guides/qa-format.md");
/// For an assistant that only has the tools, not the folder.
pub const TOOLS_GUIDE: &str = include_str!("../../../../guides/agent-mcp.md");

/// What the teacher says to the assistant in its folder.
pub const GRADING_PROMPT: &str = "Read AGENTS.md in this folder and follow it exactly: grade the \
     answers that are still open, then give me a short summary.";
pub const RUBRICS_PROMPT: &str = "Read AGENTS.md in this folder and follow it exactly: draft \
     partial-credit rubrics from the answers, then give me a short summary.";
pub const KEY_PROMPT: &str = "Read AGENTS.md in this folder and follow it exactly: do the task it \
     gives you on qa.md, check it, then tell me what you were unsure of.";

/// `AGENTS.md`, which Codex and most others read, and the `CLAUDE.md` that
/// points Claude Code to it.
fn write_instructions(folder: &Path, guide: &str, fill: &[(&str, &str)]) -> Done<()> {
    let text = fill.iter().fold(guide.to_string(), |text, (name, value)| {
        text.replace(&format!("{{{name}}}"), value)
    });
    write(&folder.join(INSTRUCTIONS), text)?;
    write(&folder.join("CLAUDE.md"), format!("@{INSTRUCTIONS}\n"))
}

/// Claude Code's own settings for the folder: no reading outside it, least of
/// all in the course, and no question about the one command it needs.
fn write_settings(folder: &Path, course: &Path, program: &Program) -> Done<()> {
    let course = course.to_string_lossy().replace('\\', "/");
    // In these rules `//` starts an absolute path.
    let inside = format!("//{}/**", course.trim_start_matches('/'));
    let settings = json!({
        "$schema": "https://json.schemastore.org/claude-code-settings.json",
        "permissions": {
            "blockReadsOutsideWorkingDirectories": true,
            "allow": [format!("Bash({} agent *)", program.shell())],
            "deny": [format!("Read({inside})"), format!("Edit({inside})")],
        },
        "sandbox": {"enabled": true, "filesystem": {"denyRead": [course]}},
    });
    write(&folder.join(".claude/settings.json"), pretty(&settings))
}

// ----- The command an assistant runs -----

/// How an assistant starts this same GraderCraft from any folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program(PathBuf);

impl Program {
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    /// The program running now.
    pub fn this() -> Self {
        Self(std::env::current_exe().unwrap_or_else(|_| "gradercraft".into()))
    }

    /// As it is typed in a terminal.
    pub fn shell(&self) -> String {
        quoted(&self.0.to_string_lossy())
    }

    /// How to give an app that speaks MCP the tools for this folder, in words
    /// a teacher can follow.
    pub fn mcp_setup(&self, folder: &Path) -> String {
        let name = format!(
            "gradercraft-{}",
            folder.file_name().unwrap_or_default().to_string_lossy()
        );
        let folder = folder.to_string_lossy();
        let command = self.0.to_string_lossy();
        let args = ["agent", "mcp", "--folder", &folder];
        let config = json!({ "mcpServers": { &name: { "command": command, "args": args } } });
        let typed = format!("{} agent mcp --folder {}", self.shell(), quoted(&folder));
        format!(
            "Claude Desktop: Settings → Developer → Edit Config, and add this to \
             claude_desktop_config.json:\n\n{}\nClaude Code:  claude mcp add {name} -- {typed}\n\n\
             Other MCP apps (ChatGPT, Cursor, …): add a local (stdio) server with this command:\n  \
             {typed}\n\nThrough MCP the assistant has no file access: it can only use the grading \
             tools for this copy.",
            pretty(&config)
        )
    }
}

/// One argument of a command line.
fn quoted(text: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+:@%".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        text.to_string()
    } else if cfg!(windows) {
        format!("\"{text}\"")
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

// ----- Small things both kinds of folder need -----

/// Refuse a key that names a student of the class.
fn names_nobody(class: &Class, key: &str) -> Done<()> {
    if Scrubber::new(&class.everyone).scrub(key, &[]) == key {
        return Ok(());
    }
    refuse(
        "The answer key contains a student's name or ID, so it was not given to the assistant. \
         Take it out of the key first.",
    )
}

/// A title as part of a folder name.
fn slug(text: &str) -> String {
    let words: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let slug = words.split_whitespace().collect::<Vec<_>>().join("-");
    let slug: String = slug.chars().take(60).collect();
    if slug.is_empty() {
        "assignment".into()
    } else {
        slug
    }
}

/// `parent/name`, or `parent/name-2`, ... when that is taken.
fn free_folder(parent: &Path, name: &str, taken: impl Fn(&str) -> bool) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => name.to_string(),
            n => format!("{name}-{n}"),
        })
        .find(|name| !taken(name) && !parent.join(name).exists())
        .map(|name| parent.join(name))
        .expect("a free name")
}

/// Make a folder whole or not at all: `fill` writes it under another name.
fn make_folder(target: &Path, fill: impl FnOnce(&Path) -> Done<()>) -> Done<()> {
    let parent = target.parent().unwrap_or(target);
    std::fs::create_dir_all(parent).map_err(not_written(parent))?;
    // Only this person can open it.
    let making = tempfile::Builder::new()
        .prefix(".making-")
        .tempdir_in(parent)
        .map_err(not_written(parent))?;
    fill(making.path())?;
    std::fs::rename(making.path(), target).map_err(not_written(target))?;
    // Moved away: nothing is left to remove.
    let _ = making.keep();
    Ok(())
}

/// Bytes in a folder; links are not followed.
fn size_of(folder: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            if kind.is_dir() {
                Some(size_of(&entry.path()))
            } else {
                entry.metadata().ok().map(|found| found.len())
            }
        })
        .sum()
}

fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let size = bytes as f64;
    if size < KB {
        format!("{bytes} bytes")
    } else if size < KB * KB {
        format!("{:.0} KB", size / KB)
    } else if size < KB * KB * KB {
        format!("{:.1} MB", size / KB / KB)
    } else {
        format!("{:.2} GB", size / KB / KB / KB)
    }
}
