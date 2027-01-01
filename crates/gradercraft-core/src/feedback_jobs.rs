//! The feedback PDF jobs of a course: one row per submission in
//! `feedback_jobs`, made by a grade change and worked off in the background.
//!
//! Each change gives the row a new generation, and the PDF of generation `n`
//! is `feedback/<assignment>/<submission>/<n>.pdf` in the course's data
//! folder. A PDF being made for an older generation never marks a newer one
//! ready.

use crate::course::{Course, CourseError};
use crate::feedback_pdf::feedback_pdf;
use crate::submissions::{self, SubmissionDocument, SubmissionError, asset_path, queue_feedback};
use regex::Regex;
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::collections::HashSet;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// One submission's feedback PDF job (the contract's `FeedbackJob`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FeedbackJob {
    pub assignment_id: String,
    pub submission_id: i64,
    pub generation: i64,
    /// `pending`, `running`, `ready` or `failed`.
    pub status: String,
    pub error: String,
    pub artifact: Option<String>,
    /// Earliest time to render, in seconds since 1970.
    pub not_before: f64,
}

/// Every job of the course.
pub fn jobs(course: &Course) -> Result<Vec<FeedbackJob>, CourseError> {
    course.read(|db| {
        let mut statement = db.prepare(
            "SELECT assignment_id, submission_id, generation, status, error, artifact, not_before
             FROM feedback_jobs",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(FeedbackJob {
                assignment_id: row.get(0)?,
                submission_id: row.get(1)?,
                generation: row.get(2)?,
                status: row.get(3)?,
                error: row.get(4)?,
                artifact: row.get(5)?,
                not_before: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

fn folder(course: &Course) -> PathBuf {
    course.root().join(".gradercraft")
}

/// At start: PDFs that were being made begin again.
pub fn prepare(course: &Course) -> Result<(), CourseError> {
    course.write(|db| {
        db.execute(
            "UPDATE feedback_jobs SET status='pending' WHERE status='running'",
            [],
        )?;
        Ok(())
    })
}

/// Whether the course has PDFs still to be made: any that wait for their
/// turn, and any marked as being made.
pub fn unfinished(course: &Course) -> Result<(bool, bool), CourseError> {
    course.read(|db| {
        let any = |status: &str| {
            db.query_row(
                "SELECT EXISTS (SELECT 1 FROM feedback_jobs WHERE status=?1)",
                [status],
                |row| row.get(0),
            )
        };
        Ok((any("pending")?, any("running")?))
    })
}

/// Make the one PDF that has waited longest, if one is due. Returns whether
/// there was one. A PDF that cannot be made is recorded as failed, with why.
pub fn make_next(course: &Course) -> Result<bool, CourseError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let due: Option<(String, i64, i64)> = course.read(|db| {
        Ok(db
            .query_row(
                "SELECT assignment_id, submission_id, generation FROM feedback_jobs
                 WHERE status='pending' AND not_before <= ?1 ORDER BY not_before LIMIT 1",
                [now],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?)
    })?;
    let Some((assignment_id, submission_id, generation)) = due else {
        return Ok(false);
    };
    let key = (&assignment_id, submission_id, generation);
    let started = course.write(|db| {
        Ok(db.execute(
            "UPDATE feedback_jobs SET status='running'
             WHERE assignment_id=?1 AND submission_id=?2 AND generation=?3 AND status='pending'",
            key,
        )?)
    })?;
    if started == 0 {
        return Ok(true);
    }
    let artifact = format!("feedback/{assignment_id}/{submission_id}/{generation}.pdf");
    let made = catch_unwind(AssertUnwindSafe(|| {
        make(course, &assignment_id, submission_id, &artifact)
    }))
    .unwrap_or_else(|_| Err("Making this PDF stopped unexpectedly.".into()));
    let (status, error, artifact) = match made {
        Ok(()) => ("ready", String::new(), Some(artifact)),
        Err(error) => ("failed", error, None),
    };
    course.write(|db| {
        db.execute(
            "UPDATE feedback_jobs SET status=?4, error=?5, artifact=?6
             WHERE assignment_id=?1 AND submission_id=?2 AND generation=?3",
            (key.0, key.1, key.2, status, &error, &artifact),
        )?;
        db.execute(
            "INSERT INTO events (assignment_id, submission_id, question_id, revision, kind)
             VALUES (?1, ?2, '', ?3, 'feedback')",
            (key.0, key.1, generation.to_string()),
        )?;
        Ok(())
    })?;
    // The newer PDF is recorded: only now do the older ones go.
    if artifact.is_some() {
        prune(course, &assignment_id, submission_id, generation);
    }
    Ok(true)
}

fn make(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    artifact: &str,
) -> Result<(), String> {
    let paper =
        submissions::document(course, assignment_id, submission_id).map_err(|e| e.to_string())?;
    if paper.source_pdf.is_empty() {
        return Err("This submission has no source PDF. Its grade is saved.".into());
    }
    let source = asset_path(course, &paper.source_pdf)
        .ok_or("This submission's scanned PDF is missing. Its grade is saved.")?;
    let source = std::fs::read(source).map_err(|e| e.to_string())?;
    let pdf = feedback_pdf(&source, &paper).map_err(|e| e.to_string())?;
    let path = folder(course).join(artifact);
    let parent = path.parent().ok_or("The feedback folder is missing.")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let staging = path.with_extension("tmp");
    std::fs::write(&staging, pdf)
        .and_then(|()| std::fs::rename(&staging, &path))
        .map_err(|e| e.to_string())
}

/// Delete one paper's PDFs older than `generation`. One that cannot go now
/// (open in a reader on Windows) goes after the next.
fn prune(course: &Course, assignment_id: &str, submission_id: i64, generation: i64) {
    let papers = folder(course)
        .join("feedback")
        .join(assignment_id)
        .join(submission_id.to_string());
    for entry in std::fs::read_dir(papers).into_iter().flatten().flatten() {
        let path = entry.path();
        let number = path
            .extension()
            .is_some_and(|kind| kind == "pdf")
            .then(|| path.file_stem()?.to_str()?.parse::<i64>().ok())
            .flatten();
        let file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if file && number.is_some_and(|number| number < generation) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Make a paper's PDF again.
pub fn retry(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<(), SubmissionError> {
    submissions::document(course, assignment_id, submission_id)?;
    Ok(course.write(|db| queue_feedback(db, assignment_id, submission_id))?)
}

/// Letters that may be in a file name on every system, joined by "_".
fn file_stem(text: &str) -> String {
    static OTHER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^\w.\- ]+").expect("file name regex"));
    let kept = OTHER.replace_all(text, "");
    let joined = kept.split_whitespace().collect::<Vec<_>>().join("_");
    match joined.trim_matches(['.', '_']) {
        "" => "student".into(),
        stem => stem.into(),
    }
}

/// "Li_Ann_77" for Ann Li, so a folder of them sorts by family name.
fn student_stem(paper: &SubmissionDocument) -> String {
    let id = paper.student_id.trim();
    let parts: Vec<&str> = paper.student_name.split_whitespace().collect();
    let name = match parts.split_last() {
        None => {
            return file_stem(if id.is_empty() { "unidentified" } else { id });
        }
        Some((last, [])) => (*last).to_string(),
        Some((last, first)) => format!("{last}_{}", first.join("_")),
    };
    if id.is_empty() {
        file_stem(&name)
    } else {
        file_stem(&format!("{name}_{id}"))
    }
}

/// A paper's finished feedback PDF, and the name to save it under.
pub fn finished(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<(PathBuf, String), SubmissionError> {
    let artifact: Option<String> = course.read(|db| {
        Ok(db
            .query_row(
                "SELECT artifact FROM feedback_jobs
                 WHERE assignment_id=?1 AND submission_id=?2 AND status='ready'",
                (assignment_id, submission_id),
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    })?;
    let path = artifact
        .map(|artifact| folder(course).join(artifact))
        .filter(|path| path.is_file())
        .ok_or_else(|| {
            SubmissionError::Conflict(format!(
                "The feedback PDF for submission {submission_id} is not ready yet."
            ))
        })?;
    let paper = submissions::document(course, assignment_id, submission_id)?;
    Ok((path, format!("{}.pdf", student_stem(&paper))))
}

/// A file that is deleted when this is dropped.
#[derive(Debug)]
pub struct TemporaryFile(PathBuf);

impl TemporaryFile {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The finished feedback PDFs of these papers in one ZIP file, and the name
/// to save it under.
pub fn archive(
    course: &Course,
    assignment_id: &str,
    papers: &[i64],
) -> Result<(TemporaryFile, String), SubmissionError> {
    let assignment = course
        .assignments()?
        .into_iter()
        .find(|item| item.id == assignment_id)
        .ok_or_else(|| SubmissionError::NotFound("Assignment not found.".into()))?;
    let title = match assignment.title.trim() {
        "" => "Assignment",
        title => title,
    };
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    let mut used = HashSet::new();
    for &paper in papers.iter().filter(|paper| seen.insert(**paper)) {
        let (path, name) = finished(course, assignment_id, paper)?;
        let stem = name.trim_end_matches(".pdf");
        let name = std::iter::once(stem.to_string())
            .chain((2..).map(|count| format!("{stem}_{count}")))
            .find(|name| used.insert(name.clone()))
            .unwrap_or_default();
        files.push((path, format!("{name}.pdf")));
    }
    let name = format!("gradercraft-{}.zip", uuid::Uuid::new_v4().simple());
    let made = TemporaryFile(std::env::temp_dir().join(name));
    write_zip(made.path(), &files).map_err(|e| SubmissionError::Failed(e.to_string()))?;
    Ok((made, format!("{title} feedback.zip")))
}

fn write_zip(path: &Path, files: &[(PathBuf, String)]) -> Result<(), zip::result::ZipError> {
    let file = std::fs::File::create_new(path)?;
    let mut archive = zip::ZipWriter::new(std::io::BufWriter::new(file));
    // The PDFs' pictures are compressed already.
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (path, name) in files {
        archive.start_file(name.as_str(), stored)?;
        std::io::copy(&mut std::fs::File::open(path)?, &mut archive)?;
    }
    archive.finish()?.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe_and_sort_by_family_name() {
        let stem = |name: &str, id: &str| {
            student_stem(&SubmissionDocument {
                student_name: name.into(),
                student_id: id.into(),
                ..SubmissionDocument::default()
            })
        };
        assert_eq!(stem("Ann Marie Li", "77"), "Li_Ann_Marie_77");
        assert_eq!(stem("Zoë", ""), "Zoë");
        assert_eq!(stem("", "77"), "77");
        assert_eq!(stem("", ""), "unidentified");
        assert_eq!(stem("../../etc/passwd", ""), "etcpasswd");
        assert_eq!(stem("???", ""), "student");
    }

    #[test]
    fn jobs_are_read_as_stored() {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        assert!(jobs(&course).unwrap().is_empty());
        course
            .write(|db| {
                db.execute_batch(
                    "INSERT INTO assignments VALUES ('a', 'A', '');
                     INSERT INTO submissions VALUES ('a', 1, '', NULL, 'scan-1', 0);
                     INSERT INTO feedback_jobs VALUES ('a', 1, 2, 'ready', '', 'feedback/a-1.pdf', 0);",
                )?;
                Ok(())
            })
            .unwrap();
        let found = jobs(&course).unwrap();
        assert_eq!(
            found,
            vec![FeedbackJob {
                assignment_id: "a".into(),
                submission_id: 1,
                generation: 2,
                status: "ready".into(),
                error: String::new(),
                artifact: Some("feedback/a-1.pdf".into()),
                not_before: 0.0,
            }]
        );
    }

    #[test]
    fn a_pdf_is_made_once_due_replaces_the_older_one_and_says_why_it_cannot() {
        use crate::submissions::publish;
        use std::collections::HashMap;
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        let key = "---\ntitle: Quiz\n---\n\n- (2 points) One\n  - **Correct**\n    - a\n";
        course
            .write(|db| {
                db.execute("INSERT INTO assignments VALUES ('a', 'Quiz', ?1)", [key])?;
                Ok(())
            })
            .unwrap();
        let scan = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../samples/Course Assignment Scan/student-pdfs/submission-0002.pdf"
        );
        let source =
            crate::template::add_asset(&course, &std::fs::read(scan).unwrap(), "pdf").unwrap();
        let add = |name: &str, source: &str| {
            let paper = SubmissionDocument {
                student_name: name.into(),
                source_pdf: source.into(),
                ..SubmissionDocument::default()
            };
            publish(&course, "a", paper, &HashMap::new(), name).unwrap()
        };
        let (ann, bo) = (add("Ann Li", &source), add("Bo Li", ""));
        assert!(!make_next(&course).unwrap());
        assert!(matches!(
            finished(&course, "a", ann),
            Err(SubmissionError::Conflict(_))
        ));
        retry(&course, "a", ann).unwrap();
        retry(&course, "a", bo).unwrap();
        assert_eq!(unfinished(&course).unwrap(), (true, false));
        // A grade was just saved: more may follow.
        assert!(!make_next(&course).unwrap());
        let due = || {
            course
                .write(|db| Ok(db.execute("UPDATE feedback_jobs SET not_before=0", [])?))
                .unwrap();
            while make_next(&course).unwrap() {}
        };
        due();
        let (first, name) = finished(&course, "a", ann).unwrap();
        assert_eq!(name, "Li_Ann.pdf");
        let failed = jobs(&course)
            .unwrap()
            .into_iter()
            .find(|j| j.submission_id == bo);
        let failed = failed.unwrap();
        // A PDF that failed waits for nobody.
        assert_eq!(unfinished(&course).unwrap(), (false, false));
        assert_eq!(
            (failed.status.as_str(), failed.error.as_str()),
            (
                "failed",
                "This submission has no source PDF. Its grade is saved."
            )
        );
        retry(&course, "a", ann).unwrap();
        due();
        let (second, _) = finished(&course, "a", ann).unwrap();
        assert!(second.is_file() && !first.exists());

        let (zip, name) = archive(&course, "a", &[ann, ann]).unwrap();
        assert_eq!(name, "Quiz feedback.zip");
        let mut read = zip::ZipArchive::new(std::fs::File::open(zip.path()).unwrap()).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read.by_index(0).unwrap().name().unwrap(), "Li_Ann.pdf");
        let path = zip.path().to_path_buf();
        drop(read);
        drop(zip);
        assert!(!path.exists());
        assert!(archive(&course, "a", &[ann, bo]).is_err());
    }
}
