//! Serving an opened course: the lock that keeps a second server
//! from serving the same course, its change feed, its stored pictures, and
//! who the caller is in it.

use crate::course::{Course, CourseError};
use serde::Serialize;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

/// The lock file a server holds while it serves a course, relative to the
/// course folder.
pub const SERVICE_LOCK: &str = ".gradercraft/service.lock";

/// Where a course keeps the pictures it serves, relative to the course
/// folder.
pub const ASSETS: &str = ".gradercraft/assets";

/// The most changes one read of the change feed returns.
pub const EVENT_BATCH: usize = 500;

/// Why a course could not be locked.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Another server (or another GraderCraft process) holds the course.
    #[error("Another GraderCraft server is using this course. Close it there, then try again.")]
    InUse,
    #[error("could not lock the course folder {0}: {1}")]
    Folder(PathBuf, std::io::Error),
}

/// Held while a server serves a course; dropping it lets another server in.
#[derive(Debug)]
pub struct ServiceLock {
    _file: File,
}

/// Take the course's service lock without waiting.
pub fn lock_course(root: &Path) -> Result<ServiceLock, LockError> {
    let path = root.join(SERVICE_LOCK);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| LockError::Folder(folder.to_path_buf(), e))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| LockError::Folder(path.clone(), e))?;
    match file.try_lock() {
        Ok(()) => Ok(ServiceLock { _file: file }),
        Err(TryLockError::WouldBlock) => Err(LockError::InUse),
        Err(TryLockError::Error(e)) => Err(LockError::Folder(path, e)),
    }
}

/// One change in a course: the web app reloads what it names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CourseEvent {
    /// `grade`, `assignment`, `submission`, `feedback` or `roster`.
    pub kind: String,
    /// The change's place in the feed; later changes have larger ones.
    pub cursor: i64,
    pub assignment_id: String,
    pub submission_id: i64,
    pub question_id: String,
    pub revision: String,
}

/// The changes after `after`, oldest first, at most [`EVENT_BATCH`].
pub fn events(course: &Course, after: i64) -> Result<Vec<CourseEvent>, CourseError> {
    course.read(|db| {
        let mut statement = db.prepare(
            "SELECT kind, cursor, assignment_id, submission_id, question_id, revision \
             FROM events WHERE cursor>?1 ORDER BY cursor LIMIT ?2",
        )?;
        let rows = statement.query_map(rusqlite::params![after, EVENT_BATCH as i64], |row| {
            Ok(CourseEvent {
                kind: row.get(0)?,
                cursor: row.get(1)?,
                assignment_id: row.get(2)?,
                submission_id: row.get(3)?,
                question_id: row.get(4)?,
                revision: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

/// The `Content-Type` a stored asset is always sent with, decided by its
/// name, or `None` when the name is not one GraderCraft gives an asset.
///
/// GraderCraft names every asset by the SHA-256 hash of its content (64
/// lowercase hexadecimal digits) followed by `.pdf`, `.png`, `.jpg` or
/// `.jpeg`, for example `3f…a9.png`. Only those kinds are ever kept, so any
/// other name (`page.html`, `x.svg`, `<hash>.png.html`) is refused: a browser
/// shown such a file could run a script on GraderCraft's own address.
pub fn asset_type(name: &str) -> Option<&'static str> {
    let (hash, extension) = name.split_once('.')?;
    let hashed = hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !hashed {
        return None;
    }
    match extension {
        "pdf" => Some("application/pdf"),
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        _ => None,
    }
}

/// The file for a stored asset's `name`, only if the name has the shape
/// [`asset_type`] accepts and it is a file inside the course's assets
/// folder: any other name, and a link pointing elsewhere, is not found.
pub fn asset(course: &Course, name: &str) -> Option<PathBuf> {
    asset_type(name)?;
    let assets = course.root().join(ASSETS).canonicalize().ok()?;
    let path = assets.join(name).canonicalize().ok()?;
    (path.starts_with(&assets) && path.is_file()).then_some(path)
}

/// Who a request comes from, as the course sees it (the contract's
/// `Viewer`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Viewer {
    pub login: String,
    /// `instructor` or `grader`.
    pub role: String,
    /// The account that runs this server.
    pub owner: String,
    /// Whether this person may change grades others gave.
    pub may_change_others: bool,
}

/// The owner is an instructor who may change anything; another login has
/// the role the course gave it, else is a grader.
pub fn viewer(course: &Course, login: &str, owner: &str) -> Result<Viewer, CourseError> {
    if login == owner {
        return Ok(Viewer {
            login: login.to_string(),
            role: "instructor".to_string(),
            owner: owner.to_string(),
            may_change_others: true,
        });
    }
    let known = course.read(|db| {
        use rusqlite::OptionalExtension;
        Ok(db
            .query_row(
                "SELECT role, may_change_others FROM accounts WHERE login=?1",
                [login],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
            )
            .optional()?)
    })?;
    let (role, may) = known.unwrap_or_else(|| ("grader".to_string(), false));
    Ok(Viewer {
        login: login.to_string(),
        may_change_others: role == "instructor" || may,
        role,
        owner: owner.to_string(),
    })
}

/// The role the course's staff list gives `email` (lower case), if it is
/// on the list.
pub fn staff_role(course: &Course, email: &str) -> Result<Option<String>, CourseError> {
    course.read(|db| {
        use rusqlite::OptionalExtension;
        Ok(db
            .query_row("SELECT role FROM staff WHERE email=?1", [email], |row| {
                row.get(0)
            })
            .optional()?)
    })
}

/// Who a signed-in person is in a course: a
/// server admin is an instructor in every course; anyone else has the role
/// the course's staff list gives their email, or no access at all (`None`).
pub fn signed_in_viewer(
    course: &Course,
    email: &str,
    owner: &str,
    admin: bool,
) -> Result<Option<Viewer>, CourseError> {
    let role = if admin {
        Some("instructor".to_string())
    } else {
        staff_role(course, email)?
    };
    Ok(role.map(|role| Viewer {
        login: email.to_string(),
        may_change_others: role == "instructor",
        role,
        owner: owner.to_string(),
    }))
}

/// The name of the computer account running GraderCraft.
pub fn current_account() -> String {
    for key in ["LOGNAME", "USER", "LNAME", "USERNAME"] {
        if let Ok(value) = std::env::var(key)
            && !value.is_empty()
        {
            return value;
        }
    }
    "this account".to_string()
}

/// The course's own folder (`.gradercraft`), relative to the course folder:
/// what deleting a course removes.
pub const OWN_FOLDER: &str = ".gradercraft";

/// Why a course's files could not be set aside for deleting.
#[derive(Debug, thiserror::Error)]
pub enum DeleteError {
    #[error("This course's folder is unavailable. Remove the course instead.")]
    Unavailable,
    #[error("The course in this folder has changed. Register its new location.")]
    Changed,
    #[error(transparent)]
    Lock(#[from] LockError),
    #[error("could not delete the course's files: {0}")]
    Io(#[from] std::io::Error),
}

/// How many bytes deleting the course in `root` frees: the files in its own
/// folder. The course folder itself holds nothing of GraderCraft's and is
/// only removed once empty. Links are counted, never followed.
pub fn freed_bytes(root: &Path) -> u64 {
    fn walk(folder: &Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return 0;
        };
        entries
            .flatten()
            .map(|entry| match entry.file_type() {
                Ok(kind) if kind.is_dir() => walk(&entry.path()),
                Ok(_) => std::fs::symlink_metadata(entry.path()).map_or(0, |m| m.len()),
                Err(_) => 0,
            })
            .sum()
    }
    walk(&root.join(OWN_FOLDER))
}

/// The first step of deleting the course `id` in `root`: rename its own
/// folder aside under the service lock (on Windows, held until just before
/// the rename), so no server can open it again, and return where it went. Pass the lock if this process holds it already
/// (the course is open); else it is taken here. [`discard`] removes the
/// result.
pub fn set_aside(root: &Path, id: &str, lock: Option<ServiceLock>) -> Result<PathBuf, DeleteError> {
    let database = root.join(crate::course::DATABASE);
    if !database.is_file() {
        return Err(DeleteError::Unavailable);
    }
    let lock = match lock {
        Some(lock) => lock,
        None => lock_course(root)?,
    };
    // Read the id without upgrading: a course about to go is left as it is.
    let found: Option<String> = rusqlite::Connection::open(&database)
        .and_then(|db| db.query_row("SELECT id FROM workspace", [], |row| row.get(0)))
        .ok();
    if found.as_deref() != Some(id) {
        return Err(DeleteError::Changed);
    }
    let trash = root.join(format!(
        "{OWN_FOLDER}-deleted-{}",
        uuid::Uuid::new_v4().simple()
    ));
    // Windows refuses to rename a folder while any file inside it is open,
    // and the lock is a file held open inside this very folder, so there it
    // is let go just before the rename. Another server that takes the lock in
    // that moment holds the file open in turn, and the rename is refused:
    // the delete fails and nothing is lost. Elsewhere the lock is held until
    // the folder is gone.
    #[cfg(windows)]
    drop(lock);
    retry_while_busy(|| std::fs::rename(root.join(OWN_FOLDER), &trash))?;
    #[cfg(not(windows))]
    drop(lock);
    Ok(trash)
}

/// The hidden file Finder, the macOS file manager, leaves in a folder someone
/// looked at. It only remembers how the folder's window looked.
const FINDER_FILE: &str = ".DS_Store";

/// Remove a folder [`set_aside`] made, then the course folder if that left it
/// empty, not counting Finder's own file. Returns the error if the files
/// could not all be removed: the course is already gone from the list, so the
/// caller only reports it.
pub fn discard(trash: &Path) -> std::io::Result<()> {
    retry_while_busy(|| std::fs::remove_dir_all(trash))?;
    if let Some(parent) = trash.parent() {
        remove_if_empty(parent);
    }
    Ok(())
}

/// Remove `folder` if it holds nothing, or nothing but [`FINDER_FILE`].
/// Anything else in it, or a folder that cannot be read, leaves it all as it
/// is.
fn remove_if_empty(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut finder_file = None;
    for entry in entries {
        match entry {
            // Only a plain file counts: a folder of that name is someone's own.
            Ok(entry)
                if entry.file_name() == FINDER_FILE
                    && entry.file_type().is_ok_and(|kind| kind.is_file()) =>
            {
                finder_file = Some(entry.path());
            }
            _ => return,
        }
    }
    if let Some(file) = finder_file {
        let _ = std::fs::remove_file(file);
    }
    // This refuses a folder that is not empty, so a file added since the
    // check above is never lost.
    let _ = std::fs::remove_dir(folder);
}

/// Run a rename or removal of course files, trying again for a moment when
/// Windows refuses it with "Access is denied", and return its last result.
///
/// On Windows a folder cannot be renamed or removed while any program holds a
/// file inside it open. A virus scanner or the search indexer often opens a
/// file for a moment just after GraderCraft writes it, such as the course
/// database, so the first try can fail even though nothing in GraderCraft
/// still uses the folder. Other systems do not refuse for that reason, so
/// there the action runs once and a refusal is a real one.
pub fn retry_while_busy(mut action: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        // Up to 20 tries 100 ms apart: about two seconds, enough for a scan of
        // a few small files and short enough not to leave a teacher waiting.
        for _ in 1..20 {
            match action() {
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                done => return done,
            }
        }
    }
    action()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_course() -> (tempfile::TempDir, Course) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 146"), Some("teacher")).unwrap();
        (dir, course)
    }

    #[test]
    fn only_one_holder_of_the_service_lock() {
        let (_dir, course) = new_course();
        let held = lock_course(course.root()).unwrap();
        assert!(matches!(lock_course(course.root()), Err(LockError::InUse)));
        drop(held);
        lock_course(course.root()).unwrap();
    }

    #[test]
    fn events_come_after_the_cursor_in_order() {
        let (_dir, course) = new_course();
        assert!(events(&course, 0).unwrap().is_empty());
        course
            .write(|db| {
                for (question, kind) in [("q1", "grade"), ("q2", "roster")] {
                    db.execute(
                        "INSERT INTO events (assignment_id, submission_id, question_id, revision, kind) \
                         VALUES ('a', 1, ?1, 'r', ?2)",
                        [question, kind],
                    )?;
                }
                Ok(())
            })
            .unwrap();
        let all = events(&course, 0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].question_id, "q1");
        assert_eq!(all[1].kind, "roster");
        assert!(all[0].cursor < all[1].cursor);
        let later = events(&course, all[0].cursor).unwrap();
        assert_eq!(later, vec![all[1].clone()]);
        assert_eq!(course.info().unwrap().event_cursor, all[1].cursor);
    }

    #[test]
    fn assets_stay_inside_the_assets_folder() {
        let (dir, course) = new_course();
        let picture = format!("{}.png", "a".repeat(64));
        assert_eq!(asset(&course, &picture), None);
        let folder = course.root().join(ASSETS);
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(folder.join(&picture), b"png").unwrap();
        std::fs::write(dir.path().join("secret.txt"), b"no").unwrap();
        std::fs::write(course.root().join(".gradercraft/other"), b"no").unwrap();
        assert_eq!(
            asset(&course, &picture).unwrap(),
            folder.join(&picture).canonicalize().unwrap()
        );
        assert_eq!(asset(&course, &format!("{}.png", "b".repeat(64))), None);
        assert_eq!(asset(&course, "sub"), None);
        assert_eq!(asset(&course, "../other"), None);
        assert_eq!(asset(&course, "../../../secret.txt"), None);
    }

    #[test]
    fn only_hash_named_pictures_and_pdfs_are_assets() {
        let (_dir, course) = new_course();
        let hash = "0123456789abcdef".repeat(4);
        let folder = course.root().join(ASSETS);
        std::fs::create_dir_all(&folder).unwrap();
        for (extension, kind) in [
            ("pdf", Some("application/pdf")),
            ("png", Some("image/png")),
            ("jpg", Some("image/jpeg")),
            ("jpeg", Some("image/jpeg")),
            ("html", None),
            ("svg", None),
            ("PNG", None),
            ("png.html", None),
        ] {
            let name = format!("{hash}.{extension}");
            std::fs::write(folder.join(&name), b"x").unwrap();
            assert_eq!(asset_type(&name), kind, "{name}");
            assert_eq!(asset(&course, &name).is_some(), kind.is_some(), "{name}");
        }
        // A file a person named, or a hash in capitals, is not an asset.
        for name in ["a.png", &format!("{}.png", hash.to_uppercase()), &hash] {
            std::fs::write(folder.join(name), b"x").unwrap();
            assert_eq!(asset_type(name), None, "{name}");
            assert_eq!(asset(&course, name), None, "{name}");
        }
    }

    #[test]
    fn a_signed_in_person_gets_the_staff_list_role_or_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("c"), Some("t")).unwrap();
        course
            .write(|db| {
                db.execute(
                    "INSERT INTO staff (email, role) VALUES ('ta@x.org', 'grader'), ('in@x.org', 'instructor')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let ta = signed_in_viewer(&course, "ta@x.org", "owner", false)
            .unwrap()
            .unwrap();
        assert_eq!((ta.role.as_str(), ta.may_change_others), ("grader", false));
        assert_eq!(ta.login, "ta@x.org");
        let instructor = signed_in_viewer(&course, "in@x.org", "owner", false)
            .unwrap()
            .unwrap();
        assert_eq!(instructor.role, "instructor");
        assert!(instructor.may_change_others);
        assert_eq!(
            signed_in_viewer(&course, "stranger@x.org", "owner", false).unwrap(),
            None
        );
        let admin = signed_in_viewer(&course, "boss@x.org", "owner", true)
            .unwrap()
            .unwrap();
        assert_eq!(admin.role, "instructor");
    }

    #[test]
    fn the_owner_is_an_instructor_and_others_get_their_role() {
        let (_dir, course) = new_course();
        let owner = viewer(&course, "ann", "ann").unwrap();
        assert_eq!(owner.role, "instructor");
        assert!(owner.may_change_others);
        let stranger = viewer(&course, "bob", "ann").unwrap();
        assert_eq!(stranger.role, "grader");
        assert!(!stranger.may_change_others);
        course
            .write(|db| {
                db.execute(
                    "INSERT INTO accounts (login, role, may_change_others) VALUES ('cy', 'grader', 1), ('di', 'instructor', 0)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        assert!(viewer(&course, "cy", "ann").unwrap().may_change_others);
        let di = viewer(&course, "di", "ann").unwrap();
        assert_eq!(di.role, "instructor");
        assert!(di.may_change_others);
    }

    #[test]
    fn deleting_sets_the_course_aside_then_removes_it() {
        let (dir, course) = new_course();
        let root = course.root().to_path_buf();
        let id = course.info().unwrap().id;
        std::fs::create_dir_all(root.join(ASSETS)).unwrap();
        std::fs::write(root.join(ASSETS).join("a.png"), [0u8; 1000]).unwrap();
        let before = freed_bytes(&root);
        assert!(before >= 1000, "{before}");

        assert!(matches!(
            set_aside(&root, "another-id", None),
            Err(DeleteError::Changed)
        ));
        let held = lock_course(&root).unwrap();
        assert!(matches!(
            set_aside(&root, &id, None),
            Err(DeleteError::Lock(LockError::InUse))
        ));
        // The holder of the lock may delete.
        let trash = set_aside(&root, &id, Some(held)).unwrap();
        assert!(!root.join(OWN_FOLDER).exists());
        assert_eq!(freed_bytes(&root), 0);
        assert!(matches!(
            set_aside(&root, &id, None),
            Err(DeleteError::Unavailable)
        ));
        discard(&trash).unwrap();
        assert!(!root.exists());
        assert!(dir.path().exists());
    }

    #[test]
    fn a_course_folder_with_other_files_is_kept() {
        let (_dir, course) = new_course();
        let root = course.root().to_path_buf();
        std::fs::write(root.join("notes.txt"), b"mine").unwrap();
        let trash = set_aside(&root, &course.info().unwrap().id, None).unwrap();
        discard(&trash).unwrap();
        assert!(root.join("notes.txt").is_file());
        assert!(!trash.exists());
    }

    #[test]
    fn a_finder_file_does_not_keep_the_course_folder() {
        let (dir, course) = new_course();
        let root = course.root().to_path_buf();
        std::fs::write(root.join(".DS_Store"), b"finder").unwrap();
        let trash = set_aside(&root, &course.info().unwrap().id, None).unwrap();
        discard(&trash).unwrap();
        assert!(!root.exists());
        assert!(dir.path().exists());
    }

    #[test]
    fn a_finder_file_beside_other_files_is_left_alone() {
        let (_dir, course) = new_course();
        let root = course.root().to_path_buf();
        std::fs::write(root.join(".DS_Store"), b"finder").unwrap();
        std::fs::write(root.join("notes.txt"), b"mine").unwrap();
        let trash = set_aside(&root, &course.info().unwrap().id, None).unwrap();
        discard(&trash).unwrap();
        assert!(root.join(".DS_Store").is_file());
        assert!(root.join("notes.txt").is_file());
    }
}
