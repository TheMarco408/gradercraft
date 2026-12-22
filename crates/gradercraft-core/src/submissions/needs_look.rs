//! What a person should look at before an assignment is handed back: one list
//! of every doubt GraderCraft has about its papers, answers and grades.
//!
//! The list is worked out from the stored papers each time it is asked for, so
//! it is never out of date and nothing has to be marked as done: an entry goes
//! away when its cause does. The rules live here and not in the web app, so
//! every page that says whether an assignment is ready uses the same ones.
//!
//! An entry's text never holds a student's name or ID. The interface adds the
//! student itself, and leaves them out while grading is anonymous.

use super::key_change::{graded_by_key, saved_answers};
use super::paper_boxes::{Source, source};
use super::{
    Answer, MARKED_CHOICE, READ_ROUGHLY, SourceSegment, SubmissionDocument, SubmissionError,
    corrupt, read,
};
use crate::ai_work::tag::AiTag;
use crate::canvas::grades::id_key;
use crate::course::Course;
use crate::crop::Regions;
use crate::qa::parse_qa_markdown;
use crate::qa::question_types::QuestionType;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// An AI's grade, or a name or ID, is doubted under this many percent.
const SURE_ENOUGH: f64 = 80.0;
/// A reading of an answer is doubted under this many percent.
const READ_WELL_ENOUGH: f64 = 60.0;
/// A student ID with fewer letters and digits was probably read wrong.
const SHORTEST_ID: usize = 5;
/// One zero is ordinary; a paper with only zeros needs this many to stand out.
const ZEROS_TO_DOUBT: usize = 2;
/// How people write that they left an answer empty.
const BLANK_WORDS: [&str; 8] = ["", "none", "n/a", "na", "null", "-", "—", "–"];

/// How serious an entry is, the most serious first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    High,
    Medium,
    Low,
}

/// Why something needs a look. The order is the one entries of the same paper
/// are listed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LookReason {
    OwnPaper,
    PagesMissing,
    VersionUnknown,
    NoStudentId,
    OffRoster,
    RegradeOpen,
    Unreadable,
    AiUnconfirmed,
    OddStudentId,
    NoName,
    IdentityUnsure,
    ReadingUnsure,
    AllZero,
    KeyChanged,
    PageMoved,
    NoPaper,
    EmptyAnswer,
    NoPlace,
    Ungraded,
}

impl LookReason {
    /// How serious this reason is.
    pub fn severity(self) -> Severity {
        match self {
            Self::OwnPaper
            | Self::PagesMissing
            | Self::VersionUnknown
            | Self::NoStudentId
            | Self::OffRoster
            | Self::RegradeOpen
            | Self::Unreadable
            | Self::AiUnconfirmed => Severity::High,
            Self::OddStudentId
            | Self::NoName
            | Self::IdentityUnsure
            | Self::ReadingUnsure
            | Self::AllZero
            | Self::KeyChanged
            | Self::PageMoved
            | Self::NoPaper => Severity::Medium,
            Self::EmptyAnswer | Self::NoPlace | Self::Ungraded => Severity::Low,
        }
    }
}

/// One thing to look at (the contract's `NeedsLook`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NeedsLook {
    pub reason: LookReason,
    pub severity: Severity,
    /// Why, in plain words, without the student's name or ID.
    pub detail: String,
    /// The paper; `None` for a student on the roster who has none.
    pub submission_id: Option<i64>,
    /// The answers it is about, in the key's order; empty when it is about the
    /// whole paper or its student.
    pub question_ids: Vec<String>,
    pub student_name: String,
    pub student_id: String,
}

/// One paper with everything its checks need.
struct Paper<'a> {
    id: i64,
    version: Option<String>,
    document: SubmissionDocument,
    answers: Vec<Answer>,
    /// The boxes this paper was cut by; `None` without an outline.
    regions: Option<&'a Regions>,
    /// Its answers are still being cut again after a box or a page moved, so
    /// where they were cut from is about to change.
    recut_waiting: bool,
}

/// What the checks need to know about the assignment and the course.
struct Checks<'a> {
    has_versions: bool,
    /// The IDs on the class list, as [`id_key`] writes them.
    roster: &'a HashSet<String>,
    /// Answers whose latest grade the key gave, as (paper, question id).
    by_key: &'a HashSet<(i64, String)>,
}

/// Collects the entries of one paper.
struct Found<'a> {
    paper: &'a Paper<'a>,
    entries: Vec<NeedsLook>,
}

impl Found<'_> {
    /// Note a doubt about the whole paper (no `questions`) or some answers.
    fn add(&mut self, reason: LookReason, questions: &[&str], detail: impl Into<String>) {
        self.entries.push(NeedsLook {
            reason,
            severity: reason.severity(),
            detail: detail.into(),
            submission_id: Some(self.paper.id),
            question_ids: questions.iter().map(ToString::to_string).collect(),
            student_name: self.paper.document.student_name.trim().to_string(),
            student_id: self.paper.document.student_id.trim().to_string(),
        });
    }
}

/// "1 answer is", "3 answers are".
fn answers_are(count: usize) -> String {
    match count {
        1 => "1 answer is".into(),
        _ => format!("{count} answers are"),
    }
}

/// The printed pages the paper does not have.
///
/// A paper whose last page is missing and has no box on it is not noticed:
/// nothing that is stored tells it from a complete one.
fn missing_pages(paper: &Paper<'_>) -> BTreeSet<i64> {
    // The student's own sheets are none of the printed pages.
    let own_paper = paper.document.paper_boxes.as_ref();
    let Some(regions) = paper
        .regions
        .filter(|_| !own_paper.is_some_and(|boxes| boxes.own_paper))
    else {
        return BTreeSet::new();
    };
    let printed = &paper.document.printed_pages;
    if !printed.is_empty() {
        return (1..=regions.pages as i64)
            .filter(|&page| !printed.iter().any(|&there| i64::from(there) == page))
            .collect();
    }
    if paper.recut_waiting {
        return BTreeSet::new();
    }
    // Pages go by position here. A box whose page is not there was not cut, so
    // its answer has no segment on that page.
    let segments = segments(&paper.document);
    regions
        .questions
        .iter()
        // A box drawn on this paper replaces the printed ones.
        .filter(|(question, _)| source(own_paper, question) == Source::Printed)
        .flat_map(|(question, boxes)| {
            let cut = segments.get(question.as_str()).copied().unwrap_or_default();
            boxes
                .iter()
                .map(|region| region.page)
                .filter(|&page| !cut.iter().any(|segment| segment.page_number == page))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Where each answer of a paper was cut from, by question id.
fn segments(document: &SubmissionDocument) -> HashMap<&str, &[SourceSegment]> {
    document
        .questions
        .iter()
        .map(|question| {
            (
                question.question_id.as_str(),
                question.source_segments.as_slice(),
            )
        })
        .collect()
}

/// The checks of one paper: its pages, its student, then its answers.
fn check_paper(paper: &Paper<'_>, checks: &Checks<'_>) -> Vec<NeedsLook> {
    let mut found = Found {
        paper,
        entries: Vec::new(),
    };
    if let Some(boxes) = &paper.document.paper_boxes
        && boxes.unchecked
    {
        found.add(
            LookReason::OwnPaper,
            &[],
            "This paper does not look like the printed assignment. Show where its answers are.",
        );
    }
    let missing: Vec<String> = missing_pages(paper).iter().map(i64::to_string).collect();
    match missing.as_slice() {
        [] => {}
        [page] => found.add(
            LookReason::PagesMissing,
            &[],
            format!("Page {page} is missing from this paper."),
        ),
        pages => found.add(
            LookReason::PagesMissing,
            &[],
            format!("Pages {} are missing from this paper.", pages.join(", ")),
        ),
    }
    if checks.has_versions && paper.version.is_none() {
        found.add(
            LookReason::VersionUnknown,
            &[],
            "GraderCraft could not tell which version this paper is.",
        );
    }
    check_student(&mut found, checks);
    check_answers(&mut found, checks);
    found.entries
}

/// Whether the paper's student is known and can be right.
fn check_student(found: &mut Found<'_>, checks: &Checks<'_>) {
    let document = &found.paper.document;
    let id = document.student_id.trim();
    let name = document.student_name.trim();
    let mut odd = false;
    if id.is_empty() {
        found.add(
            LookReason::NoStudentId,
            &[],
            "This paper has no student ID.",
        );
    } else if !checks.roster.is_empty() {
        // The class list decides, however short its IDs are.
        if !checks.roster.contains(&id_key(id)) {
            found.add(
                LookReason::OffRoster,
                &[],
                "The student ID is not on the class roster.",
            );
        }
    } else if id.chars().filter(|c| c.is_alphanumeric()).count() < SHORTEST_ID {
        odd = true;
        found.add(
            LookReason::OddStudentId,
            &[],
            format!("The student ID has fewer than {SHORTEST_ID} letters or digits."),
        );
    }
    if name.is_empty() {
        found.add(LookReason::NoName, &[], "This paper has no student name.");
    }
    // A person's choice clears both percentages, so only what the computer read
    // or matched is doubted here.
    let unsure = |text: &str, sure: Option<f64>| {
        sure.filter(|&percent| !text.is_empty() && percent < SURE_ENOUGH)
    };
    let parts: Vec<String> = [
        ("name", unsure(name, document.name_confidence)),
        (
            "student ID",
            unsure(id, document.id_confidence).filter(|_| !odd),
        ),
    ]
    .into_iter()
    .filter_map(|(what, percent)| Some(format!("{what} {:.0}%", percent?)))
    .collect();
    if !parts.is_empty() {
        found.add(
            LookReason::IdentityUnsure,
            &[],
            format!(
                "GraderCraft is not sure who this is ({}).",
                parts.join(", ")
            ),
        );
    }
}

/// Whether each answer was read and graded well enough to hand back.
fn check_answers(found: &mut Found<'_>, checks: &Checks<'_>) {
    let paper = found.paper;
    // A reading's percentage is kept with the paper as it was first read.
    let read_at_first: HashMap<&str, _> = paper
        .document
        .questions
        .iter()
        .map(|question| (question.question_id.as_str(), question))
        .collect();
    let segments = segments(&paper.document);
    let (mut ungraded, mut no_place): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    let mut scores = Vec::new();
    for answer in &paper.answers {
        let question = answer.question.id.as_str();
        let tag = AiTag::find(&answer.analysis).map(|(tag, _)| tag);
        let unreviewed = tag.as_ref().filter(|tag| !tag.reviewed());
        let graded = answer.points_awarded.is_some() || !answer.rubric_labels.is_empty();
        // Whoever graded it saw the answer, so how it was read no longer matters.
        let seen = graded
            && unreviewed.is_none()
            && !checks.by_key.contains(&(paper.id, question.to_string()));

        // The percentage counts only while the answer still has that reading.
        let percent = read_at_first.get(question).and_then(|first| {
            first.response_confidence.filter(|_| {
                first.response_text == answer.response_text
                    && first.response_source == answer.response_source
            })
        });
        let text = answer.response_text.trim().to_lowercase();
        let blank = BLANK_WORDS.contains(&text.as_str());
        let badly_read = percent.is_some_and(|percent| percent < READ_WELL_ENOUGH);
        let rough = answer.response_source.as_deref() == Some(READ_ROUGHLY);
        // Without AI nothing reads handwriting. Such an answer has no text, but
        // that does not mean the student left it empty.
        let was_read = !text.is_empty() || answer.response_source.is_some();
        let written = answer.question.question_type == QuestionType::FreeResponse
            && answer.response_source.as_deref() != Some(MARKED_CHOICE);
        if seen {
            // Nothing to doubt about the reading.
        } else if blank && badly_read {
            found.add(
                LookReason::Unreadable,
                &[question],
                "This answer could not be read.",
            );
        } else if badly_read || rough {
            found.add(
                LookReason::ReadingUnsure,
                &[question],
                match percent.filter(|_| badly_read) {
                    Some(percent) => {
                        format!("This answer may be read wrong ({percent:.0}% sure).")
                    }
                    None => "This answer may be read wrong.".into(),
                },
            );
        } else if blank && was_read && written {
            found.add(
                LookReason::EmptyAnswer,
                &[question],
                "This answer looks empty.",
            );
        }

        if let Some(percent) = unreviewed.and_then(|tag| tag.confidence)
            && graded
            && f64::from(percent) < SURE_ENOUGH
        {
            found.add(
                LookReason::AiUnconfirmed,
                &[question],
                format!("AI gave this grade, {percent}% sure, and nobody confirmed it."),
            );
        }
        let rubric = &answer.question.rubric;
        let item_gone = answer
            .rubric_labels
            .iter()
            .any(|label| !rubric.iter().any(|option| option.label == *label));
        if answer.key_changed || item_gone {
            found.add(
                LookReason::KeyChanged,
                &[question],
                "This grade was given before the answer key changed.",
            );
        }
        if answer.page_changed {
            found.add(
                LookReason::PageMoved,
                &[question],
                "A page of this paper was moved after this answer was graded.",
            );
        }
        // A box without a picture is a missing page, which is said once above.
        let has_box = paper.regions.is_some_and(|regions| {
            regions
                .questions
                .iter()
                .any(|(id, boxes)| id == question && !boxes.is_empty())
        });
        if !has_box && segments.get(question).is_none_or(|cut| cut.is_empty()) {
            no_place.push(question);
        }
        if !graded {
            ungraded.push(question);
        }
        if let Some(points) = answer.points_awarded
            && answer.question.possible_points > 0.0
        {
            scores.push(points);
        }
    }
    if scores.len() >= ZEROS_TO_DOUBT && scores.iter().all(|&points| points == 0.0) {
        found.add(
            LookReason::AllZero,
            &[],
            format!(
                "All {} graded questions scored 0. Check the paper's version and pages.",
                scores.len()
            ),
        );
    }
    if !no_place.is_empty() {
        let detail = format!(
            "{} without a place on the page.",
            answers_are(no_place.len())
        );
        found.add(LookReason::NoPlace, &no_place, detail);
    }
    if !ungraded.is_empty() {
        let detail = format!("{} not graded yet.", answers_are(ungraded.len()));
        found.add(LookReason::Ungraded, &ungraded, detail);
    }
}

/// A student on the class list.
struct Listed {
    sid: String,
    name: String,
}

/// A name as names are compared: one space between words, no capitals.
fn name_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The students on the roster who have no paper. A paper with a student's name
/// counts as theirs even without the ID, unless two students share that name.
fn without_paper(roster: &[Listed], papers: &[Paper<'_>]) -> Vec<NeedsLook> {
    let ids: HashSet<String> = papers
        .iter()
        .map(|paper| id_key(&paper.document.student_id))
        .collect();
    let names: HashSet<String> = papers
        .iter()
        .map(|paper| name_key(&paper.document.student_name))
        .filter(|name| !name.is_empty())
        .collect();
    let mut namesakes: HashMap<String, usize> = HashMap::new();
    for student in roster {
        *namesakes.entry(name_key(&student.name)).or_default() += 1;
    }
    roster
        .iter()
        .filter(|student| {
            let name = name_key(&student.name);
            !ids.contains(&id_key(&student.sid))
                && !(names.contains(&name) && namesakes.get(&name) == Some(&1))
        })
        .map(|student| NeedsLook {
            reason: LookReason::NoPaper,
            severity: LookReason::NoPaper.severity(),
            detail: "This student is on the roster but has no submission. \
                     They may have been absent."
                .into(),
            submission_id: None,
            question_ids: Vec::new(),
            student_name: student.name.clone(),
            student_id: student.sid.clone(),
        })
        .collect()
}

/// Everything in an assignment that needs a look: the most serious first, then
/// by student, then in the order of the questions. Empty while there are no
/// papers, when a whole class without one would only be noise.
pub fn needs_look(course: &Course, assignment_id: &str) -> Result<Vec<NeedsLook>, SubmissionError> {
    Ok(look_report(course, assignment_id)?.entries)
}

/// The list of [`needs_look`] with the facts about the papers that the
/// "ready to hand back" check needs from the same read.
pub(super) struct LookReport {
    pub entries: Vec<NeedsLook>,
    /// How many saved answers the papers have in all.
    pub answers: usize,
    /// Each paper as (paper, student name, student ID), by paper number.
    pub papers: Vec<(i64, String, String)>,
}

/// Works out [`needs_look`] and counts what it looked at.
pub(super) fn look_report(
    course: &Course,
    assignment_id: &str,
) -> Result<LookReport, SubmissionError> {
    // All in one read, so a change saved meanwhile cannot give half a list.
    read(course, |db| {
        let source: Option<String> = db
            .query_row(
                "SELECT source FROM assignments WHERE id=?1",
                [assignment_id],
                |row| row.get(0),
            )
            .optional()?;
        let source =
            source.ok_or_else(|| SubmissionError::NotFound("Assignment not found.".into()))?;
        let regions = outlines(db, assignment_id)?;
        let papers = papers(db, assignment_id, &regions)?;
        if papers.is_empty() {
            return Ok(LookReport {
                entries: Vec::new(),
                answers: 0,
                papers: Vec::new(),
            });
        }
        let key = parse_qa_markdown(&source).map_err(|e| SubmissionError::Invalid(e.message))?;
        let roster = roster(db)?;
        let checks = Checks {
            has_versions: key.version_questions.len() > 1,
            roster: &roster
                .iter()
                .map(|student| id_key(&student.sid))
                .filter(|id| !id.is_empty())
                .collect(),
            by_key: &graded_by_key(db, assignment_id)?,
        };
        let regrades = open_regrades(db, assignment_id)?;
        let mut entries = Vec::new();
        for paper in &papers {
            let mut found = check_paper(paper, &checks);
            let mut asked = Found {
                paper,
                entries: Vec::new(),
            };
            for question in regrades.get(&paper.id).into_iter().flatten() {
                asked.add(
                    LookReason::RegradeOpen,
                    &[question],
                    "A regrade was requested and is still open.",
                );
            }
            found.append(&mut asked.entries);
            // Question ids do not sort as they are printed ("q10" is before
            // "q2"), so their place on the paper is used.
            let place = |entry: &NeedsLook| {
                let first = entry.question_ids.first()?;
                paper.answers.iter().position(|a| a.question.id == *first)
            };
            found.sort_by_key(|entry| (place(entry), entry.reason));
            entries.append(&mut found);
        }
        entries.append(&mut without_paper(&roster, &papers));
        // This sort keeps the order of equal entries, so the one above stands.
        entries.sort_by_cached_key(|entry| {
            (
                entry.severity,
                name_key(&entry.student_name),
                entry.submission_id,
            )
        });
        Ok(LookReport {
            entries,
            answers: papers.iter().map(|paper| paper.answers.len()).sum(),
            papers: papers
                .iter()
                .map(|paper| {
                    (
                        paper.id,
                        paper.document.student_name.trim().to_string(),
                        paper.document.student_id.trim().to_string(),
                    )
                })
                .collect(),
        })
    })
}

// ----- Reading what the checks need -----

/// The boxes of each version that has an outline.
fn outlines(
    db: &Connection,
    assignment_id: &str,
) -> Result<BTreeMap<String, Regions>, SubmissionError> {
    let mut statement =
        db.prepare("SELECT version, regions FROM outlines WHERE assignment_id=?1")?;
    let rows = statement.query_map([assignment_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut found = BTreeMap::new();
    for row in rows {
        let (version, regions) = row?;
        let regions = serde_json::from_str(&regions).map_err(corrupt)?;
        found.insert(version, Regions::from_json(&regions));
    }
    Ok(found)
}

/// Every paper of the assignment with its answers.
fn papers<'a>(
    db: &Connection,
    assignment_id: &str,
    regions: &'a BTreeMap<String, Regions>,
) -> Result<Vec<Paper<'a>>, SubmissionError> {
    let mut answers: HashMap<i64, Vec<Answer>> = HashMap::new();
    for (_, answer) in saved_answers(db, assignment_id)? {
        answers
            .entry(answer.submission_id)
            .or_default()
            .push(answer);
    }
    let mut statement = db.prepare(
        "SELECT id, version, original, EXISTS (SELECT 1 FROM recuts r
             WHERE r.assignment_id = s.assignment_id AND r.submission_id = s.id
             AND r.status = 'pending')
         FROM submissions s WHERE assignment_id=?1 ORDER BY id",
    )?;
    let rows = statement.query_map([assignment_id], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, bool>(3)?,
        ))
    })?;
    let mut found = Vec::new();
    for row in rows {
        let (id, version, original, recut_waiting) = row?;
        found.push(Paper {
            id,
            // An assignment without versions keeps its outline under "".
            regions: regions.get(version.as_deref().unwrap_or_default()),
            version,
            document: serde_json::from_str(&original).map_err(corrupt)?,
            answers: answers.remove(&id).unwrap_or_default(),
            recut_waiting,
        });
    }
    Ok(found)
}

/// The class list, with each student's whole name.
fn roster(db: &Connection) -> Result<Vec<Listed>, SubmissionError> {
    let mut statement =
        db.prepare("SELECT sid, trim(first_name || ' ' || last_name) FROM students")?;
    let rows = statement.query_map([], |row| {
        Ok(Listed {
            sid: row.get(0)?,
            name: row.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The questions with an open regrade request, by paper.
fn open_regrades(
    db: &Connection,
    assignment_id: &str,
) -> Result<HashMap<i64, Vec<String>>, SubmissionError> {
    let mut statement = db.prepare(
        "SELECT submission_id, question_id FROM regrade_requests
         WHERE assignment_id=?1 AND status='open' ORDER BY id",
    )?;
    let rows = statement.query_map([assignment_id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut found: HashMap<i64, Vec<String>> = HashMap::new();
    for row in rows {
        let (paper, question) = row?;
        found.entry(paper).or_default().push(question);
    }
    Ok(found)
}

#[cfg(test)]
#[path = "needs_look_tests.rs"]
pub(super) mod tests;
