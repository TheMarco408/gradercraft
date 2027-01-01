//! Start next term: a new, empty course that keeps an old course's setup.
//!
//! Copied: each chosen assignment as [`copy_assignment`] copies it, under its
//! own title; the course's styles and course-level settings (default points,
//! checks); and every asset those name, into the new course's own assets, so
//! the new course shows them after the old one is deleted.
//!
//! Not copied: roster, scans, submissions, answers, grades, comments, history,
//! receipts, feedback, regrade requests, question assignments, staff, sharing,
//! graders, accounts, Canvas links and posts.

use crate::assignments::{AssignmentError, copy_assignment};
use crate::course::{Assignment, Course, CourseError};
use crate::template::refresh_generated;
use regex::Regex;
use rusqlite::types::ValueRef;
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

/// Course settings that move to the next term (`CourseChecks` and
/// `CoursePoints`). Only these: a later course-specific setting (a link to an
/// outside course, say) must not move by default.
const CARRIED_SETTINGS: [&str; 6] = [
    "answer_areas",
    "check_answer_areas",
    "check_splits",
    "default_points",
    "partial_fraction",
    "target_total",
];

/// `assets/<sha-256>.<ext>` as the course database names its files. Only the
/// kinds of file GraderCraft keeps as assets (PDFs and PNG or JPEG pictures)
/// match, so a name such as `assets/<hash>.html` that a course copy from
/// elsewhere could carry is never copied on. The `\b` stops a match inside
/// a longer word, such as the `.png` of `.pngx`.
pub(crate) static ASSET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"assets/[0-9a-f]{64}\.(?:pdf|png|jpe?g)\b").expect("asset regex"));

#[derive(Debug, Clone, PartialEq)]
pub struct NextTerm {
    pub assignments: Vec<Assignment>,
    /// Assets the old course's database names but its folder no longer has.
    pub missing_assets: Vec<String>,
}

/// Copy the setup of `source` into `target`, a new course with no
/// assignments. `assignment_ids` are the assignments to copy (all when
/// `None`), in the old course's order. Refuses a target that has
/// assignments, and an unknown id; then nothing is written.
pub fn start_next_term(
    source: &Course,
    target: &Course,
    assignment_ids: Option<&[String]>,
) -> Result<NextTerm, AssignmentError> {
    if !target.assignments()?.is_empty() {
        return Err(AssignmentError::Conflict(
            "The new course must be empty.".into(),
        ));
    }
    let chosen: Option<HashSet<&str>> =
        assignment_ids.map(|ids| ids.iter().map(String::as_str).collect());
    // A request error inside the write transaction is kept here and the
    // transaction aborted, so nothing of it is committed.
    let mut refused: Option<AssignmentError> = None;
    let copied = source.read(|old| {
        target.write(|new| {
            let known: Vec<(String, String)> = old
                .prepare("SELECT id, title FROM assignments ORDER BY rowid")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<_, _>>()?;
            if let Some(chosen) = &chosen {
                let mut unknown: Vec<&&str> = chosen
                    .iter()
                    .filter(|id| !known.iter().any(|(k, _)| k == **id))
                    .collect();
                unknown.sort();
                if let Some(first) = unknown.first() {
                    refused = Some(AssignmentError::Invalid(format!(
                        "Assignment not found: {first}"
                    )));
                    return Err(CourseError::Corrupt("refused".into()));
                }
            }
            let styles: Vec<[String; 4]> = old
                .prepare("SELECT id, name, style, source FROM styles")?
                .query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]))?
                .collect::<Result<_, _>>()?;
            for style in &styles {
                new.execute(
                    "INSERT OR REPLACE INTO styles (id, name, style, source) VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params_from_iter(style),
                )?;
            }
            let marks = vec!["?"; CARRIED_SETTINGS.len()].join(", ");
            let settings: Vec<(String, String)> = old
                .prepare(&format!(
                    "SELECT key, value FROM settings WHERE key IN ({marks})"
                ))?
                .query_map(rusqlite::params_from_iter(CARRIED_SETTINGS), |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<Result<_, _>>()?;
            for (key, value) in &settings {
                new.execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                    [key, value],
                )?;
            }
            let mut copied = Vec::new();
            for (id, title) in &known {
                if chosen.as_ref().is_none_or(|c| c.contains(id.as_str())) {
                    match copy_assignment(old, new, id, title)? {
                        Ok(assignment) => copied.push(assignment),
                        Err(e) => {
                            refused = Some(e);
                            return Err(CourseError::Corrupt("refused".into()));
                        }
                    }
                }
            }
            Ok(copied)
        })
    });
    let copied = match (copied, refused) {
        (_, Some(refused)) => return Err(refused),
        (result, None) => result?,
    };
    let names = asset_names(target)?;
    let missing = copy_named_files(
        &source.root().join(".gradercraft"),
        &target.root().join(".gradercraft"),
        &names,
    )
    .map_err(|e| AssignmentError::Course(CourseError::Folder(target.root().to_path_buf(), e)))?;
    // After the files, because an assignment's PDF needs its pictures. The new
    // course is complete without this, so a failure does not undo it.
    for assignment in &copied {
        let _ = refresh_generated(target, &assignment.id);
    }
    Ok(NextTerm {
        assignments: copied,
        missing_assets: missing,
    })
}

/// The `assets/<hash>.<ext>` paths named in any text cell of a course
/// database.
pub fn asset_names(course: &Course) -> Result<BTreeSet<String>, CourseError> {
    files_named(course, &ASSET)
}

/// Every match of `pattern` in the text cells of a course database.
pub(crate) fn files_named(
    course: &Course,
    pattern: &Regex,
) -> Result<BTreeSet<String>, CourseError> {
    course.read(|db| {
        let tables: Vec<String> = db
            .prepare(
                "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
            )?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let mut names = BTreeSet::new();
        for table in tables {
            let quoted = table.replace('"', "\"\"");
            let mut statement = db.prepare(&format!("SELECT * FROM \"{quoted}\""))?;
            let columns = statement.column_count();
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                for column in 0..columns {
                    if let ValueRef::Text(bytes) = row.get_ref(column)? {
                        let text = String::from_utf8_lossy(bytes);
                        names.extend(pattern.find_iter(&text).map(|m| m.as_str().to_string()));
                    }
                }
            }
        }
        Ok(names)
    })
}

/// Copy each of `names` (relative to `source`) into `destination`; return
/// those not found. Names come from [`asset_names`], so they stay inside;
/// a name not of an asset's shape (see [`crate::course_service::asset_type`])
/// is skipped all the same, and so is a link, which could point at any file
/// on the computer.
pub fn copy_named_files(
    source: &Path,
    destination: &Path,
    names: &BTreeSet<String>,
) -> std::io::Result<Vec<String>> {
    let mut missing = Vec::new();
    for relative in names {
        let shaped = relative
            .strip_prefix("assets/")
            .and_then(crate::course_service::asset_type)
            .is_some();
        if !shaped {
            continue;
        }
        let origin = source.join(relative);
        // `symlink_metadata` looks at the name itself, not where a link leads.
        if !std::fs::symlink_metadata(&origin).is_ok_and(|meta| meta.is_file()) {
            missing.push(relative.clone());
            continue;
        }
        let target = destination.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&origin, &target)?;
    }
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assignments;

    const KEY: &str =
        "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n";

    #[test]
    fn the_next_term_gets_the_setup_and_no_work() {
        let dir = tempfile::tempdir().unwrap();
        let old = Course::create(&dir.path().join("old"), Some("t")).unwrap();
        let hash = "a".repeat(64);
        let picture = format!("assets/{hash}.png");
        let keyed = format!("{KEY}  - **Image**\n    - ![graph]({picture})\n");
        let first = assignments::create(&old, &keyed).unwrap();
        let second = assignments::create(&old, &KEY.replace("Quiz 1", "Quiz 2")).unwrap();
        std::fs::create_dir_all(old.root().join(".gradercraft/assets")).unwrap();
        std::fs::write(old.root().join(".gradercraft").join(&picture), b"png").unwrap();
        old.write(|db| {
            db.execute("INSERT INTO styles (id, name, style, source) VALUES ('s1', 'Plain', '{}', '')", [])?;
            db.execute("INSERT INTO assignment_styles (assignment_id, style_id) VALUES (?1, 's1')", [&first.id])?;
            db.execute("INSERT INTO settings (key, value) VALUES ('default_points', '5'), ('canvas_course', 'x')", [])?;
            db.execute("INSERT INTO settings (key, value) VALUES ('missing_name', ?1)", [format!("assets/{}.jpg", "b".repeat(64))])?;
            Ok(())
        })
        .unwrap();

        let new = Course::create(&dir.path().join("new"), Some("t")).unwrap();
        let ids = vec![first.id.clone()];
        let made = start_next_term(&old, &new, Some(&ids)).unwrap();
        assert_eq!(made.assignments.len(), 1);
        assert_eq!(made.assignments[0].title, "Quiz 1");
        assert_ne!(made.assignments[0].id, first.id);
        assert!(new.root().join(".gradercraft").join(&picture).is_file());
        // The settings row naming a missing file was not carried, so nothing is missing.
        assert!(made.missing_assets.is_empty());
        let (settings, styles): (Vec<String>, i64) = new
            .read(|db| {
                Ok((
                    db.prepare("SELECT key FROM settings WHERE key IN ('default_points', 'canvas_course') ORDER BY key")?
                        .query_map([], |r| r.get(0))?
                        .collect::<Result<_, _>>()?,
                    db.query_row("SELECT count(*) FROM assignment_styles", [], |r| r.get(0))?,
                ))
            })
            .unwrap();
        assert_eq!(settings, vec!["default_points".to_string()]);
        assert_eq!(styles, 1);

        // A course with assignments is not a new course.
        assert!(matches!(
            start_next_term(&old, &new, None),
            Err(AssignmentError::Conflict(m)) if m == "The new course must be empty."
        ));
        let other = Course::create(&dir.path().join("other"), Some("t")).unwrap();
        let unknown = vec!["zzz".to_string(), second.id.clone()];
        assert!(matches!(
            start_next_term(&old, &other, Some(&unknown)),
            Err(AssignmentError::Invalid(m)) if m == "Assignment not found: zzz"
        ));
        assert!(other.assignments().unwrap().is_empty());
        let all = start_next_term(&old, &other, None).unwrap();
        assert_eq!(
            all.assignments
                .iter()
                .map(|a| a.title.as_str())
                .collect::<Vec<_>>(),
            ["Quiz 1", "Quiz 2"]
        );
    }
    #[test]
    fn only_hash_named_pictures_and_pdfs_are_carried_on() {
        let dir = tempfile::tempdir().unwrap();
        let old = Course::create(&dir.path().join("old"), Some("t")).unwrap();
        let hash = "c".repeat(64);
        let page = format!("assets/{hash}.html");
        let drawing = format!("assets/{hash}.svg");
        let picture = format!("assets/{hash}.jpeg");
        old.write(|db| {
            db.execute(
                "INSERT INTO settings (key, value) VALUES ('names', ?1)",
                [format!("{page} {drawing} {picture} assets/{hash}.pngx")],
            )?;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            asset_names(&old).unwrap(),
            BTreeSet::from([picture.clone()])
        );

        // Even when handed such names, only real asset files are copied.
        let source = old.root().join(".gradercraft");
        std::fs::create_dir_all(source.join("assets")).unwrap();
        let secret = dir.path().join("secret.txt");
        std::fs::write(&secret, b"private").unwrap();
        let linked = format!("assets/{hash}.png");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&secret, source.join(&linked)).unwrap();
        for name in [&page, &drawing, &picture] {
            std::fs::write(source.join(name), b"x").unwrap();
        }
        let target = dir.path().join("new");
        let names = BTreeSet::from([
            page.clone(),
            drawing.clone(),
            picture.clone(),
            linked.clone(),
        ]);
        let missing = copy_named_files(&source, &target, &names).unwrap();
        assert!(target.join(&picture).is_file());
        assert!(!target.join(&page).exists());
        assert!(!target.join(&drawing).exists());
        assert!(!target.join(&linked).exists());
        assert_eq!(missing, vec![linked]);
    }

    #[test]
    fn a_failure_part_way_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let old = Course::create(&dir.path().join("old"), Some("t")).unwrap();
        assignments::create(&old, KEY).unwrap();
        old.write(|db| {
            db.execute(
                "INSERT INTO styles (id, name, style, source) VALUES ('s1', 'Plain', '{}', '')",
                [],
            )?;
            db.execute(
                "INSERT INTO settings (key, value) VALUES ('default_points', '5')",
                [],
            )?;
            // An answer key that no longer reads, after one that does.
            db.execute(
                "INSERT INTO assignments (id, title, source) VALUES ('bad', 'Bad', 'just words')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        let new = Course::create(&dir.path().join("new"), Some("t")).unwrap();
        assert!(matches!(
            start_next_term(&old, &new, None),
            Err(AssignmentError::Parse(_))
        ));
        let (assignments, styles, settings): (i64, i64, i64) = new
            .read(|db| {
                Ok((
                    db.query_row("SELECT count(*) FROM assignments", [], |r| r.get(0))?,
                    db.query_row("SELECT count(*) FROM styles", [], |r| r.get(0))?,
                    db.query_row(
                        "SELECT count(*) FROM settings WHERE key='default_points'",
                        [],
                        |r| r.get(0),
                    )?,
                ))
            })
            .unwrap();
        assert_eq!((assignments, styles, settings), (0, 0, 0));
    }
}
