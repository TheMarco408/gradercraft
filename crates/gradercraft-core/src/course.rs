//! A course's own database: `<course folder>/.gradercraft/workspace.sqlite3`.
//!
//! It holds the course's assignments, roster, grades and history, and keeps
//! them readable from release to release: `PRAGMA user_version` names the
//! layout, and [`Course::open`] upgrades an older one step by step. A course
//! written by a newer GraderCraft is refused, never changed.
//!
//! Before an upgrade changes anything, the database is copied to
//! `.gradercraft/backups/`, so an upgrade that turns out badly loses nothing.
//! No copy, no upgrade.

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where a course keeps its database, relative to the course folder.
pub const DATABASE: &str = ".gradercraft/workspace.sqlite3";

/// Where a course keeps the copies of its database from before each layout
/// upgrade, inside its `.gradercraft` folder. GraderCraft never reads, changes
/// or removes them. They go along when a course is moved and go with it when
/// it is deleted; a course copy (`course_copy`) leaves them out.
pub const BACKUPS: &str = "backups";

/// How a copy that is still being written ends its name.
const UNFINISHED: &str = ".part";

/// The layout this build writes. Older layouts from [`FIRST_UPGRADABLE`]
/// on are upgraded; anything else is refused.
pub const VERSION: i64 = FIRST_UPGRADABLE + MIGRATIONS.len() as i64;

/// The oldest layout that can still be opened. Earlier ones are from before
/// GraderCraft had formats of its own.
const FIRST_UPGRADABLE: i64 = 21;

/// Overrides who a new course says created it (otherwise the computer
/// account's name).
pub const ACTOR_ENV: &str = "GRADERCRAFT_GRADER";

const OUTLINES: &str = "CREATE TABLE IF NOT EXISTS outlines (
    assignment_id TEXT NOT NULL REFERENCES assignments(id), version TEXT NOT NULL,
    template TEXT NOT NULL, regions TEXT NOT NULL, PRIMARY KEY (assignment_id, version)
)";
const STUDENTS: &str = "CREATE TABLE IF NOT EXISTS students (
    id TEXT PRIMARY KEY, sid TEXT NOT NULL UNIQUE, first_name TEXT NOT NULL,
    last_name TEXT NOT NULL, email TEXT UNIQUE, revision INTEGER NOT NULL
)";
const RECUTS: &str = "CREATE TABLE IF NOT EXISTS recuts (
    assignment_id TEXT NOT NULL, submission_id INTEGER NOT NULL,
    questions TEXT NOT NULL, identity INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'failed', 'done')),
    error TEXT CHECK ((status = 'failed') = (error IS NOT NULL)),
    PRIMARY KEY (assignment_id, submission_id),
    FOREIGN KEY (assignment_id, submission_id) REFERENCES submissions(assignment_id, id)
)";
const STAFF: &str = "CREATE TABLE staff (
    email TEXT PRIMARY KEY, role TEXT NOT NULL CHECK (role IN ('instructor', 'grader'))
)";
// Sharing a course with other accounts on the same computer: which accounts
// are instructors, the group allowed to join, and the changes a grader asked
// for to a grade someone else gave.
const ACCOUNTS: &str = "CREATE TABLE IF NOT EXISTS accounts (
    login TEXT PRIMARY KEY, role TEXT NOT NULL CHECK (role IN ('instructor', 'grader')),
    may_change_others INTEGER NOT NULL DEFAULT 0
)";
const SHARING: &str = "CREATE TABLE IF NOT EXISTS sharing (
    id INTEGER PRIMARY KEY CHECK (id = 1), group_name TEXT NOT NULL
)";
const CHANGE_REQUESTS: &str = "CREATE TABLE IF NOT EXISTS change_requests (
    id INTEGER PRIMARY KEY AUTOINCREMENT, assignment_id TEXT NOT NULL,
    submission_id INTEGER NOT NULL, question_id TEXT NOT NULL,
    requested_by TEXT NOT NULL, graded_by TEXT NOT NULL, edit TEXT NOT NULL,
    created TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'dismissed')),
    decided_by TEXT, decided TEXT
)";
// Another student a grader suggests for a paper that has one, waiting for an
// instructor. `seen_name` and `seen_id` are the student the paper had then.
const STUDENT_SUGGESTIONS: &str = "CREATE TABLE IF NOT EXISTS student_suggestions (
    id INTEGER PRIMARY KEY AUTOINCREMENT, assignment_id TEXT NOT NULL,
    submission_id INTEGER NOT NULL, seen_name TEXT NOT NULL, seen_id TEXT NOT NULL,
    student_name TEXT NOT NULL, student_id TEXT NOT NULL, reason TEXT NOT NULL,
    suggested_by TEXT NOT NULL, created TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'dismissed')),
    decided_by TEXT, decided TEXT
)";
// Assignment styles belong to the course: each is the style's JSON and its
// one-page PDF, an asset. An assignment remembers the style its template was
// last generated with.
const STYLES: &str = "CREATE TABLE IF NOT EXISTS styles (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, style TEXT NOT NULL, source TEXT NOT NULL
)";
const ASSIGNMENT_STYLES: &str = "CREATE TABLE IF NOT EXISTS assignment_styles (
    assignment_id TEXT PRIMARY KEY REFERENCES assignments(id),
    style_id TEXT NOT NULL REFERENCES styles(id)
)";
// Course-wide choices, one row each.
const SETTINGS: &str = "CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY, value TEXT NOT NULL
)";
// Whether a version's answer areas were found and checked.
const AREA_CHECKS: &str = "CREATE TABLE IF NOT EXISTS area_checks (
    assignment_id TEXT NOT NULL REFERENCES assignments(id),
    version TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('finding', 'failed', 'unchecked', 'checked', 'skipped')),
    reasons TEXT NOT NULL, error TEXT,
    PRIMARY KEY (assignment_id, version)
)";
// Per assignment, as JSON: how its scans split.
const ASSIGNMENT_SCAN: &str = "CREATE TABLE IF NOT EXISTS assignment_scan (
    assignment_id TEXT PRIMARY KEY REFERENCES assignments(id), settings TEXT NOT NULL
)";
// Who grades which question of an assignment. A question without
// a row is unassigned; `grader` is a staff email.
const QUESTION_ASSIGNMENTS: &str = "CREATE TABLE IF NOT EXISTS question_assignments (
    assignment_id TEXT NOT NULL REFERENCES assignments(id),
    question_id TEXT NOT NULL, grader TEXT NOT NULL,
    PRIMARY KEY (assignment_id, question_id)
)";
// A student's request to regrade one answer, recorded by staff.
const REGRADE_REQUESTS: &str = "CREATE TABLE IF NOT EXISTS regrade_requests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    assignment_id TEXT NOT NULL REFERENCES assignments(id),
    submission_id INTEGER NOT NULL, question_id TEXT NOT NULL,
    reason TEXT NOT NULL, recorded_by TEXT, recorded_at TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved', 'denied')),
    reply TEXT NOT NULL DEFAULT '', closed_by TEXT, closed_at TEXT
)";
// What was sent to Canvas, per student and Canvas assignment.
const CANVAS_POSTS: &str = "CREATE TABLE IF NOT EXISTS canvas_posts (
    assignment_id TEXT NOT NULL REFERENCES assignments(id),
    student_id TEXT NOT NULL, canvas_host TEXT NOT NULL,
    canvas_course INTEGER NOT NULL, canvas_assignment INTEGER NOT NULL,
    grade TEXT NOT NULL, comment_hash TEXT NOT NULL,
    feedback_attached INTEGER NOT NULL, posted_at TEXT NOT NULL,
    PRIMARY KEY (assignment_id, student_id, canvas_host, canvas_course, canvas_assignment)
)";
// A submission taken off the assignment, kept whole so Undo can put it back
// with its grades.
const REMOVED_SUBMISSIONS: &str = "CREATE TABLE IF NOT EXISTS removed_submissions (
    assignment_id TEXT NOT NULL REFERENCES assignments(id),
    submission_id INTEGER NOT NULL, source_key TEXT NOT NULL,
    snapshot TEXT NOT NULL, scan TEXT, removed_by TEXT, removed_at TEXT NOT NULL,
    PRIMARY KEY (assignment_id, submission_id)
)";

/// The upgrade steps: entry `i` takes layout `FIRST_UPGRADABLE + i` to the
/// next one. Never change a step once released; add a new one.
const MIGRATIONS: &[&[&str]] = &[
    // 22: graders suggest whose paper it is.
    &[STUDENT_SUGGESTIONS],
    // 23: a paper can be marked as turned in late. The column goes last, as
    // in [`SCHEMA`], and every paper already there starts as not late.
    &["ALTER TABLE submissions ADD COLUMN late INTEGER NOT NULL DEFAULT 0"],
];

/// A new course's tables, in the current layout.
const SCHEMA: &[&str] = &[
    "CREATE TABLE workspace (
    id TEXT PRIMARY KEY, actor TEXT NOT NULL,
    number TEXT, name TEXT, term TEXT, year INTEGER
)",
    "CREATE TABLE assignments (id TEXT PRIMARY KEY, title TEXT NOT NULL, source TEXT NOT NULL)",
    "CREATE TABLE assignment_inputs (
    id TEXT PRIMARY KEY, folder TEXT NOT NULL UNIQUE, scan TEXT NOT NULL,
    output TEXT NOT NULL, submissions TEXT, qa TEXT, roster TEXT, blank_template TEXT,
    pages_per_submission INTEGER, input_state TEXT NOT NULL
)",
    "CREATE TABLE submission_sequence (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE submissions (
    assignment_id TEXT NOT NULL REFERENCES assignments(id),
    id INTEGER NOT NULL, original TEXT NOT NULL, version TEXT,
    source_key TEXT NOT NULL, late INTEGER NOT NULL DEFAULT 0,
    UNIQUE (assignment_id, source_key),
    PRIMARY KEY (assignment_id, id)
)",
    "CREATE TABLE answers (
    assignment_id TEXT NOT NULL, submission_id INTEGER NOT NULL,
    question_id TEXT NOT NULL, value TEXT NOT NULL,
    PRIMARY KEY (assignment_id, submission_id, question_id),
    FOREIGN KEY (assignment_id, submission_id) REFERENCES submissions(assignment_id, id)
)",
    "CREATE TABLE receipts (
    request_id TEXT PRIMARY KEY, actor TEXT NOT NULL, command TEXT NOT NULL, result TEXT NOT NULL
)",
    "CREATE TABLE history (
    id INTEGER PRIMARY KEY, assignment_id TEXT NOT NULL, submission_id INTEGER NOT NULL,
    question_id TEXT NOT NULL, actor TEXT NOT NULL, timestamp TEXT NOT NULL,
    before TEXT NOT NULL, after TEXT NOT NULL
)",
    "CREATE TABLE events (
    cursor INTEGER PRIMARY KEY AUTOINCREMENT, assignment_id TEXT NOT NULL, submission_id INTEGER NOT NULL,
    question_id TEXT NOT NULL, revision TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'grade'
)",
    "CREATE TABLE feedback_jobs (
    assignment_id TEXT NOT NULL, submission_id INTEGER NOT NULL,
    generation INTEGER NOT NULL, status TEXT NOT NULL, error TEXT NOT NULL DEFAULT '', artifact TEXT,
    not_before REAL NOT NULL DEFAULT 0,
    PRIMARY KEY (assignment_id, submission_id),
    FOREIGN KEY (assignment_id, submission_id) REFERENCES submissions(assignment_id, id)
)",
    STAFF,
    OUTLINES,
    STUDENTS,
    RECUTS,
    ACCOUNTS,
    SHARING,
    CHANGE_REQUESTS,
    STUDENT_SUGGESTIONS,
    STYLES,
    ASSIGNMENT_STYLES,
    SETTINGS,
    AREA_CHECKS,
    ASSIGNMENT_SCAN,
    QUESTION_ASSIGNMENTS,
    REGRADE_REQUESTS,
    CANVAS_POSTS,
    REMOVED_SUBMISSIONS,
];

/// The longest course number taken from a folder name.
const FOLDER_NUMBER_LIMIT: usize = 120;

#[derive(Debug, thiserror::Error)]
pub enum CourseError {
    #[error("No workspace database in this directory.")]
    NotACourse,
    #[error("This workspace needs a compatible version of GraderCraft.")]
    Incompatible,
    #[error("This workspace needs an upgrade before this version of GraderCraft can read it.")]
    NeedsUpgrade,
    #[error("A course already exists in {0}.")]
    Exists(PathBuf),
    #[error("could not use the course folder {0}: {1}")]
    Folder(PathBuf, std::io::Error),
    #[error("This course's data could not be read: {0}")]
    Corrupt(String),
    #[error(
        "This course needs an upgrade, and the safety copy made first could not be saved ({0}). \
         Nothing was changed. Check that the course's drive has free space and can be written \
         to, then open the course again."
    )]
    NotBackedUp(String),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
}

/// What identifies a course: its number, and optionally name, term and year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CourseDetails {
    pub number: String,
    pub name: Option<String>,
    pub term: Option<String>,
    pub year: Option<i64>,
}

/// The terms a course can be in.
pub const TERMS: [&str; 4] = ["winter", "spring", "summer", "fall"];

/// The longest course number or name.
pub const DETAIL_LIMIT: usize = 120;

impl CourseDetails {
    /// How the course is named in lists and folder names, for example
    /// `CS 146 Fall 2026`.
    pub fn label(&self) -> String {
        let term = self.term.as_deref().map(title_case);
        let year = self.year.map(|y| y.to_string());
        [Some(self.number.clone()), term, year]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A folder name for this course: its label in lower case, letters and
    /// digits only, never a name Windows reserves.
    pub fn folder_name(&self) -> String {
        let mut slug = String::new();
        for c in self.label().to_lowercase().chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                slug.push(c);
            } else if !slug.ends_with('-') {
                slug.push('-');
            }
        }
        let slug = slug.trim_matches('-').to_string();
        let reserved = matches!(slug.as_str(), "con" | "prn" | "aux" | "nul")
            || (slug.len() == 4
                && (slug.starts_with("com") || slug.starts_with("lpt"))
                && matches!(slug.as_bytes()[3], b'1'..=b'9'));
        if slug.is_empty() || reserved {
            "course".to_string()
        } else {
            slug
        }
    }
}

fn title_case(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect()
    })
}

/// One field of a form that was not accepted, in the shape the web app
/// shows next to the field (the contract's `ValidationError`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldProblem {
    /// The field's name; empty when the form as a whole was refused.
    pub field: String,
    pub message: String,
    /// A short machine-readable kind, for example `string_too_long`.
    pub kind: String,
}

impl FieldProblem {
    fn new(field: &str, kind: &str, message: impl Into<String>) -> Self {
        Self {
            field: field.to_string(),
            message: message.into(),
            kind: kind.to_string(),
        }
    }
}

/// The course form (`NewCourse` with `folder`, else `CourseForm`): number
/// and name required, term and year optional. Text is trimmed. Returns the
/// details and the chosen folder, if any.
pub fn course_form(
    body: &serde_json::Value,
    with_folder: bool,
) -> Result<(CourseDetails, Option<String>), Vec<FieldProblem>> {
    use serde_json::Value;
    let Some(fields) = body.as_object() else {
        return Err(vec![FieldProblem::new(
            "",
            "model_attributes_type",
            "Input should be a valid dictionary or object to extract fields from",
        )]);
    };
    let mut problems = Vec::new();
    for key in fields.keys() {
        let known = matches!(key.as_str(), "number" | "name" | "term" | "year")
            || (with_folder && key == "folder");
        if !known {
            problems.push(FieldProblem::new(
                key,
                "extra_forbidden",
                "Extra inputs are not permitted",
            ));
        }
    }
    let mut text = |field: &str| -> Option<String> {
        match fields.get(field) {
            None => {
                problems.push(FieldProblem::new(field, "missing", "Field required"));
                None
            }
            Some(Value::String(value)) => {
                let value = value.trim();
                if value.is_empty() {
                    problems.push(FieldProblem::new(
                        field,
                        "string_too_short",
                        "String should have at least 1 character",
                    ));
                    None
                } else if value.chars().count() > DETAIL_LIMIT {
                    problems.push(FieldProblem::new(
                        field,
                        "string_too_long",
                        format!("String should have at most {DETAIL_LIMIT} characters"),
                    ));
                    None
                } else {
                    Some(value.to_string())
                }
            }
            Some(_) => {
                problems.push(FieldProblem::new(
                    field,
                    "string_type",
                    "Input should be a valid string",
                ));
                None
            }
        }
    };
    let number = text("number");
    let name = text("name");
    let term = match fields.get("term") {
        None | Some(Value::Null) => None,
        Some(Value::String(term)) if TERMS.contains(&term.as_str()) => Some(term.clone()),
        Some(_) => {
            problems.push(FieldProblem::new(
                "term",
                "literal_error",
                "Input should be 'winter', 'spring', 'summer' or 'fall'",
            ));
            None
        }
    };
    let year = match fields.get("year") {
        None | Some(Value::Null) => None,
        Some(Value::Number(year)) => match year.as_i64() {
            Some(year) if year < 2000 => {
                problems.push(FieldProblem::new(
                    "year",
                    "greater_than_equal",
                    "Input should be greater than or equal to 2000",
                ));
                None
            }
            Some(year) if year > 2100 => {
                problems.push(FieldProblem::new(
                    "year",
                    "less_than_equal",
                    "Input should be less than or equal to 2100",
                ));
                None
            }
            Some(year) => Some(year),
            None => {
                problems.push(FieldProblem::new(
                    "year",
                    "int_type",
                    "Input should be a valid integer",
                ));
                None
            }
        },
        Some(_) => {
            problems.push(FieldProblem::new(
                "year",
                "int_type",
                "Input should be a valid integer",
            ));
            None
        }
    };
    let folder = match fields.get("folder") {
        Some(Value::String(folder)) if with_folder => Some(folder.clone()),
        None | Some(Value::Null) => None,
        Some(_) if with_folder => {
            problems.push(FieldProblem::new(
                "folder",
                "string_type",
                "Input should be a valid string",
            ));
            None
        }
        Some(_) => None,
    };
    match (number, problems.is_empty()) {
        (Some(number), true) => Ok((
            CourseDetails {
                number,
                name,
                term,
                year,
            },
            folder,
        )),
        _ => Err(problems),
    }
}

/// A course's identity and where its change feed stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CourseInfo {
    pub id: String,
    pub course: CourseDetails,
    /// Who created the course.
    pub actor: String,
    /// The newest change's position in the change feed, 0 when none.
    pub event_cursor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assignment {
    pub id: String,
    pub title: String,
}

/// One student's paper in an assignment, as the grading lists show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Submission {
    pub student_name: String,
    pub student_id: String,
    pub id: i64,
    pub version: Option<String>,
    pub name_image_url: Option<String>,
    pub id_image_url: Option<String>,
    /// Set when the name was filled in from the roster and no grader has
    /// confirmed it.
    pub match_percent: Option<f64>,
    /// The name or ID was read from the page by the machine: to be checked.
    pub read_from_page: bool,
    pub candidates: Vec<IdentityCandidate>,
    /// Points per question; `None` while ungraded.
    pub question_scores: BTreeMap<String, Option<f64>>,
    /// Questions whose grade needs a check after a page moved.
    pub pages_changed: Vec<String>,
    /// Questions whose typed score needs a check: the key's points changed.
    pub key_changed: Vec<String>,
    /// Questions with an open regrade request.
    pub regrades_open: Vec<String>,
    /// The student wrote on their own paper: `unchecked` while only
    /// GraderCraft says so, `checked` once a person did.
    pub own_paper: Option<OwnPaper>,
    /// It was turned in late. This is only a label: it never changes a score.
    pub late: bool,
}

/// How sure it is that a paper is the student's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OwnPaper {
    Unchecked,
    Checked,
}

/// A roster student the paper's name or ID could belong to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityCandidate {
    pub student_id: String,
    pub name: String,
}

/// A student on the course roster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Student {
    pub id: String,
    pub sid: String,
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub revision: i64,
}

/// An open course folder.
#[derive(Debug, Clone)]
pub struct Course {
    root: PathBuf,
    database: PathBuf,
}

impl Course {
    /// Open the course in `root`, upgrading an older layout. Never creates
    /// one.
    pub fn open(root: &Path) -> Result<Self, CourseError> {
        Self::open_with(root, true)
    }

    /// Open the course in `root`; with `upgrade` false an older layout is
    /// refused with [`CourseError::NeedsUpgrade`] and left as it is.
    pub fn open_with(root: &Path, upgrade: bool) -> Result<Self, CourseError> {
        let root = resolve(root);
        let course = Self {
            database: root.join(DATABASE),
            root,
        };
        if !course.database.is_file() {
            return Err(CourseError::NotACourse);
        }
        let version = course.read(user_version)?;
        if version == VERSION {
            return Ok(course);
        }
        if !(FIRST_UPGRADABLE..VERSION).contains(&version) {
            return Err(CourseError::Incompatible);
        }
        if !upgrade {
            return Err(CourseError::NeedsUpgrade);
        }
        course.upgrade(MIGRATIONS)?;
        Ok(course)
    }

    /// Copy the database, then run the `steps` it has not had yet.
    ///
    /// Both happen while this process alone may write: of two programs that
    /// open an old course at once, the second waits, then finds nothing left
    /// to do and makes no copy. Nothing can be written between the copy and
    /// the upgrade either, so the copy misses nothing.
    fn upgrade(&self, steps: &[&[&str]]) -> Result<(), CourseError> {
        let mut made = None;
        let done = self.write(|db| {
            let version = user_version(db)?;
            if version < FIRST_UPGRADABLE + steps.len() as i64 {
                made = Some(self.back_up(version)?);
            }
            run_steps(db, steps)
        });
        if done.is_err()
            && let Some(copy) = made
        {
            // Everything was undone, so the course still is what was copied.
            // Without this, each failed try would leave another copy.
            let _ = std::fs::remove_file(copy);
        }
        done
    }

    /// Save the database, in layout `version`, in the [`BACKUPS`] folder and
    /// return the copy. Called while nobody else can write to the course.
    ///
    /// SQLite makes the copy (`VACUUM INTO`), so it is one whole file, with
    /// the changes that are still in the write-ahead log (the `-wal` file
    /// beside the database). It gets its name only once it is complete and
    /// checked, and that name is always a new one: an earlier copy of the
    /// same layout is kept.
    fn back_up(&self, version: i64) -> Result<PathBuf, CourseError> {
        let failed = |e: &dyn std::fmt::Display| CourseError::NotBackedUp(e.to_string());
        let folder = self.database.with_file_name(BACKUPS);
        std::fs::create_dir_all(&folder).map_err(|e| failed(&e))?;
        // What a crash left half written. Nobody else is writing one now.
        for entry in std::fs::read_dir(&folder)
            .map_err(|e| failed(&e))?
            .flatten()
        {
            if entry.file_name().to_string_lossy().ends_with(UNFINISHED) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let unfinished = folder.join(format!("{}{UNFINISHED}", uuid::Uuid::new_v4().simple()));
        let copied = copy_database(&self.database, &unfinished, version).and_then(|day| {
            // `workspace-layout-22-2026-12-25.sqlite3`, then `...-2.sqlite3`.
            let name = |count: u32| match count {
                1 => format!("workspace-layout-{version}-{day}.sqlite3"),
                _ => format!("workspace-layout-{version}-{day}-{count}.sqlite3"),
            };
            let target = (1..)
                .map(|count| folder.join(name(count)))
                .find(|path| path.symlink_metadata().is_err())
                .expect("a free name");
            std::fs::rename(&unfinished, &target).map_err(|e| failed(&e))?;
            // The rename itself must be on the drive too before the upgrade.
            #[cfg(unix)]
            std::fs::File::open(&folder)
                .and_then(|folder| folder.sync_all())
                .map_err(|e| failed(&e))?;
            Ok(target)
        });
        if copied.is_err() {
            let _ = std::fs::remove_file(&unfinished);
        }
        copied
    }

    /// Create a course in `root`. Refuses a folder that already has one, so
    /// creating never resets existing grades.
    pub fn create(root: &Path, actor: Option<&str>) -> Result<Self, CourseError> {
        let root = resolve(root);
        let database = root.join(DATABASE);
        let folder = database.parent().unwrap_or(&root).to_path_buf();
        std::fs::create_dir_all(&folder).map_err(|e| CourseError::Folder(folder.clone(), e))?;
        // Exclusive creation: two creators cannot both succeed.
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&database)
        {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(CourseError::Exists(root));
            }
            Err(e) => return Err(CourseError::Folder(folder, e)),
        }
        let filled = make_private_file(&database)
            .map_err(|e| CourseError::Folder(folder, e))
            .and_then(|()| fill_new(&database, actor));
        if let Err(e) = filled {
            let _ = std::fs::remove_file(&database);
            return Err(e);
        }
        Self::open(&root)
    }

    /// The folder [`Course::open`] would use for `root`: `~` expanded and
    /// links followed, so two spellings of one folder compare equal.
    pub fn resolved_root(root: &Path) -> PathBuf {
        resolve(root)
    }

    /// The course folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The course database file.
    pub fn database(&self) -> &Path {
        &self.database
    }

    /// Run `f` in a read transaction: it sees one consistent state.
    pub fn read<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, CourseError>,
    ) -> Result<T, CourseError> {
        self.transaction(TransactionBehavior::Deferred, f)
    }

    /// Run `f` in a write transaction, taken at once so two writers never
    /// deadlock; it commits only if `f` succeeds.
    pub fn write<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, CourseError>,
    ) -> Result<T, CourseError> {
        self.transaction(TransactionBehavior::Immediate, f)
    }

    /// Like [`Course::write`], for work with its own error type: any error,
    /// a refusal included, undoes everything `f` wrote and is handed back.
    pub fn write_or_undo<T, E: From<CourseError>>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut refusal = None;
        let done = self.write(|db| {
            f(db).map_err(|e| {
                refusal = Some(e);
                // Only makes the transaction roll back; `refusal` is returned.
                CourseError::Corrupt(String::new())
            })
        });
        match refusal {
            Some(e) => Err(e),
            None => Ok(done?),
        }
    }

    fn transaction<T>(
        &self,
        behavior: TransactionBehavior,
        f: impl FnOnce(&Connection) -> Result<T, CourseError>,
    ) -> Result<T, CourseError> {
        let mut db = Connection::open(&self.database)?;
        db.busy_timeout(Duration::from_secs(10))?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        let tx = db.transaction_with_behavior(behavior)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// The course's identity. A course without a number is called by its
    /// folder's name.
    pub fn info(&self) -> Result<CourseInfo, CourseError> {
        self.read(|db| {
            let (id, actor, number, name, term, year) = db.query_row(
                "SELECT id, actor, number, name, term, year FROM workspace",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                    ))
                },
            )?;
            let event_cursor =
                db.query_row("SELECT coalesce(max(cursor), 0) FROM events", [], |row| {
                    row.get(0)
                })?;
            let course = match number.filter(|n| !n.is_empty()) {
                Some(number) => CourseDetails {
                    number,
                    name,
                    term,
                    year,
                },
                None => CourseDetails {
                    number: self.folder_number(),
                    name: None,
                    term: None,
                    year: None,
                },
            };
            Ok(CourseInfo {
                id,
                course,
                actor,
                event_cursor,
            })
        })
    }

    /// Set the course's details; with `replace` false only when it has none
    /// yet.
    pub fn set_details(&self, details: &CourseDetails, replace: bool) -> Result<(), CourseError> {
        let sql = if replace {
            "UPDATE workspace SET number=?1, name=?2, term=?3, year=?4"
        } else {
            "UPDATE workspace SET number=?1, name=?2, term=?3, year=?4 WHERE number IS NULL"
        };
        self.write(|db| {
            db.execute(
                sql,
                rusqlite::params![details.number, details.name, details.term, details.year],
            )?;
            Ok(())
        })
    }

    /// The assignments, oldest first.
    pub fn assignments(&self) -> Result<Vec<Assignment>, CourseError> {
        self.read(|db| {
            let mut statement = db.prepare("SELECT id, title FROM assignments ORDER BY rowid")?;
            let rows = statement.query_map([], |row| {
                Ok(Assignment {
                    id: row.get(0)?,
                    title: row.get(1)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// The roster, by last name (first name when there is none), then first
    /// name, ignoring case, then student ID.
    pub fn students(&self) -> Result<Vec<Student>, CourseError> {
        self.read(|db| {
            let mut statement = db.prepare(
                "SELECT id, sid, first_name, last_name, email, revision FROM students
                 ORDER BY CASE last_name WHEN '' THEN first_name ELSE last_name END COLLATE NOCASE,
                 first_name COLLATE NOCASE, sid",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(Student {
                    id: row.get(0)?,
                    sid: row.get(1)?,
                    first_name: row.get(2)?,
                    last_name: row.get(3)?,
                    email: row.get(4)?,
                    revision: row.get(5)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// An assignment's papers in the order they were added, with each
    /// question's points and what needs a check.
    pub fn submissions(&self, assignment_id: &str) -> Result<Vec<Submission>, CourseError> {
        self.read(|db| {
            let mut regrades: BTreeMap<i64, Vec<String>> = BTreeMap::new();
            let mut statement = db.prepare(
                "SELECT submission_id, question_id FROM regrade_requests
                 WHERE assignment_id=?1 AND status='open' ORDER BY id",
            )?;
            for row in statement.query_map([assignment_id], |row| Ok((row.get(0)?, row.get(1)?)))? {
                let (submission, question): (i64, String) = row?;
                regrades.entry(submission).or_default().push(question);
            }
            let mut scores: BTreeMap<i64, BTreeMap<String, Option<f64>>> = BTreeMap::new();
            let mut changed: BTreeMap<i64, Vec<String>> = BTreeMap::new();
            let mut key_changed: BTreeMap<i64, Vec<String>> = BTreeMap::new();
            let mut statement = db.prepare(
                "SELECT submission_id, question_id, json_extract(value, '$.points_awarded'),
                 coalesce(json_extract(value, '$.page_changed'), 0),
                 coalesce(json_extract(value, '$.key_changed'), 0)
                 FROM answers WHERE assignment_id=?1 ORDER BY rowid",
            )?;
            let rows = statement.query_map([assignment_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<f64>>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, bool>(4)?,
                ))
            })?;
            for row in rows {
                let (submission, question, points, page_changed, key) = row?;
                if page_changed {
                    changed
                        .entry(submission)
                        .or_default()
                        .push(question.clone());
                }
                if key {
                    key_changed
                        .entry(submission)
                        .or_default()
                        .push(question.clone());
                }
                scores
                    .entry(submission)
                    .or_default()
                    .insert(question, points);
            }
            let mut statement = db.prepare(
                "SELECT id, version, json_extract(original, '$.student_name'),
                 json_extract(original, '$.student_id'),
                 json_extract(original, '$.name_image_path'),
                 json_extract(original, '$.id_image_path'),
                 json_extract(original, '$.name_confidence'),
                 json_extract(original, '$.id_candidates'),
                 coalesce(json_extract(original, '$.identity_read'), 0),
                 coalesce(json_extract(original, '$.paper_boxes.own_paper'), 0),
                 coalesce(json_extract(original, '$.paper_boxes.unchecked'), 0),
                 late
                 FROM submissions WHERE assignment_id=?1 ORDER BY id",
            )?;
            let rows = statement.query_map([assignment_id], |row| {
                let id: i64 = row.get(0)?;
                let student_name: Option<String> = row.get(2)?;
                let candidates: Option<String> = row.get(7)?;
                Ok((
                    Submission {
                        id,
                        version: row.get(1)?,
                        match_percent: match &student_name {
                            Some(name) if !name.is_empty() => row.get(6)?,
                            _ => None,
                        },
                        student_name: student_name.unwrap_or_default(),
                        student_id: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        name_image_url: asset_url(row.get::<_, Option<String>>(4)?.as_deref()),
                        id_image_url: asset_url(row.get::<_, Option<String>>(5)?.as_deref()),
                        read_from_page: row.get(8)?,
                        candidates: Vec::new(),
                        question_scores: scores.remove(&id).unwrap_or_default(),
                        pages_changed: changed.remove(&id).unwrap_or_default(),
                        key_changed: key_changed.remove(&id).unwrap_or_default(),
                        regrades_open: regrades.remove(&id).unwrap_or_default(),
                        own_paper: match (row.get(9)?, row.get(10)?) {
                            (false, _) => None,
                            (true, true) => Some(OwnPaper::Unchecked),
                            (true, false) => Some(OwnPaper::Checked),
                        },
                        late: row.get(11)?,
                    },
                    candidates,
                ))
            })?;
            let mut submissions = Vec::new();
            for row in rows {
                let (mut submission, candidates) = row?;
                if let Some(candidates) = candidates {
                    submission.candidates = serde_json::from_str(&candidates)
                        .map_err(|e| CourseError::Corrupt(e.to_string()))?;
                }
                submissions.push(submission);
            }
            Ok(submissions)
        })
    }

    /// One paper's answers (its grades), in the order they were stored, as
    /// the stored JSON: the typed answer arrives with the grading routes.
    pub fn answers(
        &self,
        assignment_id: &str,
        submission_id: i64,
    ) -> Result<Vec<serde_json::Value>, CourseError> {
        self.read(|db| {
            let mut statement = db.prepare(
                "SELECT value FROM answers WHERE assignment_id=?1 AND submission_id=?2 ORDER BY rowid",
            )?;
            let rows = statement.query_map(rusqlite::params![assignment_id, submission_id], |row| {
                row.get::<_, String>(0)
            })?;
            rows.map(|value| {
                serde_json::from_str(&value?).map_err(|e| CourseError::Corrupt(e.to_string()))
            })
            .collect()
        })
    }

    fn folder_number(&self) -> String {
        self.root
            .file_name()
            .map(|name| {
                name.to_string_lossy()
                    .chars()
                    .take(FOLDER_NUMBER_LIMIT)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// The course folder holding `start` or one of its parents, if any.
pub fn discover(start: &Path) -> Option<PathBuf> {
    let start = resolve(start);
    start
        .ancestors()
        .find(|candidate| candidate.join(DATABASE).is_file())
        .map(Path::to_path_buf)
}

/// The address the web app loads a course asset from.
pub fn asset_url(relative: Option<&str>) -> Option<String> {
    let relative = relative.filter(|r| !r.is_empty())?;
    let name = Path::new(relative).file_name()?.to_string_lossy();
    let mut url = String::from("/api/assets/");
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~/".contains(&byte) {
            url.push(byte as char);
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(url)
}

/// Who is working here: [`ACTOR_ENV`], else the computer account's name.
pub fn current_actor() -> String {
    for key in [ACTOR_ENV, "USER", "USERNAME", "LOGNAME"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() {
                return value.to_string();
            }
        }
    }
    "unknown".to_string()
}

fn fill_new(database: &Path, actor: Option<&str>) -> Result<(), CourseError> {
    let mut db = Connection::open(database)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    let tx = db.transaction()?;
    for statement in SCHEMA {
        tx.execute(statement, [])?;
    }
    tx.pragma_update(None, "user_version", VERSION)?;
    let actor = actor.map_or_else(current_actor, str::to_string);
    tx.execute(
        "INSERT INTO workspace (id, actor) VALUES (?1, ?2)",
        [uuid::Uuid::new_v4().to_string(), actor],
    )?;
    tx.commit()?;
    Ok(())
}

/// Copy the database `from`, in layout `version`, to the new file `to`, and
/// check the copy. Returns today's date, for its name.
fn copy_database(from: &Path, to: &Path, version: i64) -> Result<String, CourseError> {
    let failed = |e: &dyn std::fmt::Display| CourseError::NotBackedUp(e.to_string());
    let sql = |e: rusqlite::Error| failed(&e);
    // Made first, readable by this account only: it holds grades. SQLite
    // fills a file that is empty.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .and_then(|_| make_private_file(to))
        .map_err(|e| failed(&e))?;
    // A connection of its own: a copy cannot be made inside the transaction
    // that keeps others from writing.
    let db = Connection::open(from).map_err(sql)?;
    db.busy_timeout(Duration::from_secs(10)).map_err(sql)?;
    db.execute("VACUUM INTO ?1", [to.to_string_lossy()])
        .map_err(sql)?;
    let day = db
        .query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))
        .map_err(sql)?;
    drop(db);
    let copy = Connection::open(to).map_err(sql)?;
    let sound: String = copy
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(sql)?;
    if sound != "ok" || user_version(&copy)? != version {
        return Err(failed(&"the copy is not the same as the original"));
    }
    drop(copy);
    // On the drive before the original changes, not only in memory.
    OpenOptions::new()
        .write(true)
        .open(to)
        .and_then(|file| file.sync_all())
        .map_err(|e| failed(&e))?;
    Ok(day)
}

/// Run the `steps` the course has not had yet, each with its new layout
/// number. The layout is read here, inside the write transaction, because
/// another process may have upgraded the course in the meantime.
fn run_steps(db: &Connection, steps: &[&[&str]]) -> Result<(), CourseError> {
    let done = usize::try_from(user_version(db)? - FIRST_UPGRADABLE).unwrap_or(steps.len());
    for (i, step) in steps.iter().enumerate().skip(done) {
        for statement in *step {
            db.execute(statement, [])?;
        }
        db.pragma_update(None, "user_version", FIRST_UPGRADABLE + i as i64 + 1)?;
    }
    Ok(())
}

/// The course's layout number, 0 for a database that has none.
fn user_version(db: &Connection) -> Result<i64, CourseError> {
    Ok(db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .optional()?
        .unwrap_or(0))
}

fn resolve(path: &Path) -> PathBuf {
    let path = match path.strip_prefix("~") {
        Ok(rest) => dirs::home_dir().map_or_else(|| path.to_path_buf(), |home| home.join(rest)),
        Err(_) => path.to_path_buf(),
    };
    std::fs::canonicalize(&path)
        .or_else(|_| std::path::absolute(&path))
        .unwrap_or(path)
}

#[cfg(unix)]
pub(crate) fn make_private_file(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
pub(crate) fn make_private_file(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_course() -> (tempfile::TempDir, Course) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("CS 146");
        let course = Course::create(&root, Some("teacher")).unwrap();
        (dir, course)
    }

    fn set_version(course: &Course, version: i64) {
        let db = Connection::open(course.database()).unwrap();
        db.pragma_update(None, "user_version", version).unwrap();
    }

    #[test]
    fn a_new_course_has_the_current_layout_and_an_identity() {
        let (_dir, course) = new_course();
        assert_eq!(course.read(user_version).unwrap(), VERSION);
        let info = course.info().unwrap();
        assert_eq!(info.id.len(), 36);
        assert_eq!(info.actor, "teacher");
        assert_eq!(info.event_cursor, 0);
        assert_eq!(info.course.number, "CS 146");
    }

    #[test]
    fn creating_twice_keeps_the_first_course() {
        let (_dir, course) = new_course();
        let id = course.info().unwrap().id;
        assert!(matches!(
            Course::create(course.root(), None),
            Err(CourseError::Exists(_))
        ));
        assert_eq!(Course::open(course.root()).unwrap().info().unwrap().id, id);
    }

    #[test]
    fn a_folder_without_a_course_is_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            Course::open(dir.path()),
            Err(CourseError::NotACourse)
        ));
    }

    #[test]
    fn a_newer_or_too_old_course_is_refused_and_left_unchanged() {
        let (_dir, course) = new_course();
        for version in [VERSION + 1, FIRST_UPGRADABLE - 1] {
            set_version(&course, version);
            let error = Course::open(course.root()).unwrap_err();
            assert_eq!(
                error.to_string(),
                "This workspace needs a compatible version of GraderCraft."
            );
            let db = Connection::open(course.database()).unwrap();
            assert_eq!(user_version(&db).unwrap(), version);
        }
    }

    #[test]
    fn upgrade_steps_run_in_order_from_the_course_layout() {
        let (_dir, course) = new_course();
        set_version(&course, FIRST_UPGRADABLE);
        // Made-up steps: the second only works after the first.
        let steps: &[&[&str]] = &[
            &["CREATE TABLE extra (id TEXT)"],
            &["ALTER TABLE extra ADD COLUMN note TEXT NOT NULL DEFAULT ''"],
        ];
        course.write(|db| run_steps(db, steps)).unwrap();
        let columns: Vec<String> = course
            .read(|db| {
                let mut s = db.prepare("SELECT name FROM pragma_table_info('extra')")?;
                Ok(s.query_map([], |row| row.get(0))?
                    .collect::<Result<_, _>>()?)
            })
            .unwrap();
        assert_eq!(columns, ["id", "note"]);
        assert_eq!(course.read(user_version).unwrap(), FIRST_UPGRADABLE + 2);
        // Once at the last layout, nothing runs again.
        course.write(|db| run_steps(db, steps)).unwrap();
        assert_eq!(course.read(user_version).unwrap(), FIRST_UPGRADABLE + 2);
    }

    #[test]
    fn a_course_from_the_first_layout_is_upgraded_when_opened() {
        let (_dir, course) = new_course();
        // Take away everything later layouts added, and put in a paper.
        course
            .write(|db| {
                Ok(db.execute_batch(
                    "DROP TABLE student_suggestions;
                     ALTER TABLE submissions DROP COLUMN late;
                     INSERT INTO assignments VALUES ('a', 'Quiz 1', '');
                     INSERT INTO submissions VALUES ('a', 1, '{}', NULL, 'scan-1');",
                )?)
            })
            .unwrap();
        set_version(&course, 21);
        assert!(matches!(
            Course::open_with(course.root(), false),
            Err(CourseError::NeedsUpgrade)
        ));
        let course = Course::open(course.root()).unwrap();
        assert_eq!(course.read(user_version).unwrap(), VERSION);
        let waiting: i64 = course
            .read(|db| {
                Ok(
                    db.query_row("SELECT count(*) FROM student_suggestions", [], |row| {
                        row.get(0)
                    })?,
                )
            })
            .unwrap();
        assert_eq!(waiting, 0);
        assert!(!course.submissions("a").unwrap()[0].late);
    }

    #[test]
    fn upgrading_from_layout_22_keeps_the_papers_and_marks_none_late() {
        let (_dir, course) = new_course();
        course
            .write(|db| {
                Ok(db.execute_batch(
                    r#"ALTER TABLE submissions DROP COLUMN late;
                     INSERT INTO assignments VALUES ('a', 'Quiz 1', '');
                     INSERT INTO submissions VALUES
                       ('a', 1, '{"student_name": "Ann Baker"}', 'A', 'scan-1'),
                       ('a', 2, '{}', NULL, 'scan-2');
                     INSERT INTO answers VALUES ('a', 1, 'q1', '{"points_awarded": 3.5}');"#,
                )?)
            })
            .unwrap();
        set_version(&course, 22);
        let course = Course::open(course.root()).unwrap();
        assert_eq!(course.read(user_version).unwrap(), 23);
        let papers = course.submissions("a").unwrap();
        assert_eq!(papers.len(), 2);
        assert_eq!(papers[0].student_name, "Ann Baker");
        assert_eq!(papers[0].version.as_deref(), Some("A"));
        assert_eq!(papers[0].question_scores["q1"], Some(3.5));
        assert!(papers.iter().all(|paper| !paper.late));
    }

    /// A course as layout 22 left it, with one assignment.
    fn layout_22() -> (tempfile::TempDir, Course) {
        let (dir, course) = new_course();
        course
            .write(|db| {
                Ok(db.execute_batch(
                    "ALTER TABLE submissions DROP COLUMN late;
                     INSERT INTO assignments VALUES ('a', 'Quiz 1', '');",
                )?)
            })
            .unwrap();
        set_version(&course, 22);
        (dir, course)
    }

    /// The files in the course's backups folder, sorted by name.
    fn backups(course: &Course) -> Vec<PathBuf> {
        let folder = course.database().with_file_name(BACKUPS);
        let mut found: Vec<_> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .collect();
        found.sort();
        found
    }

    #[test]
    fn an_old_course_is_copied_before_it_is_upgraded_and_only_then() {
        let (_dir, course) = layout_22();
        // Still open, so what it wrote is in the write-ahead log, which a
        // plain copy of the database file would miss.
        let open = Connection::open(course.database()).unwrap();
        open.execute("INSERT INTO assignments VALUES ('b', 'Quiz 2', '')", [])
            .unwrap();
        Course::open(course.root()).unwrap();
        let made = backups(&course);
        assert_eq!(made.len(), 1, "{made:?}");
        let name = made[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("workspace-layout-22-") && name.ends_with(".sqlite3"),
            "{name}"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&made[0]).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let copy = Connection::open(&made[0]).unwrap();
        assert_eq!(user_version(&copy).unwrap(), 22);
        let count: i64 = copy
            .query_row("SELECT count(*) FROM assignments", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
        drop(copy);
        // Up to date now: opening it makes no more.
        Course::open(course.root()).unwrap();
        assert_eq!(backups(&course), made);
    }

    #[test]
    fn a_new_course_has_no_copies() {
        let (_dir, course) = new_course();
        assert!(!course.database().with_file_name(BACKUPS).exists());
    }

    #[test]
    fn a_course_that_cannot_be_copied_is_not_upgraded() {
        let (_dir, course) = layout_22();
        let folder = course.database().with_file_name(BACKUPS);
        std::fs::write(&folder, "in the way").unwrap();
        let refused = Course::open(course.root()).unwrap_err();
        assert!(matches!(refused, CourseError::NotBackedUp(_)), "{refused}");
        assert!(refused.to_string().contains("Nothing was changed"));
        assert_eq!(course.read(user_version).unwrap(), 22);
        // Once it can be saved, the course opens.
        std::fs::remove_file(&folder).unwrap();
        Course::open(course.root()).unwrap();
        assert_eq!(backups(&course).len(), 1);
    }

    #[test]
    fn an_earlier_copy_is_kept_and_a_half_written_one_removed() {
        let (_dir, course) = layout_22();
        Course::open(course.root()).unwrap();
        let first = backups(&course).remove(0);
        let before = std::fs::read(&first).unwrap();
        let left = first.with_file_name(format!("left{UNFINISHED}"));
        std::fs::write(&left, "half").unwrap();
        // The old layout again, as when an old copy was put back.
        course
            .write(|db| Ok(db.execute_batch("ALTER TABLE submissions DROP COLUMN late;")?))
            .unwrap();
        set_version(&course, 22);
        Course::open(course.root()).unwrap();
        assert_eq!(backups(&course).len(), 2);
        assert!(!left.exists());
        assert_eq!(std::fs::read(&first).unwrap(), before);
    }

    #[test]
    fn a_failed_upgrade_changes_nothing_and_leaves_no_copy() {
        let (_dir, course) = layout_22();
        let steps: &[&[&str]] = &[&[], &["CREATE TABLE extra (id TEXT)", "NOT SQL"]];
        for _ in 0..2 {
            assert!(course.upgrade(steps).is_err());
        }
        assert_eq!(course.read(user_version).unwrap(), 22);
        assert!(backups(&course).is_empty());
    }

    #[test]
    fn opened_by_many_at_once_an_old_course_is_copied_once() {
        let (_dir, course) = layout_22();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| Course::open(course.root()).unwrap());
            }
        });
        assert_eq!(course.read(user_version).unwrap(), VERSION);
        assert_eq!(backups(&course).len(), 1);
    }

    #[test]
    fn details_replace_the_folder_name() {
        let (_dir, course) = new_course();
        let details = CourseDetails {
            number: "MATH 31".into(),
            name: Some("Linear Algebra".into()),
            term: Some("spring".into()),
            year: Some(2027),
        };
        course.set_details(&details, true).unwrap();
        let other = CourseDetails {
            number: "OTHER".into(),
            name: None,
            term: None,
            year: None,
        };
        course.set_details(&other, false).unwrap();
        assert_eq!(course.info().unwrap().course, details);
    }

    #[test]
    fn assignments_come_oldest_first_and_students_by_name() {
        let (_dir, course) = new_course();
        course
            .write(|db| {
                db.execute_batch(
                    "INSERT INTO assignments VALUES ('b', 'Quiz 1', ''), ('a', 'Homework 2', '');
                     INSERT INTO students VALUES
                       ('1', '300', 'Zoe', 'adams', NULL, 1),
                       ('2', '200', 'Cher', '', 'cher@example.edu', 1),
                       ('3', '100', 'Ann', 'Baker', NULL, 2);",
                )?;
                Ok(())
            })
            .unwrap();
        let titles: Vec<_> = course
            .assignments()
            .unwrap()
            .into_iter()
            .map(|a| a.title)
            .collect();
        assert_eq!(titles, ["Quiz 1", "Homework 2"]);
        let sids: Vec<_> = course
            .students()
            .unwrap()
            .into_iter()
            .map(|s| s.sid)
            .collect();
        assert_eq!(sids, ["300", "100", "200"]);
    }

    #[test]
    fn submissions_carry_scores_checks_and_identity() {
        let (_dir, course) = new_course();
        course
            .write(|db| {
                db.execute_batch(
                    r#"INSERT INTO assignments VALUES ('a', 'Quiz 1', '');
                     INSERT INTO submissions VALUES
                       ('a', 2, '{"student_name": "Ann Baker", "student_id": "100", "name_confidence": 92.5,
                         "name_image_path": "assets/name 2.png",
                         "id_candidates": [{"student_id": "100", "name": "Ann Baker"}]}', 'A', 'scan-2', 0),
                       ('a', 1, '{"student_name": "", "name_confidence": 50, "identity_read": true}', NULL, 'scan-1', 0);
                     INSERT INTO answers VALUES
                       ('a', 2, 'q1', '{"points_awarded": 3.5, "page_changed": true}'),
                       ('a', 2, 'q2', '{"points_awarded": null, "key_changed": true}');
                     INSERT INTO regrade_requests (assignment_id, submission_id, question_id, reason, recorded_at)
                       VALUES ('a', 2, 'q1', 'Please look again', '2026-12-17');"#,
                )?;
                Ok(())
            })
            .unwrap();
        let papers = course.submissions("a").unwrap();
        assert_eq!(papers.iter().map(|p| p.id).collect::<Vec<_>>(), [1, 2]);
        let (blank, ann) = (&papers[0], &papers[1]);
        assert_eq!(blank.match_percent, None);
        assert!(blank.read_from_page);
        assert!(blank.question_scores.is_empty());
        assert_eq!(ann.student_name, "Ann Baker");
        assert_eq!(ann.match_percent, Some(92.5));
        assert_eq!(
            ann.name_image_url.as_deref(),
            Some("/api/assets/name%202.png")
        );
        assert_eq!(ann.candidates[0].student_id, "100");
        assert_eq!(ann.question_scores["q1"], Some(3.5));
        assert_eq!(ann.question_scores["q2"], None);
        assert_eq!(ann.pages_changed, ["q1"]);
        assert_eq!(ann.key_changed, ["q2"]);
        assert_eq!(ann.regrades_open, ["q1"]);
        let answers = course.answers("a", 2).unwrap();
        assert_eq!(answers[0]["points_awarded"], 3.5);
        assert_eq!(answers.len(), 2);
    }

    #[test]
    fn course_labels_and_folder_names() {
        let mut details = CourseDetails {
            number: "CS 146".into(),
            name: Some("Data Structures".into()),
            term: Some("fall".into()),
            year: Some(2026),
        };
        assert_eq!(details.label(), "CS 146 Fall 2026");
        assert_eq!(details.folder_name(), "cs-146-fall-2026");
        details.term = None;
        details.year = None;
        for (number, folder) in [
            ("Con", "course"),
            ("COM3", "course"),
            ("¿?", "course"),
            ("com10", "com10"),
        ] {
            details.number = number.into();
            assert_eq!(details.folder_name(), folder, "{number}");
        }
    }

    #[test]
    fn the_course_form_trims_and_reports_each_field() {
        let (details, folder) = course_form(
            &serde_json::json!({"number": " CS 146 ", "name": "Data", "term": "fall", "year": 2026, "folder": "/x"}),
            true,
        )
        .unwrap();
        assert_eq!(details.number, "CS 146");
        assert_eq!(folder.as_deref(), Some("/x"));
        let problems = course_form(
            &serde_json::json!({"number": "  ", "term": "autumn", "year": 1999, "folder": "/x"}),
            false,
        )
        .unwrap_err();
        let fields: Vec<_> = problems
            .iter()
            .map(|p| (p.field.as_str(), p.kind.as_str()))
            .collect();
        assert_eq!(
            fields,
            [
                ("folder", "extra_forbidden"),
                ("number", "string_too_short"),
                ("name", "missing"),
                ("term", "literal_error"),
                ("year", "greater_than_equal"),
            ]
        );
    }

    #[test]
    fn a_course_is_found_from_a_folder_inside_it() {
        let (_dir, course) = new_course();
        let inside = course.root().join("Quiz 1/scans");
        std::fs::create_dir_all(&inside).unwrap();
        assert_eq!(discover(&inside).as_deref(), Some(course.root()));
    }

    #[cfg(unix)]
    #[test]
    fn the_database_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, course) = new_course();
        let mode = std::fs::metadata(course.database())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}
