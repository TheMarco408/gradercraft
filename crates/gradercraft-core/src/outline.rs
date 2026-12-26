//! An assignment's versions and outline: listing, adding and removing
//! versions, and the outline view the web app shows.
//!
//! The outline view is read from the course database as it is stored; the
//! parts that need the scan pipeline (scan batches in progress, the writing
//! overlay of submissions) are empty for an assignment without submissions,
//! the only kind whose versions can change.

use crate::assignments::{AssignmentError, source_in};
use crate::course::{Course, CourseError};
use crate::qa::{OrderedMap, QaDocument, QaQuestion, parse_qa_markdown};
use rusqlite::OptionalExtension;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Why the questions of an assignment with submissions cannot change.
pub const BOXES_ONLY: &str =
    "This assignment has submissions, so you can move its boxes but not change its questions.";

/// The version labels of a key: its sections, or `[""]` without any.
pub fn outline_versions(document: &QaDocument) -> Vec<String> {
    if document.version_questions.is_empty() {
        vec![String::new()]
    } else {
        document.version_questions.keys().cloned().collect()
    }
}

/// The questions of `version`.
pub fn version_questions<'a>(document: &'a QaDocument, version: &str) -> &'a [QaQuestion] {
    if document.version_questions.is_empty() {
        &document.questions
    } else {
        document
            .version_questions
            .get(version)
            .map_or(&[][..], Vec::as_slice)
    }
}

fn with_versions(document: &QaDocument, by_version: OrderedMap<Vec<QaQuestion>>) -> QaDocument {
    let versions: Vec<String> = by_version.keys().cloned().collect();
    let questions = versions
        .first()
        .and_then(|first| by_version.get(first))
        .cloned()
        .unwrap_or_default();
    QaDocument {
        versions,
        version_questions: by_version,
        questions,
        ..document.clone()
    }
}

/// Add a version; an unversioned answer key becomes version A first. The error
/// message is for the teacher.
pub fn add_version(
    document: &QaDocument,
    label: &str,
    copy_from: Option<&str>,
) -> Result<QaDocument, String> {
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    if label.is_empty()
        || label.chars().count() > 20
        || !label
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
    {
        return Err("Name versions with up to 20 letters, digits, spaces, or dashes.".into());
    }
    let mut by_version = document.version_questions.clone();
    if by_version.is_empty() {
        by_version.insert("A".into(), document.questions.clone());
    }
    if by_version.contains_key(&label) {
        return Err(format!("Version {label} already exists."));
    }
    let copied = match copy_from {
        Some(from) => by_version
            .get(from)
            .cloned()
            .ok_or_else(|| format!("Version {from} does not exist."))?,
        None => Vec::new(),
    };
    by_version.insert(label, copied);
    Ok(with_versions(document, by_version))
}

/// Remove a version; the error message is for the teacher.
pub fn remove_version(document: &QaDocument, label: &str) -> Result<QaDocument, String> {
    if !document.version_questions.contains_key(label) {
        return Err(format!("Version {label} does not exist."));
    }
    if document.version_questions.len() == 1 {
        return Err("An assignment needs at least one version.".into());
    }
    let kept = OrderedMap(
        document
            .version_questions
            .iter()
            .filter(|(key, _)| key.as_str() != label)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    );
    Ok(with_versions(document, kept))
}

/// Each version's graded question ids, grouped by parent question.
pub fn question_structure(document: &QaDocument) -> Vec<(String, Vec<Vec<String>>)> {
    outline_versions(document)
        .into_iter()
        .map(|version| {
            let groups = version_questions(document, &version)
                .iter()
                .map(|question| {
                    std::iter::once(question.id.clone())
                        .chain(question.subquestions.iter().map(|part| part.id.clone()))
                        .collect()
                })
                .collect();
            (version, groups)
        })
        .collect()
}

/// Questions and parts whose wording now sits at another position (grades and
/// boxes are tied to positions). Returns the new labels ("Question 2",
/// "Question 1b", with the version), empty when nothing moved.
pub fn moved_questions(before: &QaDocument, after: &QaDocument) -> Vec<String> {
    moved_questions_in(before, after, &outline_versions(after))
}

/// [`moved_questions`], looking only at `versions`.
pub(crate) fn moved_questions_in(
    before: &QaDocument,
    after: &QaDocument,
    versions: &[String],
) -> Vec<String> {
    fn items(document: &QaDocument, version: &str) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for (number, question) in version_questions(document, version).iter().enumerate() {
            found.push((format!("{}", number + 1), question.prompt.clone()));
            for (index, part) in question.subquestions.iter().enumerate().take(26) {
                let letter = char::from(b'a' + index as u8);
                found.push((format!("{}{letter}", number + 1), part.prompt.clone()));
            }
        }
        found
            .into_iter()
            .map(|(label, prompt)| {
                let prompt = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
                (label, prompt.to_lowercase())
            })
            .collect()
    }
    let before_versions = outline_versions(before);
    let mut moved = Vec::new();
    for version in outline_versions(after) {
        if !before_versions.contains(&version) || !versions.contains(&version) {
            continue;
        }
        let old: Vec<String> = items(before, &version)
            .into_iter()
            .map(|(_, p)| p)
            .collect();
        for (index, (label, prompt)) in items(after, &version).into_iter().enumerate() {
            if prompt.is_empty() || old.get(index) == Some(&prompt) {
                continue;
            }
            if old.contains(&prompt) {
                let suffix = if version.is_empty() {
                    String::new()
                } else {
                    format!(" (version {version})")
                };
                moved.push(format!("Question {label}{suffix}"));
            }
        }
    }
    moved
}

/// A box on a template page: the page (from 1) and `[x, y, width, height]`
/// as fractions of the page.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct RegionBox {
    pub page: i64,
    pub bbox: [f64; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutlinePart {
    pub title: String,
    pub points: crate::qa::Points,
    pub boxes: Vec<RegionBox>,
    pub id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutlineQuestion {
    pub title: String,
    pub points: crate::qa::Points,
    pub boxes: Vec<RegionBox>,
    pub id: Option<String>,
    pub parts: Vec<OutlinePart>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outline {
    pub questions: Vec<OutlineQuestion>,
    pub name_box: Option<RegionBox>,
    pub id_box: Option<RegionBox>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TemplateInfo {
    pub filename: String,
    pub sha256: String,
    pub page_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutlineLock {
    pub scope: &'static str,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AreaCheck {
    pub status: String,
    pub reasons: Vec<String>,
    pub error: Option<String>,
}

/// Where students' writing lies on the template: what the overlay image is
/// made from, and how many papers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WritingOverlay {
    pub revision: String,
    pub submissions: i64,
}

/// The papers of one version: how many, how many a roster could still match,
/// and how many answers are graded per question.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersionSubmissions {
    pub count: i64,
    pub rematchable: i64,
    pub graded: std::collections::BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecutFailure {
    pub submission_id: i64,
    pub student_name: String,
    pub error: String,
}

/// Answers being cropped again from moved boxes: `None` when nothing is
/// pending or failed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecutStatus {
    pub done: i64,
    pub remaining: i64,
    pub failures: Vec<RecutFailure>,
}

/// Names the overlay image's algorithm, so a change to it makes new images.
const OVERLAY_SIGNATURE: &str = "gradercraft-writing-overlay-1";

/// The file name of a template made from the answer key; `""` for an
/// assignment without versions.
pub(crate) fn generated_filename(version: &str) -> String {
    if version.is_empty() {
        "template.pdf".into()
    } else {
        format!("template-{version}.pdf")
    }
}

/// Whether GraderCraft made the PDF that `regions` (a stored region map) is
/// drawn on from the answer key, rather than the teacher uploading it. A
/// template saved before that was recorded is told apart by the name generated
/// ones get.
pub(crate) fn made_from_key(version: &str, regions: &Value) -> bool {
    let source = &regions["source"];
    source["generated"].as_bool().unwrap_or_else(|| {
        source["filename"].as_str() == Some(generated_filename(version).as_str())
    })
}

/// The contract's `AssignmentOutline`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AssignmentOutline {
    pub version: String,
    pub versions: Vec<String>,
    pub versions_with_template: Vec<String>,
    pub versions_with_regions: Vec<String>,
    /// The versions printed from a PDF the teacher uploaded. The PDF made from
    /// the answer key is not what their students get.
    pub versions_with_own_pdf: Vec<String>,
    pub template: Option<TemplateInfo>,
    pub outline: Outline,
    pub revision: String,
    pub lock: Option<OutlineLock>,
    pub writing: Option<WritingOverlay>,
    pub submissions: Option<VersionSubmissions>,
    pub recut: Option<RecutStatus>,
    pub style_id: Option<String>,
    pub area_check: Option<AreaCheck>,
    pub unchecked_versions: Vec<String>,
    pub can_find_areas: bool,
}

/// What the stored template regions of a version say.
struct Regions {
    template: String,
    raw: String,
    value: Value,
}

pub(crate) fn region_box(raw: &Value) -> Option<RegionBox> {
    let object = raw.as_object()?;
    let page = object
        .get("page")
        .and_then(Value::as_i64)
        .unwrap_or(1)
        .max(1);
    let numbers: Vec<f64> = object
        .get("bbox")?
        .as_array()?
        .iter()
        .map(|v| v.as_f64())
        .collect::<Option<_>>()?;
    let bbox: [f64; 4] = numbers.try_into().ok()?;
    Some(RegionBox { page, bbox })
}

impl Regions {
    fn info(&self) -> TemplateInfo {
        let source = &self.value["source"];
        TemplateInfo {
            filename: source["filename"].as_str().unwrap_or_default().to_string(),
            sha256: source["sha256"].as_str().unwrap_or_default().to_string(),
            page_count: source["pages"].as_i64().unwrap_or(0).max(0),
        }
    }

    /// Whether this version's PDF was uploaded by the teacher.
    fn is_own_pdf(&self, version: &str) -> bool {
        !made_from_key(version, &self.value)
    }

    fn question_count(&self) -> usize {
        self.value["questions"].as_array().map_or(0, Vec::len)
    }

    /// The boxes of each mapped question: its own, then its continuations.
    fn segments(&self, question_id: &str) -> Vec<RegionBox> {
        let Some(list) = self.value["questions"].as_array() else {
            return Vec::new();
        };
        for (index, raw) in list.iter().enumerate() {
            let number = raw["number"].as_i64().unwrap_or(index as i64 + 1);
            let id = raw["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map_or_else(|| format!("q{number}"), str::to_string);
            if id != question_id {
                continue;
            }
            let Some(first) = region_box(raw) else {
                return Vec::new();
            };
            let mut found = vec![first];
            if let Some(more) = raw["continuations"].as_array() {
                found.extend(more.iter().filter_map(region_box));
            }
            return found;
        }
        Vec::new()
    }
}

fn outline_for(questions: &[QaQuestion], regions: Option<&Regions>) -> Outline {
    let boxes = |id: &str| regions.map(|r| r.segments(id)).unwrap_or_default();
    Outline {
        questions: questions
            .iter()
            .map(|question| OutlineQuestion {
                id: Some(question.id.clone()),
                title: question.prompt.clone(),
                points: question.points,
                boxes: if question.subquestions.is_empty() {
                    boxes(&question.id)
                } else {
                    Vec::new()
                },
                parts: question
                    .subquestions
                    .iter()
                    .map(|part| OutlinePart {
                        id: Some(part.id.clone()),
                        title: part.prompt.clone(),
                        points: part.points,
                        boxes: boxes(&part.id),
                    })
                    .collect(),
            })
            .collect(),
        name_box: regions.and_then(|r| region_box(&r.value["fields"]["name"])),
        id_box: regions.and_then(|r| region_box(&r.value["fields"]["student_id"])),
    }
}

/// Why an assignment's outline cannot change now, if it cannot: submissions
/// fix its questions, and answers still being cropped from new boxes fix it
/// whole; so do scans being processed.
pub fn outline_lock(
    course: &Course,
    assignment_id: &str,
) -> Result<Option<OutlineLock>, CourseError> {
    let processing = crate::scans::is_processing(course, assignment_id).map_err(|e| match e {
        crate::scans::ScanError::Course(e) => e,
        other => CourseError::Corrupt(other.to_string()),
    })?;
    if processing {
        return Ok(Some(OutlineLock {
            scope: "outline",
            reason: "Wait for scans to finish processing before changing the outline.".into(),
        }));
    }
    course.read(|db| {
        let remaining: i64 = db.query_row(
            "SELECT coalesce(sum(status = 'pending'), 0) FROM recuts WHERE assignment_id=?1",
            [assignment_id],
            |row| row.get(0),
        )?;
        if remaining > 0 {
            return Ok(Some(OutlineLock {
                scope: "outline",
                reason:
                    "Wait for answers to be cropped from the new boxes before changing the outline."
                        .into(),
            }));
        }
        let (total, imported): (i64, i64) = db.query_row(
            "SELECT count(*), coalesce(sum(source_key NOT LIKE 'scan-%'), 0)
             FROM submissions WHERE assignment_id=?1",
            [assignment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if imported > 0 {
            return Ok(Some(OutlineLock {
                scope: "outline",
                reason: "Submissions that did not come from a class scan have boxes of their own, \
                         so this outline can't change."
                    .into(),
            }));
        }
        Ok((total > 0).then(|| OutlineLock {
            scope: "questions",
            reason: BOXES_ONLY.into(),
        }))
    })
}

/// The outline of `version` (the first when `None`) of an assignment.
pub fn assignment_outline(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
) -> Result<AssignmentOutline, AssignmentError> {
    let lock = outline_lock(course, assignment_id)?;
    // The key, its answer areas and their status are read in one transaction.
    // Read apart, a key saved in between gave the questions of the old key
    // with the areas of the new one.
    course.read(|db| Ok(outline_now(db, assignment_id, version, lock)))?
}

/// [`assignment_outline`], from what one transaction sees.
fn outline_now(
    db: &rusqlite::Connection,
    assignment_id: &str,
    version: Option<&str>,
    lock: Option<OutlineLock>,
) -> Result<AssignmentOutline, AssignmentError> {
    let text = source_in(db, assignment_id)?.ok_or(AssignmentError::NotFound)?;
    let document = parse_qa_markdown(&text)?;
    let versions = outline_versions(&document);
    let version = match version {
        None => versions[0].clone(),
        Some("") if versions != [String::new()] => versions[0].clone(),
        Some(version) if versions.iter().any(|v| v == version) => version.to_string(),
        Some(_) => {
            return Err(AssignmentError::Invalid(
                "Choose an available assignment version.".into(),
            ));
        }
    };
    let stored = || -> Result<_, CourseError> {
        let mut statement =
            db.prepare("SELECT version, template, regions FROM outlines WHERE assignment_id=?1")?;
        let rows = statement.query_map([assignment_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut outlines: Vec<(String, Regions)> = Vec::new();
        for row in rows {
            let (key, template, raw) = row?;
            let value = serde_json::from_str(&raw)
                .map_err(|e| CourseError::Corrupt(format!("An outline could not be read: {e}")))?;
            outlines.push((
                key,
                Regions {
                    template,
                    raw,
                    value,
                },
            ));
        }
        let style: Option<String> = db
            .query_row(
                "SELECT style_id FROM assignment_styles WHERE assignment_id=?1",
                [assignment_id],
                |row| row.get(0),
            )
            .optional()?;
        let mut statement = db.prepare(
            "SELECT version, status, reasons, error FROM area_checks WHERE assignment_id=?1",
        )?;
        let rows = statement.query_map([assignment_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?;
        let mut checks: Vec<(String, AreaCheck)> = Vec::new();
        for row in rows {
            let (key, status, reasons, error) = row?;
            let reasons = serde_json::from_str(&reasons).unwrap_or_default();
            checks.push((
                key,
                AreaCheck {
                    status,
                    reasons,
                    error,
                },
            ));
        }
        let submissions = version_submissions(db, assignment_id, &version)?;
        let recut = recut_status(db, assignment_id)?;
        let sources = submission_sources(db, assignment_id, &version)?;
        Ok((outlines, style, checks, submissions, recut, sources))
    };
    let (outlines, style_id, checks, submissions, recut, sources) = stored()?;
    let stored = outlines
        .iter()
        .find(|(key, _)| *key == version)
        .map(|(_, regions)| regions);
    let mut with_template: Vec<String> = outlines.iter().map(|(key, _)| key.clone()).collect();
    with_template.sort();
    let mut with_own_pdf: Vec<String> = outlines
        .iter()
        .filter(|(key, regions)| regions.is_own_pdf(key))
        .map(|(key, _)| key.clone())
        .collect();
    with_own_pdf.sort();
    let mut with_regions: Vec<String> = outlines
        .iter()
        .filter(|(_, regions)| regions.question_count() > 0)
        .map(|(key, _)| key.clone())
        .collect();
    with_regions.sort();
    let revision = hex(&Sha256::digest(
        format!("{text}\0{}", stored.map_or("", |r| r.raw.as_str())).as_bytes(),
    ));
    let unchecked = versions
        .iter()
        .filter(|item| {
            checks.iter().any(|(key, check)| {
                key == *item && matches!(check.status.as_str(), "finding" | "unchecked")
            })
        })
        .cloned()
        .collect();
    Ok(AssignmentOutline {
        outline: outline_for(version_questions(&document, &version), stored),
        template: stored.map(Regions::info),
        revision,
        can_find_areas: stored.is_some_and(|r| !r.template.is_empty()) && lock.is_none(),
        lock,
        writing: stored.and_then(|regions| writing_for(&regions.template, &sources)),
        submissions,
        recut,
        style_id,
        area_check: checks
            .iter()
            .find(|(key, _)| *key == version)
            .map(|(_, check)| check.clone()),
        unchecked_versions: unchecked,
        versions_with_template: with_template,
        versions_with_regions: with_regions,
        versions_with_own_pdf: with_own_pdf,
        versions,
        version,
    })
}

/// The papers of a version (`version_submissions`), `None` without any.
fn version_submissions(
    db: &rusqlite::Connection,
    assignment_id: &str,
    version: &str,
) -> Result<Option<VersionSubmissions>, CourseError> {
    let mut statement = db.prepare(
        "SELECT json_extract(original, '$.student_name'), json_extract(original, '$.name_confidence')
         FROM submissions WHERE assignment_id=?1 AND coalesce(version, '')=?2",
    )?;
    let students: Vec<(Option<String>, Option<f64>)> = statement
        .query_map([assignment_id, version], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    if students.is_empty() {
        return Ok(None);
    }
    let mut statement = db.prepare(
        "SELECT answers.question_id, count(*) FROM answers JOIN submissions
         ON submissions.assignment_id=answers.assignment_id AND submissions.id=answers.submission_id
         WHERE answers.assignment_id=?1 AND coalesce(submissions.version, '')=?2
         AND json_extract(answers.value, '$.points_awarded') IS NOT NULL
         GROUP BY answers.question_id",
    )?;
    let graded = statement
        .query_map([assignment_id, version], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    let roster: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM students)", [], |row| {
        row.get(0)
    })?;
    // A name typed by hand has no match confidence.
    let by_hand = students
        .iter()
        .filter(|(name, confidence)| {
            name.as_deref().is_some_and(|n| !n.is_empty()) && confidence.is_none()
        })
        .count() as i64;
    let count = students.len() as i64;
    Ok(Some(VersionSubmissions {
        count,
        rematchable: if roster { count - by_hand } else { 0 },
        graded,
    }))
}

/// Crops done, waiting and failed (`recut_status`).
fn recut_status(
    db: &rusqlite::Connection,
    assignment_id: &str,
) -> Result<Option<RecutStatus>, CourseError> {
    let (done, remaining): (i64, i64) = db.query_row(
        "SELECT coalesce(sum(status = 'done'), 0), coalesce(sum(status = 'pending'), 0)
         FROM recuts WHERE assignment_id=?1",
        [assignment_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut statement = db.prepare(
        "SELECT recuts.submission_id, coalesce(json_extract(submissions.original, '$.student_name'), ''),
         recuts.error FROM recuts JOIN submissions
         ON submissions.assignment_id=recuts.assignment_id AND submissions.id=recuts.submission_id
         WHERE recuts.assignment_id=?1 AND recuts.status = 'failed' ORDER BY recuts.submission_id",
    )?;
    let failures: Vec<RecutFailure> = statement
        .query_map([assignment_id], |row| {
            Ok(RecutFailure {
                submission_id: row.get(0)?,
                student_name: row.get(1)?,
                error: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(
        (remaining > 0 || !failures.is_empty()).then_some(RecutStatus {
            done,
            remaining,
            failures,
        }),
    )
}

/// The scanned PDFs of a version's papers, sorted (`submission_sources`).
pub(crate) fn submission_sources(
    db: &rusqlite::Connection,
    assignment_id: &str,
    version: &str,
) -> Result<Vec<String>, CourseError> {
    let mut statement = db.prepare(
        "SELECT json_extract(original, '$.source_pdf') FROM submissions
         WHERE assignment_id=?1 AND coalesce(version, '')=?2",
    )?;
    let mut sources: Vec<String> = statement
        .query_map([assignment_id, version], |row| {
            row.get::<_, Option<String>>(0)
        })?
        .filter_map(|row| row.transpose())
        .collect::<Result<_, _>>()?;
    sources.retain(|source| !source.is_empty());
    sources.sort();
    Ok(sources)
}

/// The overlay's revision, `None` without papers (`writing_for`).
pub(crate) fn writing_for(template: &str, sources: &[String]) -> Option<WritingOverlay> {
    if sources.is_empty() {
        return None;
    }
    let mut key = format!("{OVERLAY_SIGNATURE}\0{template}");
    for source in sources {
        key.push('\0');
        key.push_str(source);
    }
    Some(WritingOverlay {
        revision: hex(&Sha256::digest(key.as_bytes())),
        submissions: sources.len() as i64,
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "---\ntitle: T\n---\n\n- (4 points) One\n  - **Correct**\n    - a\n\n- (6 points) Two\n  - **Correct**\n    - b\n";

    #[test]
    fn an_unversioned_key_becomes_version_a_when_a_version_is_added() {
        let document = parse_qa_markdown(ONE).unwrap();
        assert_eq!(outline_versions(&document), [String::new()]);
        let updated = add_version(&document, "  B  ", None).unwrap();
        assert_eq!(updated.versions, ["A", "B"]);
        assert_eq!(updated.questions.len(), 2);
        assert!(updated.version_questions.get("B").unwrap().is_empty());
        let copied = add_version(&document, "B", Some("A")).unwrap();
        assert_eq!(copied.version_questions.get("B").unwrap().len(), 2);
    }

    /// A key and its status are saved together again and again while the
    /// outline is read: every outline must hold a pair saved together.
    #[test]
    fn an_outline_is_never_half_old() {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        let save = |source: &str, status: &str| {
            course
                .write(|db| {
                    db.execute("DELETE FROM area_checks", [])?;
                    db.execute("UPDATE assignments SET source=?1", [source])?;
                    db.execute(
                        "INSERT INTO area_checks SELECT id, '', ?1, '[]', NULL FROM assignments",
                        [status],
                    )?;
                    Ok(())
                })
                .unwrap();
        };
        let id = crate::assignments::create(&course, ONE).unwrap().id;
        let shorter = ONE.split("\n- (6 points)").next().unwrap();
        save(ONE, "unchecked");
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..100 {
                    save(shorter, "checked");
                    save(ONE, "unchecked");
                }
                done.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                let read = assignment_outline(&course, &id, None).unwrap();
                let status = read.area_check.unwrap().status;
                let expected = if status == "checked" { 1 } else { 2 };
                assert_eq!(read.outline.questions.len(), expected, "{status}");
            }
        });
    }

    #[test]
    fn bad_version_names_and_copies_are_refused() {
        let document = parse_qa_markdown(ONE).unwrap();
        let bad = "Name versions with up to 20 letters, digits, spaces, or dashes.";
        assert_eq!(add_version(&document, "", None).unwrap_err(), bad);
        assert_eq!(add_version(&document, "a/b", None).unwrap_err(), bad);
        assert_eq!(
            add_version(&document, &"x".repeat(21), None).unwrap_err(),
            bad
        );
        assert_eq!(
            add_version(&document, "A", None).unwrap_err(),
            "Version A already exists."
        );
        assert_eq!(
            add_version(&document, "B", Some("Z")).unwrap_err(),
            "Version Z does not exist."
        );
    }

    #[test]
    fn a_version_is_removed_unless_it_is_the_last() {
        let document = parse_qa_markdown(ONE).unwrap();
        let two = add_version(&document, "B", Some("A")).unwrap();
        let one = remove_version(&two, "A").unwrap();
        assert_eq!(one.versions, ["B"]);
        assert_eq!(one.questions.len(), 2);
        assert_eq!(
            remove_version(&one, "B").unwrap_err(),
            "An assignment needs at least one version."
        );
        assert_eq!(
            remove_version(&one, "Q").unwrap_err(),
            "Version Q does not exist."
        );
    }

    #[test]
    fn the_structure_groups_parts_under_their_question() {
        let document = parse_qa_markdown(ONE).unwrap();
        assert_eq!(
            question_structure(&document),
            [(
                String::new(),
                vec![vec!["q1".to_string()], vec!["q2".to_string()]]
            )]
        );
    }

    #[test]
    fn a_question_that_swapped_places_is_moved_but_rewording_is_not() {
        let before = parse_qa_markdown(ONE).unwrap();
        let swapped = parse_qa_markdown(
            "---\ntitle: T\n---\n\n- (6 points) Two\n  - **Correct**\n    - b\n\n- (4 points) One\n  - **Correct**\n    - a\n",
        )
        .unwrap();
        assert_eq!(
            moved_questions(&before, &swapped),
            ["Question 1", "Question 2"]
        );
        let reworded = parse_qa_markdown(&ONE.replace("One", "Uno")).unwrap();
        assert!(moved_questions(&before, &reworded).is_empty());
        assert!(moved_questions(&before, &before).is_empty());
    }
}
