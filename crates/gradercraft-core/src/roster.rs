//! A course's roster: the students, and importing them from a CSV file.
//!
//! Nothing here knows about HTTP; the routes translate [`RosterError`] and [`Issue`].

use crate::course::{Course, CourseError, Student};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::LazyLock;

/// The largest roster file read, in bytes.
pub const MAX_ROSTER_BYTES: usize = 2_000_000;
/// The longest a CSV field may be, in characters.
const FIELD_LIMIT: usize = 131_072;

const NO_STUDENT: &str = "This student is no longer on the roster.";

static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$").expect("a valid pattern"));

/// What can go wrong changing the roster.
#[derive(Debug, thiserror::Error)]
pub enum RosterError {
    /// 404.
    #[error("{0}")]
    NotFound(String),
    /// The request clashes with what is stored (409).
    #[error("{0}")]
    Conflict(String),
    /// A student ID or email already belongs to another student (409); the
    /// field says which.
    #[error("{message}")]
    Taken {
        field: &'static str,
        message: String,
    },
    /// The file has problems, so nothing was imported (422).
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Course(#[from] CourseError),
}

impl From<rusqlite::Error> for RosterError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(CourseError::Database(e))
    }
}

/// One thing wrong with a student's details, in the shape the
/// API contract gives validation errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// The field it is about; `None` when it is about the student as a whole.
    pub field: Option<&'static str>,
    pub kind: &'static str,
    pub message: String,
}

impl Issue {
    fn new(field: Option<&'static str>, kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            field,
            kind,
            message: message.into(),
        }
    }
}

fn has_control_character(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_control())
}

/// An SID: trimmed, 1 to 64 characters, no control characters.
pub fn check_sid(value: &str) -> Result<String, Issue> {
    let text = check_text("sid", "SID", 64, value)?;
    if text.is_empty() {
        return Err(Issue::new(Some("sid"), "missing_sid", "Enter an SID."));
    }
    Ok(text)
}

/// A first or last name: trimmed, at most 200 characters, no control
/// characters. `field` is `first_name` or `last_name`.
pub fn check_name(field: &'static str, value: &str) -> Result<String, Issue> {
    let label = if field == "first_name" {
        "First name"
    } else {
        "Last name"
    };
    check_text(field, label, 200, value)
}

fn check_text(
    field: &'static str,
    label: &str,
    limit: usize,
    value: &str,
) -> Result<String, Issue> {
    let text = value.trim();
    if text.chars().count() > limit {
        return Err(Issue::new(
            Some(field),
            "too_long",
            format!("{label} can be at most {limit} characters."),
        ));
    }
    if has_control_character(text) {
        return Err(Issue::new(
            Some(field),
            "control_character",
            format!("{label} can't contain line breaks or tabs."),
        ));
    }
    Ok(text.to_string())
}

/// An email: trimmed and lower-cased; empty is no email.
pub fn check_email(value: &str) -> Result<Option<String>, Issue> {
    let text = value.trim().to_lowercase();
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() > 254 {
        return Err(Issue::new(
            Some("email"),
            "too_long",
            "Email can be at most 254 characters.",
        ));
    }
    if !EMAIL.is_match(&text) {
        return Err(Issue::new(
            Some("email"),
            "email",
            format!("{text} isn't a valid email address."),
        ));
    }
    Ok(Some(text))
}

/// What a student's details are: an ID, a name and maybe an email.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StudentDetails {
    pub sid: String,
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
}

impl StudentDetails {
    /// Details already cleaned by the `check_*` functions; the student must
    /// have a first or last name.
    pub fn new(
        sid: String,
        first_name: String,
        last_name: String,
        email: Option<String>,
    ) -> Result<Self, Issue> {
        if first_name.is_empty() && last_name.is_empty() {
            return Err(Issue::new(
                None,
                "missing_name",
                "Enter a first or last name.",
            ));
        }
        Ok(Self {
            sid,
            first_name,
            last_name,
            email,
        })
    }

    /// Clean and check raw details, reporting every field that is wrong.
    pub fn parse(
        sid: &str,
        first_name: &str,
        last_name: &str,
        email: Option<&str>,
    ) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        let mut keep = |result: Result<String, Issue>| match result {
            Ok(text) => text,
            Err(issue) => {
                issues.push(issue);
                String::new()
            }
        };
        let sid = keep(check_sid(sid));
        let first = keep(check_name("first_name", first_name));
        let last = keep(check_name("last_name", last_name));
        let email = match email.map(check_email).transpose() {
            Ok(email) => email.flatten(),
            Err(issue) => {
                issues.push(issue);
                None
            }
        };
        if !issues.is_empty() {
            return Err(issues);
        }
        Self::new(sid, first, last, email).map_err(|issue| vec![issue])
    }

    /// The first and last name joined.
    pub fn name(&self) -> String {
        join_name(&self.first_name, &self.last_name)
    }

    fn describe(&self) -> String {
        format!("{} (SID {})", self.name(), self.sid)
    }
}

fn join_name(first: &str, last: &str) -> String {
    [first, last]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl Student {
    fn details(&self) -> StudentDetails {
        StudentDetails {
            sid: self.sid.clone(),
            first_name: self.first_name.clone(),
            last_name: self.last_name.clone(),
            email: self.email.clone(),
        }
    }
}

/// A roster student after an edit, and what the edit did beyond the roster
/// (the contract's `StudentChange`). `problems` is for a folder session and
/// stays empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StudentChange {
    #[serde(flatten)]
    pub student: Student,
    /// Submissions that followed a changed name or ID.
    pub renamed: u32,
    pub problems: Vec<String>,
}

/// A problem in a roster file; `row` is its line's record number (the
/// heading is row 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RosterProblem {
    pub row: Option<u32>,
    pub message: String,
}

fn problem(row: Option<usize>, message: impl Into<String>) -> RosterProblem {
    RosterProblem {
        row: row.map(|row| row as u32),
        message: message.into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RosterUpdate {
    pub before: StudentDetails,
    pub after: StudentDetails,
}

/// What importing a file does or did (the contract's `RosterImport`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RosterImport {
    pub added: Vec<StudentDetails>,
    pub updated: Vec<RosterUpdate>,
    pub unchanged: u32,
    pub problems: Vec<RosterProblem>,
    pub fingerprint: String,
}

/// Column headings, compared without case or extra spaces, and the field
/// each fills. Besides the browser's own (First Name, Last Name, SID) this
/// reads what learning-management systems export: a Canvas gradebook has
/// one `Student` column (`Last, First`) and the student ID under
/// `SIS User ID`; its own `ID` column is Canvas's internal number, so `id`
/// is not a heading.
fn column_field(heading: &str) -> Option<&'static str> {
    let key = heading.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(match key.to_lowercase().as_str() {
        "first name" | "given name" => "first_name",
        "last name" | "surname" | "family name" => "last_name",
        "sid" | "student id" | "student number" | "sis user id" | "sis id" => "sid",
        "student" | "student name" | "name" | "full name" => "name",
        "email" | "email address" => "email",
        "role" => "role",
        _ => return None,
    })
}

/// The headings a roster still needs, given the fields its first row has: an
/// ID, and a name as First Name + Last Name or as one name column.
pub fn missing_roster_columns(has: impl Fn(&str) -> bool) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if !has("sid") {
        missing.push("SID");
    }
    if !has("name") {
        if !has("first_name") {
            missing.push("First Name");
        }
        if !has("last_name") {
            missing.push("Last Name");
        }
    }
    missing
}

/// A single name as (first, last): the last word is the last name.
pub fn split_name(name: &str) -> (String, String) {
    let words: Vec<&str> = name.split_whitespace().collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => (rest.join(" "), (*last).to_string()),
        _ => (words.join(" "), String::new()),
    }
}

/// One name column as first and last: `Last, First` (as Canvas writes it)
/// or `First … Last`.
fn name_fields(name: &str) -> (String, String) {
    match name.split_once(',') {
        Some((last, first)) => (first.trim().to_string(), last.trim().to_string()),
        None => split_name(name.trim()),
    }
}

/// Split a roster's CSV text into records, refusing malformed quoting.
fn csv_records(text: &str) -> Result<Vec<Vec<String>>, usize> {
    delimited_records(text, ',', true)
}

/// Split text into records of fields by the usual CSV rules: quotes
/// only around whole values, `""` inside, any of `\r\n`, `\n`, `\r` ends a
/// record, and a blank line is an empty record. `Err` holds how many
/// records were read before one that is malformed; unless `strict`, only a
/// field past the length limit is.
pub(crate) fn delimited_records(
    text: &str,
    delimiter: char,
    strict: bool,
) -> Result<Vec<Vec<String>>, usize> {
    #[derive(PartialEq)]
    enum State {
        Start,
        Field,
        Plain,
        Quoted,
        QuoteInQuoted,
    }
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut state = State::Start;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let newline = c == '\n' || c == '\r';
        if newline
            && matches!(
                state,
                State::Start | State::Field | State::Plain | State::QuoteInQuoted
            )
        {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            if state != State::Start {
                record.push(std::mem::take(&mut field));
            }
            records.push(std::mem::take(&mut record));
            state = State::Start;
            continue;
        }
        match state {
            State::Start | State::Field => match c {
                _ if c == delimiter => record.push(std::mem::take(&mut field)),
                '"' => state = State::Quoted,
                _ => {
                    field.push(c);
                    state = State::Plain;
                }
            },
            State::Plain => match c {
                _ if c == delimiter => {
                    record.push(std::mem::take(&mut field));
                    state = State::Field;
                }
                _ => field.push(c),
            },
            State::Quoted => {
                if c == '"' {
                    state = State::QuoteInQuoted;
                } else {
                    field.push(c);
                }
            }
            State::QuoteInQuoted => match c {
                '"' => {
                    field.push('"');
                    state = State::Quoted;
                }
                _ if c == delimiter => {
                    record.push(std::mem::take(&mut field));
                    state = State::Field;
                }
                _ if strict => return Err(records.len()),
                _ => {
                    field.push(c);
                    state = State::Plain;
                }
            },
        }
        // A delimiter at the start of a record or field opens the next field.
        if c == delimiter && state == State::Start {
            state = State::Field;
        }
        if field.len() > FIELD_LIMIT && field.chars().count() > FIELD_LIMIT {
            return Err(records.len());
        }
    }
    match state {
        State::Start => {}
        State::Quoted if strict => return Err(records.len()),
        State::Field | State::Plain | State::Quoted | State::QuoteInQuoted => {
            record.push(field);
            records.push(record);
        }
    }
    Ok(records)
}

/// A student read from a file, and the row it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterRow {
    pub row: usize,
    pub student: StudentDetails,
}

/// Rows a Canvas gradebook export holds that are not students.
const NOT_STUDENTS: [&str; 3] = ["points possible", "student, test", "test student"];

/// Read a roster CSV: its students, and what is wrong with it. Rows with a
/// problem are left out of the students.
pub fn read_roster_csv(data: &[u8]) -> (Vec<RosterRow>, Vec<RosterProblem>) {
    if data.len() > MAX_ROSTER_BYTES {
        return (
            vec![],
            vec![problem(
                None,
                "This file is over 2 MB, which is too large for a roster. Check that you chose the roster CSV.",
            )],
        );
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return (
            vec![],
            vec![problem(
                None,
                "This file isn't UTF-8 text. In Excel, save it as CSV UTF-8 and try again.",
            )],
        );
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let records = match csv_records(text) {
        Ok(records) => records,
        Err(read) => {
            return (
                vec![],
                vec![problem(
                    Some(read + 1),
                    "This row has a quotation mark that is out of place or never closed. \
                     Quote whole values only, and write a quotation mark inside a value as \"\".",
                )],
            );
        }
    };
    let Some(headings) = records.first() else {
        return (vec![], vec![problem(None, "This file is empty.")]);
    };

    let mut problems = Vec::new();
    let mut columns: HashMap<&'static str, usize> = HashMap::new();
    for (index, heading) in headings.iter().enumerate() {
        let Some(field) = column_field(heading) else {
            continue;
        };
        if columns.contains_key(field) {
            problems.push(problem(
                None,
                format!("There is more than one {} column.", heading.trim()),
            ));
        }
        columns.entry(field).or_insert(index);
    }
    let missing = missing_roster_columns(|field| columns.contains_key(field));
    if !missing.is_empty() {
        problems.push(problem(
            None,
            format!(
                "The first row needs First Name, Last Name, and SID column headings \
                 (a Canvas gradebook export's Student and SIS User ID work too). Missing: {}.",
                missing.join(", ")
            ),
        ));
    }
    if !problems.is_empty() {
        return (vec![], problems);
    }

    let mut rows = Vec::new();
    let width = headings.len();
    for (index, record) in records.iter().enumerate().skip(1) {
        let number = index + 1;
        if record.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        if record
            .iter()
            .skip(width)
            .any(|cell| !cell.trim().is_empty())
        {
            problems.push(problem(
                Some(number),
                "This row has more values than there are column headings. \
                 Put quotes around values that contain commas.",
            ));
            continue;
        }
        let cell = |field: &str| -> Option<&str> {
            columns
                .get(field)
                .map(|&index| record.get(index).map_or("", String::as_str))
        };
        let role = cell("role").unwrap_or("").trim();
        if !role.is_empty() && role.to_lowercase() != "student" {
            problems.push(problem(
                Some(number),
                format!(
                    "The role is \"{role}\". Only students can be imported, \
                     so remove this row or correct its role."
                ),
            ));
            continue;
        }
        let mut first = cell("first_name").map(str::to_string);
        let mut last = cell("last_name").map(str::to_string);
        if let Some(name) = cell("name") {
            let key = name.split_whitespace().collect::<Vec<_>>().join(" ");
            if NOT_STUDENTS.contains(&key.to_lowercase().as_str())
                || (name.trim().is_empty() && cell("sid").unwrap_or("").trim().is_empty())
            {
                continue; // a Canvas export's points row or its test student
            }
            if first.is_none() || last.is_none() {
                let (f, l) = name_fields(name);
                first = Some(f);
                last = Some(l);
            }
        }
        match StudentDetails::parse(
            cell("sid").unwrap_or(""),
            first.as_deref().unwrap_or(""),
            last.as_deref().unwrap_or(""),
            cell("email"),
        ) {
            Ok(student) => rows.push(RosterRow {
                row: number,
                student,
            }),
            Err(issues) => problems.extend(
                issues
                    .into_iter()
                    .map(|issue| problem(Some(number), issue.message)),
            ),
        }
    }
    if rows.is_empty() && problems.is_empty() {
        problems.push(problem(
            None,
            "This file has column headings but no students.",
        ));
    }
    (rows, problems)
}

struct Plan {
    additions: Vec<StudentDetails>,
    updates: Vec<(Student, StudentDetails)>,
    unchanged: u32,
    problems: Vec<RosterProblem>,
}

impl Plan {
    fn result(&self) -> RosterImport {
        let mut result = RosterImport {
            added: self.additions.clone(),
            updated: self
                .updates
                .iter()
                .map(|(student, after)| RosterUpdate {
                    before: student.details(),
                    after: after.clone(),
                })
                .collect(),
            unchanged: self.unchanged,
            problems: self.problems.clone(),
            fingerprint: String::new(),
        };
        let basis = serde_json::json!([
            &result,
            self.updates
                .iter()
                .map(|(student, _)| (&student.id, student.revision))
                .collect::<Vec<_>>(),
        ]);
        let digest = Sha256::digest(basis.to_string().as_bytes());
        result.fingerprint = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        result
    }
}

fn plan(current: &[Student], rows: &[RosterRow], problems: Vec<RosterProblem>) -> Plan {
    let by_sid: HashMap<&str, &Student> = current.iter().map(|s| (s.sid.as_str(), s)).collect();
    // Every student as they will be, in the order first seen.
    let mut order: Vec<String> = current.iter().map(|s| s.sid.clone()).collect();
    let mut final_details: HashMap<String, StudentDetails> = current
        .iter()
        .map(|s| (s.sid.clone(), s.details()))
        .collect();
    let mut claims: HashMap<String, usize> = HashMap::new();
    let mut additions = Vec::new();
    let mut updates = Vec::new();
    let mut unchanged = 0;
    let mut problems = problems;
    for row in rows {
        let sid = &row.student.sid;
        if let Some(earlier) = claims.get(sid) {
            problems.push(problem(
                Some(row.row),
                format!("SID {sid} is also on row {earlier}."),
            ));
            continue;
        }
        claims.insert(sid.clone(), row.row);
        let mut after = row.student.clone();
        match by_sid.get(sid.as_str()) {
            None => {
                additions.push(after.clone());
                order.push(sid.clone());
            }
            Some(existing) => {
                if after.email.is_none() {
                    after.email = existing.email.clone();
                }
                if existing.details() == after {
                    unchanged += 1;
                } else {
                    updates.push(((*existing).clone(), after.clone()));
                }
            }
        }
        final_details.insert(sid.clone(), after);
    }

    let mut owners: Vec<(String, Vec<String>)> = Vec::new();
    for sid in &order {
        let Some(email) = &final_details[sid].email else {
            continue;
        };
        match owners.iter_mut().find(|(owner, _)| owner == email) {
            Some((_, sids)) => sids.push(sid.clone()),
            None => owners.push((email.clone(), vec![sid.clone()])),
        }
    }
    for (email, mut sids) in owners {
        sids.sort_by_key(|sid| claims.get(sid).copied().unwrap_or(0));
        let Some((first, others)) = sids.split_first() else {
            continue;
        };
        for sid in others {
            let message = match claims.get(first) {
                Some(row) => format!("Email {email} is also on row {row}."),
                None => format!(
                    "{email} already belongs to {}.",
                    by_sid[first.as_str()].details().describe()
                ),
            };
            problems.push(problem(claims.get(sid).copied(), message));
        }
    }
    problems.sort_by_key(|p| p.row.unwrap_or(0));
    Plan {
        additions,
        updates,
        unchanged,
        problems,
    }
}

fn students_in(db: &Connection) -> Result<Vec<Student>, rusqlite::Error> {
    let mut statement = db.prepare(
        "SELECT id, sid, first_name, last_name, email, revision FROM students
         ORDER BY CASE last_name WHEN '' THEN first_name ELSE last_name END COLLATE NOCASE,
         first_name COLLATE NOCASE, sid",
    )?;
    let rows = statement.query_map([], student_row)?;
    rows.collect()
}

fn student_row(row: &rusqlite::Row) -> rusqlite::Result<Student> {
    Ok(Student {
        id: row.get(0)?,
        sid: row.get(1)?,
        first_name: row.get(2)?,
        last_name: row.get(3)?,
        email: row.get(4)?,
        revision: row.get(5)?,
    })
}

fn student_by_id(db: &Connection, id: &str) -> Result<Option<Student>, rusqlite::Error> {
    db.query_row(
        "SELECT id, sid, first_name, last_name, email, revision FROM students WHERE id=?1",
        [id],
        student_row,
    )
    .optional()
}

/// Note a change in the course's change feed.
fn event(
    db: &Connection,
    assignment_id: &str,
    kind: &str,
    submission_id: i64,
) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO events (assignment_id, submission_id, question_id, revision, kind) \
         VALUES (?1, ?2, '', '', ?3)",
        params![assignment_id, submission_id, kind],
    )?;
    Ok(())
}

/// Seconds a grade change waits before its feedback PDF is rendered.
const FEEDBACK_DELAY_SECONDS: f64 = 3.0;

fn refresh_feedback(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> rusqlite::Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    db.execute(
        "UPDATE feedback_jobs SET generation=generation+1, status='pending', error='', \
         not_before=?1 WHERE assignment_id=?2 AND submission_id=?3",
        params![now + FEEDBACK_DELAY_SECONDS, assignment_id, submission_id],
    )?;
    Ok(())
}

/// Carry a roster student's new name or ID into the submissions matched to
/// them.
///
/// A submission keeps its own copy of the name and ID it was given (that is
/// what is printed on its feedback). Matching is by ID, so those copies are
/// exactly the ones holding the student's old ID. Whether a grader
/// confirmed the match is left as it was: this corrects who the student
/// *is*, not which paper is theirs.
fn rename_matched_submissions(
    db: &Connection,
    old_sid: &str,
    after: &StudentDetails,
) -> rusqlite::Result<u32> {
    if old_sid.is_empty() {
        return Ok(0);
    }
    let matched: Vec<(String, i64)> = {
        let mut statement = db.prepare(
            "SELECT assignment_id, id FROM submissions \
             WHERE json_extract(original, '$.student_id')=?1 ORDER BY assignment_id, id",
        )?;
        statement
            .query_map([old_sid], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?
    };
    let name = after.name();
    let mut changed = 0;
    for (assignment_id, submission_id) in matched {
        changed += db.execute(
            "UPDATE submissions SET original=json_set(original,
             '$.student_name', ?1, '$.student_id', ?2)
             WHERE assignment_id=?3 AND id=?4
             AND (coalesce(json_extract(original, '$.student_name'), '') != ?1
                  OR json_extract(original, '$.student_id') != ?2)",
            params![name, after.sid, assignment_id, submission_id],
        )? as u32;
        refresh_feedback(db, &assignment_id, submission_id)?;
        event(db, &assignment_id, "submission", submission_id)?;
    }
    Ok(changed)
}

fn apply(db: &Connection, plan: &Plan) -> rusqlite::Result<()> {
    // Clear changing emails first so two students can trade addresses in
    // one import.
    for (student, after) in &plan.updates {
        if after.email != student.email {
            db.execute("UPDATE students SET email=NULL WHERE id=?1", [&student.id])?;
        }
    }
    for (student, after) in &plan.updates {
        db.execute(
            "UPDATE students SET first_name=?1, last_name=?2, email=?3, revision=revision+1 WHERE id=?4",
            params![after.first_name, after.last_name, after.email, student.id],
        )?;
    }
    for details in &plan.additions {
        db.execute(
            "INSERT INTO students (id, sid, first_name, last_name, email, revision) \
             VALUES (?1, ?2, ?3, ?4, ?5, 1)",
            params![
                uuid::Uuid::new_v4().to_string(),
                details.sid,
                details.first_name,
                details.last_name,
                details.email
            ],
        )?;
    }
    for (student, after) in &plan.updates {
        if after.name() != join_name(&student.first_name, &student.last_name) {
            rename_matched_submissions(db, &student.sid, after)?;
        }
    }
    event(db, "", "roster", 0)
}

/// What an import should do with the file.
pub enum ImportMode<'a> {
    /// Show what would change.
    Preview,
    /// Make the change, if the roster is still as the preview with this
    /// fingerprint saw it.
    Apply { expected: &'a str },
}

/// Read a roster file and show, or make, what it changes. A file with
/// problems changes nothing (the caller refuses it: the result lists them).
pub fn import_roster(
    course: &Course,
    data: &[u8],
    mode: ImportMode,
) -> Result<RosterImport, RosterError> {
    let (rows, problems) = read_roster_csv(data);
    let work = |db: &Connection| {
        let plan = plan(&students_in(db)?, &rows, problems);
        let result = plan.result();
        if let ImportMode::Apply { expected } = mode {
            if expected != result.fingerprint {
                return Ok(Err(RosterError::Conflict(
                    "The roster changed after you reviewed this file.".into(),
                )));
            }
            if plan.problems.is_empty() && !(plan.additions.is_empty() && plan.updates.is_empty()) {
                apply(db, &plan)?;
            }
        }
        Ok(Ok(result))
    };
    match mode {
        ImportMode::Preview => course.read(|db| work(db).map_err(CourseError::Database))?,
        ImportMode::Apply { .. } => course.write(|db| work(db).map_err(CourseError::Database))?,
    }
}

/// The roster, by last name (first name when there is none), then first
/// name, ignoring case, then student ID.
pub fn students(course: &Course) -> Result<Vec<Student>, CourseError> {
    course.students()
}

fn require_unique(
    db: &Connection,
    details: &StudentDetails,
    student_id: Option<&str>,
) -> Result<(), RosterError> {
    for (field, value) in [
        ("sid", Some(&details.sid)),
        ("email", details.email.as_ref()),
    ] {
        let Some(value) = value else { continue };
        let found = db
            .query_row(
                &format!(
                    "SELECT id, sid, first_name, last_name, email, revision FROM students \
                     WHERE {field}=?1 AND id IS NOT ?2"
                ),
                params![value, student_id],
                student_row,
            )
            .optional()?;
        if let Some(other) = found {
            let message = if field == "sid" {
                format!("SID {value} already belongs to {}.", other.details().name())
            } else {
                format!("{value} already belongs to {}.", other.details().describe())
            };
            return Err(RosterError::Taken { field, message });
        }
    }
    Ok(())
}

/// Run `f` in a write transaction. A refusal (not found, taken, ...) still
/// leaves the course as it was: `f` makes no change before it refuses, and a
/// database error rolls everything back.
fn transact<T>(
    course: &Course,
    f: impl FnOnce(&Connection) -> Result<T, RosterError>,
) -> Result<T, RosterError> {
    course.write(|db| match f(db) {
        Ok(value) => Ok(Ok(value)),
        Err(RosterError::Course(e)) => Err(e),
        Err(refusal) => Ok(Err(refusal)),
    })?
}

/// Add a student to the roster.
pub fn add_student(course: &Course, details: &StudentDetails) -> Result<Student, RosterError> {
    let student = Student {
        id: uuid::Uuid::new_v4().to_string(),
        sid: details.sid.clone(),
        first_name: details.first_name.clone(),
        last_name: details.last_name.clone(),
        email: details.email.clone(),
        revision: 1,
    };
    let inserted = student.clone();
    transact(course, |db| {
        require_unique(db, &inserted.details(), None)?;
        db.execute(
            "INSERT INTO students (id, sid, first_name, last_name, email, revision) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                inserted.id,
                inserted.sid,
                inserted.first_name,
                inserted.last_name,
                inserted.email,
                inserted.revision
            ],
        )?;
        event(db, "", "roster", 0)?;
        Ok(())
    })?;
    Ok(student)
}

/// Change a roster student; matched submissions follow a new name or ID.
pub fn update_student(
    course: &Course,
    student_id: &str,
    details: &StudentDetails,
    expected_revision: i64,
) -> Result<StudentChange, RosterError> {
    transact(course, |db| {
        let current = student_by_id(db, student_id)?
            .ok_or_else(|| RosterError::NotFound(NO_STUDENT.into()))?;
        if current.revision != expected_revision {
            return Err(RosterError::Conflict(
                "Someone else changed this student while you were editing.".into(),
            ));
        }
        if current.details() == *details {
            return Ok(StudentChange {
                student: current,
                renamed: 0,
                problems: vec![],
            });
        }
        require_unique(db, details, Some(student_id))?;
        let student = Student {
            id: student_id.to_string(),
            sid: details.sid.clone(),
            first_name: details.first_name.clone(),
            last_name: details.last_name.clone(),
            email: details.email.clone(),
            revision: current.revision + 1,
        };
        db.execute(
            "UPDATE students SET sid=?1, first_name=?2, last_name=?3, email=?4, revision=?5 \
                 WHERE id=?6",
            params![
                student.sid,
                student.first_name,
                student.last_name,
                student.email,
                student.revision,
                student.id
            ],
        )?;
        let mut renamed = 0;
        if details.sid != current.sid || details.name() != current.details().name() {
            renamed = rename_matched_submissions(db, &current.sid, details)?;
        }
        event(db, "", "roster", 0)?;
        Ok(StudentChange {
            student,
            renamed,
            problems: vec![],
        })
    })
}

/// Remove a student from the roster.
pub fn remove_student(course: &Course, student_id: &str) -> Result<(), RosterError> {
    transact(course, |db| {
        if db.execute("DELETE FROM students WHERE id=?1", [student_id])? == 0 {
            return Err(RosterError::NotFound(NO_STUDENT.into()));
        }
        event(db, "", "roster", 0)?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course() -> (tempfile::TempDir, Course) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(dir.path(), Some("tester")).unwrap();
        (dir, course)
    }

    fn details(sid: &str, first: &str, last: &str, email: Option<&str>) -> StudentDetails {
        StudentDetails::parse(sid, first, last, email).unwrap()
    }

    fn import(course: &Course, csv: &str) -> RosterImport {
        let preview = import_roster(course, csv.as_bytes(), ImportMode::Preview).unwrap();
        import_roster(
            course,
            csv.as_bytes(),
            ImportMode::Apply {
                expected: &preview.fingerprint,
            },
        )
        .unwrap()
    }

    fn messages(problems: &[RosterProblem]) -> Vec<(Option<u32>, &str)> {
        problems
            .iter()
            .map(|p| (p.row, p.message.as_str()))
            .collect()
    }

    #[test]
    fn details_are_cleaned_and_checked() {
        let d = details(" 42 ", " Ada ", "Lovelace", Some(" ADA@Example.EDU "));
        assert_eq!(
            (d.sid.as_str(), d.first_name.as_str(), d.email.as_deref()),
            ("42", "Ada", Some("ada@example.edu"))
        );
        assert_eq!(details("1", "", "Solo", Some("  ")).email, None);
        let issues = StudentDetails::parse("", "", "", None).unwrap_err();
        assert_eq!(issues[0].message, "Enter an SID.");
        let issues = StudentDetails::parse("1", "", " ", None).unwrap_err();
        assert_eq!(issues[0].message, "Enter a first or last name.");
        assert_eq!(issues[0].field, None);
        let issues = StudentDetails::parse(&"9".repeat(65), "a\tb", "x", Some("nope")).unwrap_err();
        let texts: Vec<_> = issues.iter().map(|i| i.message.as_str()).collect();
        assert_eq!(
            texts,
            [
                "SID can be at most 64 characters.",
                "First name can't contain line breaks or tabs.",
                "nope isn't a valid email address."
            ]
        );
        assert_eq!(
            check_email(&format!("{}@x.co", "a".repeat(260)))
                .unwrap_err()
                .message,
            "Email can be at most 254 characters."
        );
    }

    #[test]
    fn one_name_is_split_into_first_and_last() {
        assert_eq!(
            split_name("Ada King Lovelace"),
            ("Ada King".into(), "Lovelace".into())
        );
        assert_eq!(split_name("  Cher "), ("Cher".into(), String::new()));
        assert_eq!(split_name(""), (String::new(), String::new()));
        assert_eq!(
            name_fields("Lovelace, Ada"),
            ("Ada".into(), "Lovelace".into())
        );
        assert_eq!(
            name_fields("Ada Lovelace"),
            ("Ada".into(), "Lovelace".into())
        );
    }

    #[test]
    fn the_csv_reader_follows_strict_quoting() {
        let read = |text: &str| csv_records(text);
        assert_eq!(
            read("a,\"b,\"\"c\"\"\"\r\n\nx,\r").unwrap(),
            vec![
                vec!["a".to_string(), "b,\"c\"".into()],
                vec![],
                vec!["x".into(), "".into()]
            ]
        );
        assert_eq!(
            read("a\"b,c").unwrap(),
            vec![vec!["a\"b".to_string(), "c".into()]]
        );
        assert_eq!(read("ok\n\"never closed").unwrap_err(), 1);
        assert_eq!(read("\"a\"b").unwrap_err(), 0);
        assert!(read("").unwrap().is_empty());
    }

    #[test]
    fn a_roster_is_read_by_its_headings() {
        let (rows, problems) = read_roster_csv(
            "\u{feff} first  NAME ,Last Name,SID,Email\n Ada ,Lovelace, 1 ,ADA@x.org\n,,,\nGrace,Hopper,2,\n"
                .as_bytes(),
        );
        assert!(problems.is_empty());
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].row, rows[0].student.sid.as_str()), (2, "1"));
        assert_eq!(rows[0].student.email.as_deref(), Some("ada@x.org"));
        assert_eq!((rows[1].row, rows[1].student.email.clone()), (4, None));
    }

    #[test]
    fn a_canvas_export_is_read_and_its_extra_rows_skipped() {
        let csv = "Student,ID,SIS User ID,Section\n\
                   \"    Points Possible\",,,\n\
                   \"Lovelace, Ada\",77,1001,A\n\
                   \"Student, Test\",78,,A\n\
                   Grace Brewster Hopper,79,1002,A\n";
        let (rows, problems) = read_roster_csv(csv.as_bytes());
        assert!(problems.is_empty(), "{problems:?}");
        let names: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r.student.sid.as_str(),
                    r.student.first_name.as_str(),
                    r.student.last_name.as_str(),
                )
            })
            .collect();
        assert_eq!(
            names,
            [
                ("1001", "Ada", "Lovelace"),
                ("1002", "Grace Brewster", "Hopper")
            ]
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_says_why() {
        let one = |data: &[u8]| {
            messages(&read_roster_csv(data).1)
                .iter()
                .map(|(r, m)| (*r, m.to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(one(b""), [(None, "This file is empty.".to_string())]);
        assert!(
            one(b"\xff\xfe")
                .pop()
                .unwrap()
                .1
                .starts_with("This file isn't UTF-8")
        );
        assert_eq!(one(b"Name,SID\n\"x").pop().unwrap().0, Some(2));
        assert_eq!(
            one(b"SID,Email\n1,a@b.co").pop().unwrap().1,
            "The first row needs First Name, Last Name, and SID column headings \
             (a Canvas gradebook export's Student and SIS User ID work too). \
             Missing: First Name, Last Name."
        );
        assert_eq!(
            one(b"SID,Student ID,Name\n")[0].1,
            "There is more than one Student ID column."
        );
        assert_eq!(
            one(b"Name,SID\n").pop().unwrap().1,
            "This file has column headings but no students."
        );
        let big = vec![b'a'; MAX_ROSTER_BYTES + 1];
        assert!(one(&big)[0].1.starts_with("This file is over 2 MB"));
    }

    #[test]
    fn bad_rows_are_reported_and_left_out() {
        let csv = "Name,SID,Role,Email\n\
                   Ada Lovelace,1,Student,\n\
                   Teach Er,2,Teacher,\n\
                   Too,3,,x@y.co,extra\n\
                   Grace Hopper,,,\n\
                   Alan Turing,5,,bad\n";
        let (rows, problems) = read_roster_csv(csv.as_bytes());
        assert_eq!(rows.len(), 1);
        assert_eq!(
            messages(&problems),
            [
                (
                    Some(3),
                    "The role is \"Teacher\". Only students can be imported, so remove this row or correct its role."
                ),
                (
                    Some(4),
                    "This row has more values than there are column headings. Put quotes around values that contain commas."
                ),
                (Some(5), "Enter an SID."),
                (Some(6), "bad isn't a valid email address."),
            ]
        );
    }

    #[test]
    fn importing_adds_updates_and_leaves_alone() {
        let (_dir, course) = course();
        let first = import(
            &course,
            "First Name,Last Name,SID,Email\nAda,Lovelace,1,ada@x.co\nGrace,Hopper,2,\n",
        );
        assert_eq!(
            (first.added.len(), first.updated.len(), first.unchanged),
            (2, 0, 0)
        );
        let all = students(&course).unwrap();
        assert_eq!(
            all.iter().map(|s| s.sid.as_str()).collect::<Vec<_>>(),
            ["2", "1"]
        );
        assert!(all.iter().all(|s| s.revision == 1));

        // Grace's name changes, Ada's email is kept when the file has none.
        let second = import(
            &course,
            "First Name,Last Name,SID,Email\nAda,Lovelace,1,\nGrace M.,Hopper,2,\nAlan,Turing,3,\n",
        );
        assert_eq!(
            (second.added.len(), second.updated.len(), second.unchanged),
            (1, 1, 1)
        );
        assert_eq!(second.updated[0].before.first_name, "Grace");
        let all = students(&course).unwrap();
        let ada = all.iter().find(|s| s.sid == "1").unwrap();
        assert_eq!((ada.email.as_deref(), ada.revision), (Some("ada@x.co"), 1));
        assert_eq!(all.iter().find(|s| s.sid == "2").unwrap().revision, 2);
        assert_eq!(crate::course_service::events(&course, 0).unwrap().len(), 2);
    }

    #[test]
    fn a_preview_changes_nothing_and_a_stale_fingerprint_is_refused() {
        let (_dir, course) = course();
        let csv = "First Name,Last Name,SID\nAda,Lovelace,1\n";
        let preview = import_roster(&course, csv.as_bytes(), ImportMode::Preview).unwrap();
        assert!(students(&course).unwrap().is_empty());
        assert_eq!(preview.fingerprint.len(), 64);
        add_student(&course, &details("9", "Other", "Person", None)).unwrap();
        // The fingerprint covers the file's effect, not unrelated students.
        let other = import_roster(&course, csv.as_bytes(), ImportMode::Preview).unwrap();
        assert_eq!(other.fingerprint, preview.fingerprint);
        add_student(&course, &details("1", "Ada", "Lovelace", None)).unwrap();
        // Ada now exists, so the file no longer does what the preview said.
        let stale = import_roster(
            &course,
            csv.as_bytes(),
            ImportMode::Apply {
                expected: &preview.fingerprint,
            },
        );
        assert!(
            matches!(stale, Err(RosterError::Conflict(m)) if m == "The roster changed after you reviewed this file.")
        );
        assert_eq!(students(&course).unwrap().len(), 2);
    }

    #[test]
    fn a_file_with_problems_changes_nothing() {
        let (_dir, course) = course();
        let csv = "First Name,Last Name,SID\nAda,Lovelace,1\nBad,Row,\n";
        let preview = import_roster(&course, csv.as_bytes(), ImportMode::Preview).unwrap();
        assert_eq!(preview.added.len(), 1);
        assert_eq!(preview.problems.len(), 1);
        let applied = import_roster(
            &course,
            csv.as_bytes(),
            ImportMode::Apply {
                expected: &preview.fingerprint,
            },
        )
        .unwrap();
        assert_eq!(applied.problems.len(), 1);
        assert!(students(&course).unwrap().is_empty());
    }

    #[test]
    fn repeated_ids_and_emails_in_a_file_are_problems() {
        let (_dir, course) = course();
        add_student(&course, &details("1", "Ada", "Lovelace", Some("ada@x.co"))).unwrap();
        let csv = "First Name,Last Name,SID,Email\n\
                   Ada,Lovelace,1,\n\
                   Again,Lovelace,1,\n\
                   Grace,Hopper,2,ada@x.co\n\
                   Alan,Turing,3,t@x.co\n\
                   Alonzo,Church,4,t@x.co\n";
        let result = import_roster(&course, csv.as_bytes(), ImportMode::Preview).unwrap();
        assert_eq!(
            messages(&result.problems),
            [
                (Some(3), "SID 1 is also on row 2."),
                (Some(4), "Email ada@x.co is also on row 2."),
                (Some(6), "Email t@x.co is also on row 5."),
            ]
        );
    }

    #[test]
    fn two_students_can_trade_emails_in_one_import() {
        let (_dir, course) = course();
        add_student(&course, &details("1", "Ada", "L", Some("a@x.co"))).unwrap();
        add_student(&course, &details("2", "Bo", "M", Some("b@x.co"))).unwrap();
        let done = import(
            &course,
            "First Name,Last Name,SID,Email\nAda,L,1,b@x.co\nBo,M,2,a@x.co\n",
        );
        assert!(done.problems.is_empty());
        let all = students(&course).unwrap();
        assert_eq!(
            all.iter().find(|s| s.sid == "1").unwrap().email.as_deref(),
            Some("b@x.co")
        );
    }

    #[test]
    fn a_new_student_cannot_take_anothers_id_or_email() {
        let (_dir, course) = course();
        let ada = add_student(&course, &details("1", "Ada", "Lovelace", Some("a@x.co"))).unwrap();
        assert_eq!(ada.revision, 1);
        let by_sid = add_student(&course, &details("1", "X", "Y", None)).unwrap_err();
        assert!(
            matches!(by_sid, RosterError::Taken { field: "sid", ref message } if message == "SID 1 already belongs to Ada Lovelace.")
        );
        let by_email = add_student(&course, &details("2", "X", "Y", Some("a@x.co"))).unwrap_err();
        assert!(
            matches!(by_email, RosterError::Taken { field: "email", ref message } if message == "a@x.co already belongs to Ada Lovelace (SID 1).")
        );
        assert_eq!(students(&course).unwrap().len(), 1);
    }

    #[test]
    fn editing_checks_the_revision_and_renames_matched_submissions() {
        let (_dir, course) = course();
        let ada = add_student(&course, &details("1", "Ada", "Lovelace", None)).unwrap();
        course
            .write(|db| {
                db.execute_batch(
                    "INSERT INTO assignments VALUES ('a', 'A', '');
                     INSERT INTO submissions VALUES ('a', 1, '{\"student_name\":\"Ada Lovelace\",\"student_id\":\"1\"}', NULL, 'k1', 0);
                     INSERT INTO submissions VALUES ('a', 2, '{\"student_name\":\"Other\",\"student_id\":\"9\"}', NULL, 'k2', 0);
                     INSERT INTO feedback_jobs VALUES ('a', 1, 1, 'ready', '', NULL, 0);",
                )?;
                Ok(())
            })
            .unwrap();
        let stale = update_student(&course, &ada.id, &details("1", "Ada", "King", None), 7);
        assert!(
            matches!(stale, Err(RosterError::Conflict(m)) if m == "Someone else changed this student while you were editing.")
        );
        let same =
            update_student(&course, &ada.id, &details("1", "Ada", "Lovelace", None), 1).unwrap();
        assert_eq!((same.student.revision, same.renamed), (1, 0));

        let changed =
            update_student(&course, &ada.id, &details("11", "Ada", "King", None), 1).unwrap();
        assert_eq!((changed.student.revision, changed.renamed), (2, 1));
        let (original, status, generation): (String, String, i64) = course
            .read(|db| {
                Ok(db.query_row(
                    "SELECT s.original, f.status, f.generation FROM submissions s \
                     JOIN feedback_jobs f ON f.assignment_id=s.assignment_id AND f.submission_id=s.id \
                     WHERE s.id=1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?)
            })
            .unwrap();
        assert!(
            original.contains("Ada King") && original.contains("\"11\""),
            "{original}"
        );
        assert_eq!((status.as_str(), generation), ("pending", 2));
        let other: String = course
            .read(|db| {
                Ok(
                    db.query_row("SELECT original FROM submissions WHERE id=2", [], |r| {
                        r.get(0)
                    })?,
                )
            })
            .unwrap();
        assert!(other.contains("\"Other\""));

        let missing = update_student(&course, "nope", &details("1", "A", "B", None), 1);
        assert!(
            matches!(missing, Err(RosterError::NotFound(m)) if m == "This student is no longer on the roster.")
        );
        add_student(&course, &details("2", "Bo", "M", None)).unwrap();
        let clash = update_student(&course, &ada.id, &details("2", "Ada", "King", None), 2);
        assert!(matches!(
            clash,
            Err(RosterError::Taken { field: "sid", .. })
        ));
    }

    #[test]
    fn removing_a_student_notes_the_change() {
        let (_dir, course) = course();
        let ada = add_student(&course, &details("1", "Ada", "Lovelace", None)).unwrap();
        remove_student(&course, &ada.id).unwrap();
        assert!(students(&course).unwrap().is_empty());
        assert!(matches!(
            remove_student(&course, &ada.id),
            Err(RosterError::NotFound(_))
        ));
        assert_eq!(crate::course_service::events(&course, 0).unwrap().len(), 2);
    }
}
