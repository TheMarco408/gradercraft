//! Working with the teacher's own AI assistant (Claude, ChatGPT, Codex, ...).
//!
//! The assistant works in a folder made for it, never in the course:
//!
//! - a *copy* of an assignment ([`copies`]) holds the answers still to grade,
//!   with a code in place of each student, and the assistant reads, grades
//!   and suggests there ([`folder`], [`suggestions`]);
//! - an *answer-key folder* ([`key_folder`]) holds the key and no student
//!   work;
//! - a *new-assignment folder* ([`new_assignment`]) holds a blank assignment
//!   as a PDF, which the assistant copies into a key for a new assignment.
//!
//! Nothing it writes counts before the teacher takes it into the course.

pub mod copies;
pub mod folder;
pub mod key_folder;
pub mod new_assignment;
pub mod suggestions;

#[cfg(test)]
mod tests;

use crate::ai_work::Class;
use crate::ai_work::identities::Scrubber;
use crate::assignments::AssignmentError;
use crate::course::{Course, CourseError};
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

/// Write a file beside others in a folder that is ours to fill, replacing any
/// file already there. See [`write_within`] for how it is made safe.
fn write(path: &Path, content: impl AsRef<[u8]>) -> Done<()> {
    let root = path.parent().unwrap_or(path);
    write_within(root, path, content)
}

/// Make sure `folder`, which lies inside `root`, is a real folder that can be
/// written into without following a symbolic link: each folder between `root`
/// and it is checked with `symlink_metadata` (which looks at a link itself
/// instead of following it), and a missing one is made.
///
/// Fails when one of them is a link or a file. Callers that change the course
/// before writing here run it first, so that a refusal changes nothing.
pub(super) fn safe_folder(root: &Path, folder: &Path) -> Done<()> {
    // The folders below the root, from the top down.
    let below = folder.strip_prefix(root).unwrap_or(Path::new(""));
    let mut at = root.to_path_buf();
    std::fs::create_dir_all(root).map_err(not_written(root))?;
    for part in below.components() {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(found) if found.file_type().is_symlink() => {
                return refuse(format!(
                    "{} is a link, not a folder. GraderCraft does not write through links; \
                     remove it and try again.",
                    at.display()
                ));
            }
            Ok(found) if !found.is_dir() => {
                return refuse(format!("{} is not a folder.", at.display()));
            }
            Ok(_) => {}
            Err(_) => std::fs::create_dir(&at).map_err(not_written(&at))?,
        }
    }
    Ok(())
}

/// Write `path`, which lies inside `root`, in a way that never follows a
/// symbolic link (a file that stands for another place).
///
/// An assistant works in these folders and may replace a file or a folder in
/// them with a link to somewhere else. A plain write would follow it and change
/// a file outside the folder, so:
///
/// - each folder between `root` and the file is checked with
///   `symlink_metadata`, which looks at the link itself and does not follow it;
///   a link there is refused, and a missing folder is made;
/// - the content goes to a new file, created exclusively (it fails if the name
///   is taken, so no link can be planted under it), in the same folder, and is
///   then renamed over the target. A rename replaces the name in the folder,
///   so a link at the target is replaced by the new plain file and what it
///   pointed to is left alone. The same-folder temporary file keeps the rename
///   on one disk, and the file is whole or not there at all.
///
/// `root` itself is not checked: it is the folder the teacher chose.
fn write_within(root: &Path, path: &Path, content: impl AsRef<[u8]>) -> Done<()> {
    use std::io::Write;
    let folder = path.parent().unwrap_or(path);
    safe_folder(root, folder)?;
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    // `Builder` picks a random name and creates the file with `create_new`.
    let mut temporary = tempfile::Builder::new()
        .prefix(&format!(".{name}."))
        .tempfile_in(folder)
        .map_err(not_written(folder))?;
    temporary
        .write_all(content.as_ref())
        .map_err(not_written(path))?;
    // Persisting renames it over the target; on failure the file is removed.
    temporary
        .persist(path)
        .map(|_| ())
        .map_err(|e| not_written(path)(e.error))
}

// ----- What the folder is -----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Grading,
    AnswerKey,
    /// A PDF to copy into a new assignment.
    NewAssignment,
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
    /// For a new-assignment folder: which course it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    new_assignment: Option<new_assignment::Origin>,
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
const NEW_ASSIGNMENT_GUIDE: &str = include_str!("../../../../guides/agent-new-assignment.md");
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

pub const NEW_ASSIGNMENT_PROMPT: &str = "Read AGENTS.md in this folder and follow it exactly: copy \
     assignment.pdf into qa.md, check it, then tell me what you were unsure of.";

/// `AGENTS.md`, which Codex and most others read, and the `CLAUDE.md` that
/// points Claude Code to it.
fn write_instructions(folder: &Path, guide: &str, fill: &[(&str, &str)]) -> Done<()> {
    let text = fill.iter().fold(guide.to_string(), |text, (name, value)| {
        text.replace(&format!("{{{name}}}"), value)
    });
    write(&folder.join(INSTRUCTIONS), text)?;
    write(&folder.join("CLAUDE.md"), format!("@{INSTRUCTIONS}\n"))
}

/// The names of this computer that reach GraderCraft's local server (it
/// listens on `127.0.0.1` and `[::1]`): denied to the assistant's web tool
/// and its commands' network one by one, as a second layer under the rule
/// that denies every host. `0.0.0.0` reaches this computer on most systems
/// and `127.1` is a short way of writing `127.0.0.1`. IPv6 addresses are
/// written in brackets, the only form the sandbox's host list takes.
const LOCAL_SERVER_HOSTS: [&str; 5] = ["127.0.0.1", "localhost", "0.0.0.0", "[::1]", "127.1"];

/// The files of a server home that hold secrets or accounts: the session
/// key (`secrets.json`, which signs the owner cookie), the sign-in, AI and
/// Canvas settings, and the course list with the accounts. They are denied
/// to the assistant by exact path even when the home as a whole cannot be.
const SERVER_HOME_SECRETS: [&str; 7] = [
    crate::settings::SECRETS_FILE,
    crate::settings::SIGN_IN_FILE,
    crate::ai_setup::SETTINGS_FILE,
    crate::canvas::setup::SETTINGS_FILE,
    "registry.sqlite3",
    "registry.sqlite3-wal",
    "registry.sqlite3-shm",
];

/// The desktop app's identifier, as in its `tauri.conf.json`. The system's
/// web view keeps the app's web data (its cookies among them) in folders
/// named after it.
pub const DESKTOP_APP_ID: &str = "org.gradercraft.desktop";

/// Whether an assistant working in a folder GraderCraft prepared is fenced
/// off from the course, the server home and the local server on this
/// system. See [`is_fenced_on`].
pub fn assistant_is_fenced() -> bool {
    is_fenced_on(std::env::consts::OS)
}

/// Whether the assistant is fenced on the system named `os` (as
/// `std::env::consts::OS` names it). Claude Code's sandbox, which keeps the
/// assistant's commands away from files and the network, runs on macOS and
/// Linux but not on Windows itself. There the commands it runs can reach
/// everything the teacher's account can, so the teacher must be told and
/// must confirm first.
pub fn is_fenced_on(os: &str) -> bool {
    os != "windows"
}

/// Refuse to prepare a folder for an assistant on a system where it is not
/// fenced, unless the teacher confirmed that they know.
pub fn check_fence(fenced: bool, confirmed: bool) -> Done<()> {
    if fenced || confirmed {
        return Ok(());
    }
    refuse(UNFENCED)
}

/// What the teacher is told before an assistant's folder is made on a system
/// where the assistant is not fenced.
pub const UNFENCED: &str = "On Windows, GraderCraft cannot keep an AI assistant inside the folder \
     it prepares: the commands the assistant runs can read your other files, the course and \
     GraderCraft's own key, and reach GraderCraft on this computer. Confirm that you want to go on \
     anyway.";

/// A path as Claude Code's rules spell it. On Windows, Claude Code turns
/// paths into the form other systems use before it compares them:
/// `C:\Users\ann` becomes `/c/Users/ann` (drive letter in lower case, no
/// colon, forward slashes). The `\\?\` that Windows puts in front of a
/// resolved path is dropped. Elsewhere the path stays as it is.
///
/// Takes and gives text, not a `Path`, so the Windows form can be checked on
/// any system.
pub(crate) fn claude_path(path: &str, windows: bool) -> String {
    if !windows {
        return path.to_string();
    }
    let path = path
        .strip_prefix(r"\\?\")
        .unwrap_or(path)
        .replace('\\', "/");
    let mut chars = path.chars();
    match (chars.next(), chars.next()) {
        (Some(drive), Some(':')) if drive.is_ascii_alphabetic() => {
            let rest = &path[2..];
            format!(
                "/{}/{}",
                drive.to_ascii_lowercase(),
                rest.trim_start_matches('/')
            )
        }
        _ => path,
    }
}

/// A permission rule's absolute path for `path` (as [`claude_path`] gives
/// it): in these rules `//` starts an absolute path, as a single `/` means
/// "from the folder Claude Code was started in".
fn rule_path(path: &str) -> String {
    format!("//{}", path.trim_start_matches('/'))
}

/// `path` as it is, and resolved (links followed, `.` and `..` gone) when
/// that gives another spelling, so a rule covers both. On macOS, for
/// example, `/var/folders/...` resolves to `/private/var/folders/...`.
fn spellings(path: &Path) -> Vec<PathBuf> {
    let mut all = vec![path.to_path_buf()];
    if let Ok(resolved) = std::fs::canonicalize(path)
        && resolved != path
    {
        all.push(resolved);
    }
    all
}

/// Whether `inner` lies in `outer`, comparing resolved paths, and on macOS
/// and Windows, whose disks usually do not tell `A` from `a`, without regard
/// to case.
fn lies_in(inner: &Path, outer: &Path) -> bool {
    let resolve = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let (inner, outer) = (resolve(inner), resolve(outer));
    if cfg!(any(target_os = "macos", windows)) {
        let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
        lower(&inner).starts_with(lower(&outer))
    } else {
        inner.starts_with(outer)
    }
}

/// The folders where the desktop app's web view keeps its data on the
/// system named `os`, from the home folder (`~/`). The web view stores the
/// app's cookies there; the owner cookie is a session cookie, kept in
/// memory, but nothing in them is the assistant's business. When the app is
/// run without being installed, macOS names some of them after the program
/// (`gradercraft-desktop`) instead.
///
/// Browsers' own cookie stores are not listed: GraderCraft cannot know
/// every browser, and the owner cookie never reaches their files.
pub(crate) fn desktop_web_data(os: &str) -> Vec<String> {
    let ids = [DESKTOP_APP_ID, "gradercraft-desktop"];
    let places: &[&str] = match os {
        "macos" => &[
            "Library/WebKit",
            "Library/HTTPStorages",
            "Library/Caches",
            "Library/Application Support",
        ],
        // WebView2 keeps its data in an `EBWebView` folder under these.
        "windows" => &["AppData/Local", "AppData/Roaming"],
        _ => &[".local/share", ".cache", ".config"],
    };
    places
        .iter()
        .flat_map(|place| ids.map(|id| format!("~/{place}/{id}")))
        .collect()
}

/// What the assistant's folder settings must keep it away from.
pub(crate) struct Fence {
    /// Whole folders: the course and each server home that does not hold
    /// the assistant's own folder. Native spelling.
    pub folders: Vec<String>,
    /// Single files: the secrets of every server home, the one that holds
    /// the assistant's folder included. Native spelling.
    pub files: Vec<String>,
    /// Folders given from the home folder (`~/...`).
    pub from_home: Vec<String>,
    /// Whether Claude Code's paths are in the Windows form.
    pub windows: bool,
}

/// Claude Code's own settings for an assistant's folder, as JSON, for
/// `program` (how its one allowed command starts) and `fence`.
///
/// The assistant runs in the teacher's own account, so the server would take
/// it for the owner if it could reach the server and read the key in the
/// server folder. Its commands (`gradercraft agent ...`) need neither: they
/// work on the folder alone.
///
/// - `permissions.deny` covers Claude Code's own tools: `Read` and `Edit` of
///   the course, the server folders, their secret files and the desktop
///   app's web data; `Edit` of the folder's own `.claude/` settings; and
///   every web fetch. `WebFetch(domain:*)` refuses each fetch without
///   asking, and Claude Code also puts it on its sandbox's list of refused
///   hosts, so the commands the assistant runs reach no host at all. The
///   rules for this computer's own names stay beside it as a second layer.
/// - `sandbox` runs every command in the operating system's sandbox, which
///   cannot read the same places (`denyRead`), cannot write them or the
///   settings (`denyWrite`), cannot reach this computer's names
///   (`deniedDomains`) and cannot connect to this computer directly
///   (`allowLocalBinding` off). Claude Code refuses to start rather than run
///   commands outside it when it cannot start (`failIfUnavailable`), and
///   the assistant cannot ask to run a command outside it
///   (`allowUnsandboxedCommands` off).
/// - On Windows there is no sandbox. Both of those last two settings would
///   then stop the assistant from working at all (Claude Code would not
///   start, or would run no command), so they are left out there and the
///   teacher is warned instead (see [`check_fence`]). The permission rules
///   still apply to Claude Code's own tools.
pub(crate) fn settings_json(program_shell: &str, fence: &Fence) -> serde_json::Value {
    let claude = |path: &str| claude_path(path, fence.windows);
    let mut deny: Vec<String> = Vec::new();
    for folder in &fence.folders {
        let inside = format!("{}/**", rule_path(&claude(folder)));
        deny.push(format!("Read({inside})"));
        deny.push(format!("Edit({inside})"));
    }
    for file in &fence.files {
        let exact = rule_path(&claude(file));
        deny.push(format!("Read({exact})"));
        deny.push(format!("Edit({exact})"));
    }
    for folder in &fence.from_home {
        deny.push(format!("Read({folder}/**)"));
        deny.push(format!("Edit({folder}/**)"));
    }
    // From the folder Claude Code was started in: the assistant's own.
    deny.push("Edit(/.claude/**)".to_string());
    deny.push("WebFetch(domain:*)".to_string());
    deny.extend(LOCAL_SERVER_HOSTS.map(|host| format!("WebFetch(domain:{host})")));

    // The sandbox takes plain absolute paths, `~/` from the home folder and
    // `./` from the folder Claude Code was started in.
    let sandbox_path = |path: &String| claude(path);
    let mut fenced: Vec<String> = fence.folders.iter().map(sandbox_path).collect();
    fenced.extend(fence.files.iter().map(sandbox_path));
    fenced.extend(fence.from_home.iter().cloned());
    let mut deny_write = fenced.clone();
    deny_write.push("./.claude".to_string());

    let mut sandbox = json!({
        "enabled": true,
        "filesystem": {"denyRead": fenced, "denyWrite": deny_write},
        "network": {"deniedDomains": LOCAL_SERVER_HOSTS, "allowLocalBinding": false},
    });
    if !fence.windows {
        sandbox["failIfUnavailable"] = json!(true);
        sandbox["allowUnsandboxedCommands"] = json!(false);
    }
    json!({
        "$schema": "https://json.schemastore.org/claude-code-settings.json",
        "permissions": {
            "blockReadsOutsideWorkingDirectories": true,
            "allow": [format!("Bash({program_shell} agent *)")],
            "deny": deny,
        },
        "sandbox": sandbox,
    })
}

/// `list` without repeats, in its order.
fn unique(mut list: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    list.retain(|item| seen.insert(item.clone()));
    list
}

/// Write Claude Code's settings into the assistant's `folder` (see
/// [`settings_json`]): it is kept away from the course at `course` and the
/// server folders `program` names.
fn write_settings(folder: &Path, course: &Path, program: &Program) -> Done<()> {
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let mut folders: Vec<String> = spellings(course).iter().map(|p| text(p)).collect();
    let mut files = Vec::new();
    for home in program.server_homes() {
        // A server folder that holds the assistant's own folder cannot be
        // fenced off as a whole without fencing the assistant out of its
        // work; its secret files are fenced one by one all the same.
        let whole = !lies_in(folder, &home);
        for spelling in spellings(&home) {
            if whole {
                folders.push(text(&spelling));
            }
            files.extend(
                SERVER_HOME_SECRETS
                    .iter()
                    .map(|name| text(&spelling.join(name))),
            );
        }
    }
    let fence = Fence {
        folders: unique(folders),
        files: unique(files),
        from_home: desktop_web_data(std::env::consts::OS),
        windows: cfg!(windows),
    };
    let settings = settings_json(&program.shell(), &fence);
    write(&folder.join(".claude/settings.json"), pretty(&settings))
}

// ----- The command an assistant runs -----

/// How an assistant starts this same GraderCraft from any folder, and which
/// server folder its settings keep it out of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    path: PathBuf,
    /// The folder of the server that made the assistant's folder, when known.
    server_home: Option<PathBuf>,
    /// Whether an assistant is fenced on this system (see
    /// [`assistant_is_fenced`]); tests set it.
    fenced: bool,
    /// Whether the teacher confirmed that they know the assistant is not
    /// fenced here (see [`check_fence`]).
    unfenced_confirmed: bool,
}

impl Program {
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            server_home: None,
            fenced: assistant_is_fenced(),
            unfenced_confirmed: false,
        }
    }

    /// The same, on a system where the assistant is (or is not) fenced, in
    /// place of what this system says.
    pub fn fenced(mut self, fenced: bool) -> Self {
        self.fenced = fenced;
        self
    }

    /// The same, with the teacher's answer to the warning that the
    /// assistant is not fenced on this system.
    pub fn unfenced_confirmed(mut self, confirmed: bool) -> Self {
        self.unfenced_confirmed = confirmed;
        self
    }

    /// Whether an assistant is fenced where this program runs.
    pub fn is_fenced(&self) -> bool {
        self.fenced
    }

    /// Refuse to make a folder for an assistant on a system where it is not
    /// fenced, unless the teacher confirmed (see [`check_fence`]).
    pub fn check_fence(&self) -> Done<()> {
        check_fence(self.fenced, self.unfenced_confirmed)
    }

    /// The program running now.
    pub fn this() -> Self {
        Self::at(std::env::current_exe().unwrap_or_else(|_| "gradercraft".into()))
    }

    /// The same, for a server whose folder is `home`: the assistant's
    /// settings keep it out of that folder too.
    pub fn serving(mut self, home: impl Into<PathBuf>) -> Self {
        self.server_home = Some(home.into());
        self
    }

    /// The server folders an assistant must not read: the usual one (see
    /// `crate::home::resolve_data_home`) and the running server's, when it
    /// is another.
    fn server_homes(&self) -> Vec<PathBuf> {
        let mut homes = vec![crate::home::resolve_data_home()];
        if let Some(home) = &self.server_home
            && !homes.contains(home)
        {
            homes.push(home.clone());
        }
        homes
    }

    /// As it is typed in a terminal.
    pub fn shell(&self) -> String {
        quoted(&self.path.to_string_lossy())
    }

    /// How to give an app that speaks MCP the tools for this folder, in words
    /// a teacher can follow.
    pub fn mcp_setup(&self, folder: &Path) -> String {
        let name = format!(
            "gradercraft-{}",
            folder.file_name().unwrap_or_default().to_string_lossy()
        );
        let folder = folder.to_string_lossy();
        let command = self.path.to_string_lossy();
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

// ----- Small things several kinds of folder need -----

/// The name of the course's own folder, which the folders made beside it
/// start with.
fn course_name(course: &Course) -> String {
    let name = course.root().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The folders beside the course whose name contains `word` and whose marker
/// `ours` accepts, last changed first. A link to a folder is never one: what
/// is listed here may be deleted.
fn made_beside(
    course: &Course,
    word: &str,
    ours: impl Fn(&Marker) -> bool,
) -> Vec<(PathBuf, Marker)> {
    let Some(Ok(entries)) = course.root().parent().map(std::fs::read_dir) else {
        return Vec::new();
    };
    let mut found: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().contains(word))
        // The entry's own type: a link is not a folder.
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let marker = Marker::read(&entry.path()).filter(|marker| ours(marker))?;
            let changed = entry.metadata().ok()?.modified().ok();
            Some((changed, entry.path(), marker))
        })
        .collect();
    found.sort_by(|a, b| (&b.0, &b.1).cmp(&(&a.0, &a.1)));
    found
        .into_iter()
        .map(|(_, path, marker)| (path, marker))
        .collect()
}

/// Read the file `relative` of an assistant's folder `root`, at most `limit`
/// bytes, without following a link: an assistant could otherwise have
/// GraderCraft read a file from anywhere on the computer.
///
/// Returns `None` when there is no such file, and fails when it, or a folder
/// on the way, is a link, when it is not an ordinary file, or when it is too
/// large.
fn read_plain(root: &Path, relative: &Path, limit: usize) -> Done<Option<Vec<u8>>> {
    let shown = relative.display();
    let mut at = root.to_path_buf();
    for part in relative.components() {
        // Only plain names: no `..` and no start of another path.
        if !matches!(part, std::path::Component::Normal(_)) {
            return refuse(format!("{shown} is outside this folder."));
        }
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(found) if found.file_type().is_symlink() => {
                return refuse(format!(
                    "{shown} is a link, which GraderCraft does not follow."
                ));
            }
            Ok(_) => {}
            Err(_) => return Ok(None),
        }
    }
    let unreadable =
        |e: std::io::Error| AssistantError::Refused(format!("{shown} could not be read: {e}"));
    let found = std::fs::metadata(&at).map_err(unreadable)?;
    if !found.is_file() {
        return refuse(format!("{shown} is not a file."));
    }
    // Checked before reading, so a huge file is never loaded.
    if found.len() > limit as u64 {
        return refuse(format!(
            "{shown} is too large: at most {}.",
            format_size(limit as u64)
        ));
    }
    std::fs::read(&at).map(Some).map_err(unreadable)
}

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
