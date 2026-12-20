//! How an assignment's scans split: its pages per student,
//! whether a new scan splits on its own, and whether clean splits are
//! checked.
//!
//! The settings are JSON in the course database's `assignment_scan` table.

use crate::assignments::{AssignmentError, record_event, source};
use crate::course::{Course, CourseError};
use crate::course_checks;
use crate::course_service;
use crate::outline::outline_versions;
use crate::pdf::PdfDocument;
use crate::qa::{parse_qa_markdown, quoted};
use regex::Regex;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

/// The most pages per student a teacher may enter (as many as a template may have).
pub const MAX_PAGES_PER_STUDENT: i64 = 100;

#[derive(Debug, thiserror::Error)]
pub enum ScanSetupError {
    #[error("Assignment not found.")]
    NotFound,
    /// The request cannot be used (422).
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Course(#[from] CourseError),
    #[error("{0}")]
    Other(String),
}

impl From<AssignmentError> for ScanSetupError {
    fn from(e: AssignmentError) -> Self {
        match e {
            AssignmentError::NotFound => Self::NotFound,
            AssignmentError::Course(e) => Self::Course(e),
            other => Self::Other(other.to_string()),
        }
    }
}

impl From<course_checks::SettingsError> for ScanSetupError {
    fn from(e: course_checks::SettingsError) -> Self {
        Self::Other(e.to_string())
    }
}

impl From<rusqlite::Error> for ScanSetupError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(CourseError::Database(e))
    }
}

/// `AssignmentScanSettings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanSettings {
    pub split_automatically: bool,
    pub check_splits: Option<String>,
    pub pages_per_student: BTreeMap<String, i64>,
}

impl Default for ScanSettings {
    fn default() -> Self {
        Self {
            split_automatically: true,
            check_splits: None,
            pages_per_student: BTreeMap::new(),
        }
    }
}

impl ScanSettings {
    /// What the stored JSON says, or the defaults when it is not valid.
    fn from_json(text: &str) -> Self {
        #[derive(Deserialize)]
        struct Stored {
            #[serde(default = "yes")]
            split_automatically: bool,
            #[serde(default)]
            check_splits: Option<String>,
            #[serde(default)]
            pages_per_student: BTreeMap<String, i64>,
        }
        fn yes() -> bool {
            true
        }
        let valid = |s: &Stored| {
            s.check_splits
                .as_deref()
                .is_none_or(|c| matches!(c, "always" | "skip_when_clean"))
                && s.pages_per_student
                    .values()
                    .all(|n| (1..=MAX_PAGES_PER_STUDENT).contains(n))
        };
        match serde_json::from_str::<Stored>(text) {
            Ok(s) if valid(&s) => Self {
                split_automatically: s.split_automatically,
                check_splits: s.check_splits,
                pages_per_student: s.pages_per_student,
            },
            _ => Self::default(),
        }
    }
}

/// How one version's pages per student are known (`VersionPages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionPages {
    pub version: String,
    pub template_pages: Option<i64>,
    pub generated: bool,
    pub pages_per_student: Option<i64>,
    pub pages: Option<i64>,
}

/// The contract's `ScanSetup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScanSetup {
    pub versions: Vec<VersionPages>,
    pub split_automatically: bool,
    pub check_splits: Option<String>,
    pub course_check_splits: String,
    pub pages: Option<i64>,
    pub reason: String,
}

/// The fields to change. Outer `None`: not given. `check_splits: Some(None)`
/// follows the course again; a version mapped to `None` uses its template's
/// count.
#[derive(Debug, Clone, Default)]
pub struct ScanSetupUpdate {
    /// `Some(None)` is a `null` the caller must refuse.
    pub split_automatically: Option<Option<bool>>,
    pub check_splits: Option<Option<String>>,
    /// `Some(None)` is a `null` the caller must refuse.
    pub pages_per_student: Option<Option<BTreeMap<String, Option<i64>>>>,
}

/// Why a new scan waits for the teacher, or the pages per submission to
/// start with (`SplitPlan`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitPlan {
    pub pages: Option<i64>,
    pub reason: String,
}

fn pages_text(count: i64) -> String {
    if count == 1 {
        "1 page".into()
    } else {
        format!("{count} pages")
    }
}

fn version_name(version: &str) -> String {
    if version.is_empty() {
        "the assignment".into()
    } else {
        format!("version {version}")
    }
}

/// How a new scan of a `page_count`-page scan starts: split by itself, or
/// why not (`plan_automatic_split`). `pages` is each version's count in
/// order.
pub fn plan_automatic_split(pages: &[(String, Option<i64>)], enabled: bool) -> SplitPlan {
    let ask = |reason: String| SplitPlan {
        pages: None,
        reason,
    };
    if !enabled {
        return ask("Splitting on its own is turned off for this assignment.".into());
    }
    if pages.is_empty() || pages.iter().any(|(_, count)| count.is_none()) {
        let missing: Vec<String> = pages
            .iter()
            .filter(|(_, count)| count.is_none())
            .map(|(version, _)| version_name(version))
            .collect();
        if pages.len() > 1 && !missing.is_empty() {
            return ask(format!(
                "Add a template for {} so GraderCraft knows its pages per student.",
                missing.join(", ")
            ));
        }
        return ask("Add a template so GraderCraft knows the pages per student.".into());
    }
    let mut counts: Vec<i64> = pages.iter().filter_map(|(_, count)| *count).collect();
    counts.sort_unstable();
    counts.dedup();
    if counts.len() > 1 {
        let listed: Vec<String> = pages
            .iter()
            .filter_map(|(version, count)| {
                count.map(|count| format!("{}: {}", version_name(version), pages_text(count)))
            })
            .collect();
        return ask(format!(
            "The versions print on different numbers of pages ({}).",
            listed.join(", ")
        ));
    }
    SplitPlan {
        pages: Some(counts[0]),
        reason: String::new(),
    }
}

/// Why a scan can't be cut every `count` pages on its own, or `None`.
pub fn not_whole_number(page_count: i64, count: i64) -> Option<String> {
    (count > 0 && page_count % count != 0).then(|| {
        format!(
            "This scan has {}, which is not a whole number of {count}-page submissions.",
            pages_text(page_count)
        )
    })
}

fn label() -> &'static Regex {
    static LABEL: OnceLock<Regex> = OnceLock::new();
    LABEL.get_or_init(|| {
        Regex::new(r"^\s*\d+[A-Za-z]?\.\s+\(\s*\d+(?:\.\d+)?\s*pts?\s*\)").expect("label")
    })
}

/// True when GraderCraft printed this PDF: its "3.  (10 pts)" labels.
/// A file that cannot be read is not.
pub fn made_by_gradercraft(pdf: &[u8]) -> bool {
    let Ok(document) = PdfDocument::open(pdf.to_vec()) else {
        return false;
    };
    (0..document.page_count()).any(|page| {
        let mut lines: BTreeMap<usize, String> = BTreeMap::new();
        for word in document.page_words(page).unwrap_or_default() {
            let line = lines.entry(word.line).or_default();
            line.push_str(&word.text);
            line.push(' ');
        }
        lines.values().any(|line| label().is_match(line))
    })
}

/// Whether the course asset `template` (`assets/<sha256>.pdf`) is one
/// GraderCraft printed. Assets are named by their content, so the answer is
/// kept per name and each template is read once.
pub(crate) fn template_made_by_gradercraft(course: &Course, template: &str) -> bool {
    static SEEN: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Default::default);
    if let Some(found) = seen
        .lock()
        .ok()
        .and_then(|seen| seen.get(template).copied())
    {
        return found;
    }
    let Some(bytes) = template
        .strip_prefix("assets/")
        .and_then(|name| course_service::asset(course, name))
        .and_then(|path| std::fs::read(path).ok())
    else {
        // Missing for now: not remembered, so a restored file is read.
        return false;
    };
    let found = made_by_gradercraft(&bytes);
    if let Ok(mut seen) = seen.lock() {
        if seen.len() >= 256 {
            seen.clear();
        }
        seen.insert(template.to_string(), found);
    }
    found
}

/// The scan settings of an assignment; the defaults when never set.
pub fn settings(course: &Course, assignment_id: &str) -> Result<ScanSettings, CourseError> {
    let stored: Option<String> = course.read(|db| {
        Ok(db
            .query_row(
                "SELECT settings FROM assignment_scan WHERE assignment_id=?1",
                [assignment_id],
                |row| row.get(0),
            )
            .optional()?)
    })?;
    Ok(stored
        .map(|text| ScanSettings::from_json(&text))
        .unwrap_or_default())
}

fn save_settings(
    course: &Course,
    assignment_id: &str,
    updated: &ScanSettings,
) -> Result<(), ScanSetupError> {
    let text = serde_json::to_string(updated).expect("settings serialize");
    course.write(|db| {
        let found = db
            .query_row(
                "SELECT 1 FROM assignments WHERE id=?1",
                [assignment_id],
                |_| Ok(()),
            )
            .optional()?;
        if found.is_none() {
            return Ok(Err(ScanSetupError::NotFound));
        }
        db.execute(
            "INSERT INTO assignment_scan VALUES (?1, ?2) \
             ON CONFLICT (assignment_id) DO UPDATE SET settings=excluded.settings",
            [assignment_id, &text],
        )?;
        record_event(db, assignment_id, "assignment")?;
        Ok(Ok(()))
    })?
}

/// Each version's pages per student, as scans will use them.
fn version_pages(
    course: &Course,
    assignment_id: &str,
    overrides: &BTreeMap<String, i64>,
) -> Result<Vec<VersionPages>, ScanSetupError> {
    let document = parse_qa_markdown(&source(course, assignment_id)?)
        .map_err(|e| ScanSetupError::Other(e.to_string()))?;
    let versions = outline_versions(&document);
    let rows: Vec<(String, String, String)> = course.read(|db| {
        let mut statement =
            db.prepare("SELECT version, template, regions FROM outlines WHERE assignment_id=?1")?;
        let rows = statement.query_map([assignment_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    })?;
    let mut result = Vec::new();
    for version in versions {
        let stored = rows.iter().find(|(key, _, _)| *key == version);
        let template = stored.map(|(_, template, _)| template.as_str());
        let template_pages = stored.and_then(|(_, template, regions)| {
            let regions: Value = serde_json::from_str(regions).ok()?;
            let pages = regions["source"]["pages"].as_i64().filter(|n| *n != 0)?;
            (!template.is_empty()).then_some(pages)
        });
        // Any stored template counts, with a page count or not.
        let generated = template
            .filter(|template| !template.is_empty())
            .is_some_and(|template| template_made_by_gradercraft(course, template));
        let stated = overrides.get(&version).copied();
        result.push(VersionPages {
            // A generated template's count is exact; a stored number no longer applies.
            pages_per_student: if generated { None } else { stated },
            pages: if generated {
                template_pages
            } else {
                stated.or(template_pages)
            },
            template_pages,
            generated,
            version,
        });
    }
    Ok(result)
}

/// How an assignment's scans split now (`setup`).
pub fn scan_setup(course: &Course, assignment_id: &str) -> Result<ScanSetup, ScanSetupError> {
    let found = course.read(|db| {
        Ok(db
            .query_row(
                "SELECT 1 FROM assignments WHERE id=?1",
                [assignment_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    })?;
    if !found {
        return Err(ScanSetupError::NotFound);
    }
    let current = settings(course, assignment_id)?;
    let versions = version_pages(course, assignment_id, &current.pages_per_student)?;
    let mut counts: Vec<Option<i64>> = versions.iter().map(|item| item.pages).collect();
    counts.sort_unstable();
    counts.dedup();
    // Planned for a scan of any whole number of submissions.
    let common = if counts.len() == 1 { counts[0] } else { None };
    let reason = plan_automatic_split(
        &versions
            .iter()
            .map(|item| (item.version.clone(), item.pages))
            .collect::<Vec<_>>(),
        current.split_automatically,
    )
    .reason;
    Ok(ScanSetup {
        split_automatically: current.split_automatically,
        check_splits: current.check_splits,
        course_check_splits: course_checks::checks(course)?.check_splits,
        pages: common,
        reason,
        versions,
    })
}

/// How a new scan of the assignment starts: the pages each student has, or
/// why it waits for the teacher.
pub fn split_plan(course: &Course, assignment_id: &str) -> Result<SplitPlan, ScanSetupError> {
    let setup = scan_setup(course, assignment_id)?;
    Ok(SplitPlan {
        pages: setup.pages.filter(|_| setup.reason.is_empty()),
        reason: setup.reason,
    })
}

/// Whether a clean split goes straight on to create submissions: the
/// assignment's own choice, else the course's.
pub fn skips_clean_checks(course: &Course, assignment_id: &str) -> Result<bool, ScanSetupError> {
    let choice = match settings(course, assignment_id)?.check_splits {
        Some(choice) => choice,
        None => course_checks::checks(course)?.check_splits,
    };
    Ok(choice == "skip_when_clean")
}

/// Change how an assignment's scans split, then say how they do now.
pub fn set_scan_setup(
    course: &Course,
    assignment_id: &str,
    update: &ScanSetupUpdate,
) -> Result<ScanSetup, ScanSetupError> {
    // The assignment must exist before anything else is said about the request.
    source(course, assignment_id)?;
    let mut changed = settings(course, assignment_id)?;
    if let Some(split) = &update.split_automatically {
        changed.split_automatically = split.ok_or_else(|| {
            ScanSetupError::Invalid("Choose whether new scans split on their own.".into())
        })?;
    }
    if let Some(given) = &update.pages_per_student {
        let given = given.as_ref().ok_or_else(|| {
            ScanSetupError::Invalid("Give the pages per student for each version.".into())
        })?;
        let known = version_pages(course, assignment_id, &changed.pages_per_student)?;
        let mut pages = changed.pages_per_student.clone();
        for (version, count) in given {
            let Some(item) = known.iter().find(|item| item.version == *version) else {
                return Err(ScanSetupError::Invalid(format!(
                    "This assignment has no version {}.",
                    quoted(version)
                )));
            };
            match count {
                Some(_) if item.generated => {
                    return Err(ScanSetupError::Invalid(
                        "GraderCraft made this template, so it already knows its pages per student."
                            .into(),
                    ));
                }
                Some(count) if !(1..=MAX_PAGES_PER_STUDENT).contains(count) => {
                    return Err(ScanSetupError::Invalid(format!(
                        "Enter 1 to {MAX_PAGES_PER_STUDENT} pages per student."
                    )));
                }
                Some(count) => {
                    pages.insert(version.clone(), *count);
                }
                None => {
                    pages.remove(version);
                }
            }
        }
        changed.pages_per_student = pages;
    }
    if let Some(choice) = &update.check_splits {
        changed.check_splits = choice.clone();
    }
    save_settings(course, assignment_id, &changed)?;
    scan_setup(course, assignment_id)
}

#[cfg(test)]
mod tests;
