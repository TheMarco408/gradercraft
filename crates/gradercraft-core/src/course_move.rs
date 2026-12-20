//! Moving a course to another folder: copy the closed
//! course's whole folder, check the copy, and only then let the caller
//! switch the registry and remove the old files ([`remove_copied`]).

use crate::course::{DATABASE, make_private_file};
use crate::course_folder::{inside, resolved};
use std::path::{Path, PathBuf};

/// Files a server keeps for itself while serving: never copied.
const SKIPPED: [&str; 2] = [".gradercraft/service.lock", ".gradercraft/service.json"];

/// The course database and SQLite's files beside it.
fn database_files() -> [PathBuf; 4] {
    ["", "-wal", "-shm", "-journal"].map(|suffix| PathBuf::from(format!("{DATABASE}{suffix}")))
}

/// The course could not be moved; nothing was changed. The message says why.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct MoveError(pub String);

/// A checked copy of a course.
#[derive(Debug, Clone)]
pub struct CopiedCourse {
    pub source: PathBuf,
    pub target: PathBuf,
    /// Every file copied, relative to the course folder (the database too).
    pub files: Vec<PathBuf>,
}

/// Every folder and file under `source`, relative to it, without following
/// links (a link is listed as a file).
fn walk(source: &Path) -> std::io::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    let mut pending = vec![PathBuf::new()];
    while let Some(base) = pending.pop() {
        for entry in std::fs::read_dir(source.join(&base))? {
            let entry = entry?;
            let relative = base.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                folders.push(relative.clone());
                pending.push(relative);
            } else if !SKIPPED.iter().any(|s| relative == Path::new(s)) {
                files.push(relative);
            }
        }
    }
    folders.sort();
    files.sort();
    Ok((folders, files))
}

/// Copy a closed course's whole folder to `target` and check the copy.
///
/// `target` must not exist or be empty, and must not be inside the course
/// (or contain it). On any failure what was copied is removed; the source is
/// never touched.
pub fn copy_course_folder(
    source: &Path,
    target: &Path,
    id: &str,
) -> Result<CopiedCourse, MoveError> {
    let (source, target) = (resolved(source), resolved(target));
    if inside(&target, &source) || inside(&source, &target) {
        return Err(MoveError(
            "Choose a folder outside this course's own folder.".into(),
        ));
    }
    let not_empty = target.exists()
        && (!target.is_dir()
            || std::fs::read_dir(&target).map_or(true, |mut d| d.next().is_some()));
    if not_empty {
        return Err(MoveError("Choose an empty folder, or a new one.".into()));
    }
    if !source.join(DATABASE).is_file() {
        return Err(MoveError("This course's folder is unavailable.".into()));
    }
    let made_target = !target.exists();
    match copy_and_check(&source, &target, id) {
        Ok(files) => Ok(CopiedCourse {
            source,
            target,
            files,
        }),
        Err(e) => {
            clean(&target, made_target);
            Err(e)
        }
    }
}

fn copy_and_check(source: &Path, target: &Path, id: &str) -> Result<Vec<PathBuf>, MoveError> {
    let io = |e: std::io::Error| {
        MoveError(format!(
            "The course could not be copied: {e}. Check that there is free space."
        ))
    };
    let db_error = |e: rusqlite::Error| {
        MoveError(format!(
            "The course could not be copied: {e}. Check that there is free space."
        ))
    };
    std::fs::create_dir_all(target).map_err(io)?;
    let (folders, files) = walk(source).map_err(io)?;
    for relative in &folders {
        std::fs::create_dir_all(target.join(relative)).map_err(io)?;
    }
    let database = database_files();
    let others: Vec<&PathBuf> = files.iter().filter(|f| !database.contains(f)).collect();
    for relative in &others {
        copy_entry(&source.join(relative), &target.join(relative)).map_err(io)?;
    }
    // A consistent copy of the database, whatever SQLite holds in its
    // journal.
    let copy = target.join(DATABASE);
    if let Some(folder) = copy.parent() {
        std::fs::create_dir_all(folder).map_err(io)?;
    }
    let old = rusqlite::Connection::open(source.join(DATABASE)).map_err(db_error)?;
    old.execute("VACUUM INTO ?1", [copy.to_string_lossy()])
        .map_err(db_error)?;
    drop(old);
    make_private_file(&copy).map_err(io)?;
    let new = rusqlite::Connection::open(&copy).map_err(db_error)?;
    let check: String = new
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(db_error)?;
    if check != "ok" {
        return Err(MoveError(
            "The copy's database did not pass its check.".into(),
        ));
    }
    let copied_id: String = new
        .query_row("SELECT id FROM workspace", [], |row| row.get(0))
        .map_err(db_error)?;
    drop(new);
    if copied_id != id {
        return Err(MoveError("The copy is not the same course.".into()));
    }
    for relative in others {
        let original = std::fs::symlink_metadata(source.join(relative)).map_err(io)?;
        if original.file_type().is_symlink() {
            continue;
        }
        let copied = std::fs::metadata(target.join(relative));
        if !copied.is_ok_and(|c| c.is_file() && c.len() == original.len()) {
            return Err(MoveError(format!(
                "{} was not copied completely.",
                relative.display()
            )));
        }
    }
    Ok(files)
}

/// Copy one file, keeping a link as a link.
fn copy_entry(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(from)?.file_type().is_symlink() {
        let pointed = std::fs::read_link(from)?;
        #[cfg(unix)]
        return std::os::unix::fs::symlink(pointed, to);
        #[cfg(windows)]
        return if from.is_dir() {
            std::os::windows::fs::symlink_dir(pointed, to)
        } else {
            std::os::windows::fs::symlink_file(pointed, to)
        };
        #[cfg(not(any(unix, windows)))]
        return Err(std::io::Error::other(format!(
            "cannot copy the link {pointed:?}"
        )));
    }
    std::fs::copy(from, to)?;
    // Keep the modified time, so a moved course does not look newly changed.
    if let Ok(modified) = std::fs::metadata(from).and_then(|m| m.modified()) {
        let _ = std::fs::File::options()
            .write(true)
            .open(to)
            .and_then(|f| f.set_modified(modified));
    }
    Ok(())
}

/// Remove what a failed copy made: the whole target if it was made here,
/// else only what was put in it.
fn clean(target: &Path, remove_folder: bool) {
    if remove_folder {
        let _ = std::fs::remove_dir_all(target);
        return;
    }
    if let Ok(entries) = std::fs::read_dir(target) {
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = std::fs::remove_dir_all(&path);
            } else {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

/// Remove the old folder's files that were copied, keeping anything added
/// since, then every folder left empty (the course folder too).
pub fn remove_copied(copied: &CopiedCourse) {
    let source = &copied.source;
    for relative in &copied.files {
        let _ = std::fs::remove_file(source.join(relative));
    }
    for relative in database_files()
        .iter()
        .chain(SKIPPED.map(PathBuf::from).iter())
    {
        let _ = std::fs::remove_file(source.join(relative));
    }
    remove_empty_folders(source);
}

fn remove_empty_folders(folder: &Path) {
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                remove_empty_folders(&entry.path());
            }
        }
    }
    let _ = std::fs::remove_dir(folder);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::Course;

    fn new_course() -> (tempfile::TempDir, PathBuf, String) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("CS 146");
        let course = Course::create(&root, Some("teacher")).unwrap();
        let id = course.info().unwrap().id;
        std::fs::create_dir_all(root.join(".gradercraft/assets")).unwrap();
        std::fs::write(root.join(".gradercraft/assets/a.png"), b"picture").unwrap();
        std::fs::write(root.join(".gradercraft/service.lock"), b"").unwrap();
        std::fs::write(root.join("notes.txt"), b"mine").unwrap();
        (dir, root, id)
    }

    #[test]
    fn a_course_is_copied_checked_and_the_old_files_removed() {
        let (dir, root, id) = new_course();
        let target = dir.path().join("Moved/CS 146");
        let copied = copy_course_folder(&root, &target, &id).unwrap();
        let moved = Course::open(&target).unwrap();
        assert_eq!(moved.info().unwrap().id, id);
        assert_eq!(
            std::fs::read(target.join(".gradercraft/assets/a.png")).unwrap(),
            b"picture"
        );
        assert_eq!(std::fs::read(target.join("notes.txt")).unwrap(), b"mine");
        assert!(!target.join(".gradercraft/service.lock").exists());
        // Something added to the old folder after the copy is kept.
        std::fs::write(root.join("later.txt"), b"new").unwrap();
        remove_copied(&copied);
        assert!(root.join("later.txt").is_file());
        assert!(!root.join(".gradercraft").exists());
        std::fs::remove_file(root.join("later.txt")).unwrap();
        remove_copied(&copied);
        assert!(!root.exists());
    }

    #[test]
    fn bad_targets_are_refused_and_nothing_is_left() {
        let (dir, root, id) = new_course();
        let inner = root.join("inside");
        assert_eq!(
            copy_course_folder(&root, &inner, &id).unwrap_err().0,
            "Choose a folder outside this course's own folder."
        );
        let full = dir.path().join("full");
        std::fs::create_dir_all(&full).unwrap();
        std::fs::write(full.join("x"), b"x").unwrap();
        assert_eq!(
            copy_course_folder(&root, &full, &id).unwrap_err().0,
            "Choose an empty folder, or a new one."
        );
        let target = dir.path().join("other");
        assert_eq!(
            copy_course_folder(&root, &target, "another-id")
                .unwrap_err()
                .0,
            "The copy is not the same course."
        );
        assert!(!target.exists());
        // An empty folder that was there stays, emptied.
        std::fs::create_dir_all(&target).unwrap();
        copy_course_folder(&root, &target, "another-id").unwrap_err();
        assert!(target.is_dir());
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
        assert!(root.join(DATABASE).is_file());
    }
}
