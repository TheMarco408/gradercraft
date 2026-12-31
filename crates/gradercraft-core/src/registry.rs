//! The server's list of courses: where each course folder is and when it
//! was last opened. The course data itself lives in each course folder.
//!
//! The file is `registry.sqlite3` in the server home.

use crate::course::{Course, CourseDetails, CourseError, DATABASE};
use crate::course_folder::{
    FolderCheck, check_course_folder, check_parent_folder, inside, resolved,
};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the person sees when a course id is unknown.
pub const NOT_REGISTERED: &str = "This course isn't registered with this server.";

/// The registry's migrations, oldest first. `PRAGMA user_version` is the
/// number of migrations applied.
const MIGRATIONS: &[&[&str]] = &[
    &[
        "CREATE TABLE IF NOT EXISTS instance (id TEXT NOT NULL)",
        "CREATE TABLE IF NOT EXISTS workspaces (
            id TEXT PRIMARY KEY, name TEXT NOT NULL,
            path TEXT NOT NULL UNIQUE, last_opened TEXT
        )",
    ],
    &[
        "ALTER TABLE workspaces RENAME COLUMN name TO number",
        "ALTER TABLE workspaces ADD COLUMN name TEXT",
        "ALTER TABLE workspaces ADD COLUMN term TEXT",
        "ALTER TABLE workspaces ADD COLUMN year INTEGER",
    ],
    &[
        "CREATE TABLE pending_details AS SELECT id, number, name, term, year FROM workspaces",
        "CREATE TABLE paths (
            id TEXT PRIMARY KEY, path TEXT NOT NULL UNIQUE, last_opened TEXT
        )",
        "INSERT INTO paths SELECT id, path, last_opened FROM workspaces",
        "DROP TABLE workspaces",
        "ALTER TABLE paths RENAME TO workspaces",
    ],
    // Local accounts and invite links: see `accounts`.
    &[
        "CREATE TABLE accounts (
            email TEXT PRIMARY KEY CHECK (email = lower(email) AND email LIKE '_%@_%'),
            password_hash TEXT,
            generation INTEGER NOT NULL DEFAULT 1,
            created_at INTEGER NOT NULL,
            password_set_at INTEGER
        )",
        "CREATE TABLE invites (
            token_hash TEXT PRIMARY KEY CHECK (length(token_hash) = 64),
            email TEXT NOT NULL CHECK (email = lower(email)),
            created_by TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            expires_at INTEGER NOT NULL
        )",
        "CREATE INDEX invites_by_email ON invites (email)",
    ],
];

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("{0} was written by a newer version. Update and try again.")]
    Newer(PathBuf),
    #[error("could not use the server folder {0}: {1}")]
    Folder(PathBuf, std::io::Error),
    /// The course id is not in the list.
    #[error("{NOT_REGISTERED}")]
    NotRegistered,
    /// The request clashes with what is there: the message says what.
    #[error("{0}")]
    Conflict(String),
    #[error(transparent)]
    Course(#[from] CourseError),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error("could not save the course storage choice: {0}")]
    Settings(std::io::Error),
}

/// A course on this server's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RegisteredCourse {
    pub id: String,
    /// The course folder.
    pub path: PathBuf,
    /// When it was last opened (UTC, ISO 8601), if ever.
    pub last_opened: Option<String>,
    /// From the course database; the folder name when it cannot be read.
    pub course: CourseDetails,
}

impl RegisteredCourse {
    /// The web app's address for the course.
    pub fn url(&self) -> String {
        format!("/courses/{}/", self.id)
    }

    /// Whether the course database is there (its drive may be unplugged).
    pub fn available(&self) -> bool {
        self.path.join(DATABASE).is_file()
    }
}

pub struct Registry {
    home: PathBuf,
    database: PathBuf,
}

impl Registry {
    /// Open the registry in `home`, creating or upgrading it.
    pub fn open(home: &Path) -> Result<Self, RegistryError> {
        let home = std::path::absolute(home).unwrap_or_else(|_| home.to_path_buf());
        create_private_dir(&home).map_err(|e| RegistryError::Folder(home.clone(), e))?;
        let registry = Self {
            database: home.join("registry.sqlite3"),
            home,
        };
        let mut db = registry.connect()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: usize =
            tx.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? as usize;
        if version > MIGRATIONS.len() {
            return Err(RegistryError::Newer(registry.database.clone()));
        }
        for statements in &MIGRATIONS[version..] {
            for statement in *statements {
                tx.execute(statement, [])?;
            }
        }
        tx.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
        let existing: Option<String> = tx
            .query_row("SELECT id FROM instance", [], |row| row.get(0))
            .optional()?;
        if existing.is_none() {
            tx.execute(
                "INSERT INTO instance VALUES (?1)",
                [uuid::Uuid::new_v4().to_string()],
            )?;
        }
        tx.commit()?;
        make_private_file(&registry.database)
            .map_err(|e| RegistryError::Folder(registry.home.clone(), e))?;
        registry.adopt_details()?;
        Ok(registry)
    }

    /// Hand course details kept by an old registry (before courses held
    /// their own) to each course that has none yet.
    pub fn adopt_details(&self) -> Result<(), RegistryError> {
        type Pending = (
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
            String,
        );
        let pending: Vec<Pending> = {
            let db = self.connect()?;
            let mut statement = db.prepare(
                "SELECT id, number, name, term, year, path FROM pending_details JOIN workspaces USING (id)",
            )?;
            statement
                .query_map([], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                })?
                .collect::<Result<_, _>>()?
        };
        for (id, number, name, term, year, path) in pending {
            let adopted = Course::open(Path::new(&path)).and_then(|course| {
                if course.info()?.id == id {
                    let details = CourseDetails {
                        number: number.unwrap_or_default(),
                        name,
                        term,
                        year,
                    };
                    course.set_details(&details, false)?;
                }
                Ok(())
            });
            if adopted.is_err() {
                continue; // Its drive may be unplugged: try again next time.
            }
            self.connect()?
                .execute("DELETE FROM pending_details WHERE id=?1", [&id])?;
        }
        Ok(())
    }

    /// Every course, most recently opened first; never-opened ones after,
    /// by course number.
    pub fn list(&self) -> Result<Vec<RegisteredCourse>, RegistryError> {
        let rows = self.rows("SELECT id, path, last_opened FROM workspaces", [])?;
        let mut items: Vec<_> = rows.into_iter().map(registered).collect();
        items.sort_by(|a, b| {
            (a.course.number.to_lowercase(), &a.id).cmp(&(b.course.number.to_lowercase(), &b.id))
        });
        items.sort_by(|a, b| {
            b.last_opened
                .as_deref()
                .unwrap_or("")
                .cmp(a.last_opened.as_deref().unwrap_or(""))
        });
        Ok(items)
    }

    pub fn get(&self, id: &str) -> Result<RegisteredCourse, RegistryError> {
        self.rows(
            "SELECT id, path, last_opened FROM workspaces WHERE id=?1",
            [id],
        )?
        .into_iter()
        .next()
        .map(registered)
        .ok_or(RegistryError::NotRegistered)
    }

    /// The folders of every registered course.
    pub fn registered_paths(&self) -> Result<Vec<PathBuf>, RegistryError> {
        Ok(self
            .rows("SELECT id, path, last_opened FROM workspaces", [])?
            .into_iter()
            .map(|(_, path, _)| PathBuf::from(path))
            .collect())
    }

    /// Add the course in `root` to the list (or note its new folder).
    /// Never creates a course.
    pub fn register(
        &self,
        root: &Path,
        details: Option<&CourseDetails>,
    ) -> Result<RegisteredCourse, RegistryError> {
        let course = Course::open(root)?;
        let id = course.info()?.id;
        let root = course.root().to_string_lossy().into_owned();
        {
            let mut db = self.connect()?;
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let previous: Option<String> = tx
                .query_row("SELECT path FROM workspaces WHERE id=?1", [&id], |row| {
                    row.get(0)
                })
                .optional()?;
            if let Some(previous) = previous
                && previous != root
                && Path::new(&previous).join(DATABASE).exists()
            {
                return Err(RegistryError::Conflict(
                    "Another copy of this course is already registered. Open the registered copy."
                        .into(),
                ));
            }
            let inserted = tx.execute(
                "INSERT INTO workspaces(id, path) VALUES (?1, ?2) \
                 ON CONFLICT(id) DO UPDATE SET path=excluded.path",
                [&id, &root],
            );
            match inserted {
                Err(rusqlite::Error::SqliteFailure(e, _))
                    if e.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    return Err(RegistryError::Conflict(
                        "This folder is already registered as another course.".into(),
                    ));
                }
                other => {
                    other?;
                }
            }
            tx.commit()?;
        }
        if let Some(details) = details {
            course.set_details(details, true)?;
        }
        self.adopt_details()?;
        self.get(&id)
    }

    /// Change a course's details, in its own database.
    pub fn update(
        &self,
        id: &str,
        details: &CourseDetails,
    ) -> Result<RegisteredCourse, RegistryError> {
        let course = Course::open(&self.get(id)?.path)?;
        if course.info()?.id != id {
            return Err(RegistryError::Conflict(
                "The course in this folder has changed. Register its new location.".into(),
            ));
        }
        course.set_details(details, true)?;
        self.get(id)
    }

    /// Take a course off the list. Its folder is left as it is.
    pub fn remove(&self, id: &str) -> Result<(), RegistryError> {
        let db = self.connect()?;
        let removed = db.execute("DELETE FROM workspaces WHERE id=?1", [id])?;
        db.execute("DELETE FROM pending_details WHERE id=?1", [id])?;
        if removed == 0 {
            return Err(RegistryError::NotRegistered);
        }
        Ok(())
    }

    /// Where course `id` would move to for `folder`, and whether it may: the
    /// course-folder checks against the other courses, and the folder must
    /// be new or empty.
    pub fn move_check(
        &self,
        id: &str,
        folder: &str,
    ) -> Result<(PathBuf, FolderCheck), RegistryError> {
        let own = self.get(id)?.path;
        let path = expand_home(Path::new(folder));
        let others: Vec<PathBuf> = self
            .registered_paths()?
            .into_iter()
            .filter(|p| *p != own)
            .collect();
        let mut check = check_course_folder(&path, &others, &user_home());
        if check.ok() && std::fs::read_dir(&path).is_ok_and(|mut d| d.next().is_some()) {
            check = FolderCheck {
                problem: Some("Choose an empty folder, or a new one.".into()),
                warning: None,
            };
        }
        Ok((path, check))
    }

    /// Point course `id` at its new, already copied folder.
    pub fn relocate(&self, id: &str, root: &Path) -> Result<RegisteredCourse, RegistryError> {
        let root = resolved(&expand_home(root));
        if Course::open(&root)?.info()?.id != id {
            return Err(RegistryError::Conflict(
                "The course in that folder is not this course.".into(),
            ));
        }
        let changed = self
            .connect()?
            .execute(
                "UPDATE workspaces SET path=?1 WHERE id=?2",
                [root.to_string_lossy().as_ref(), id],
            )
            .map_err(|e| match e {
                rusqlite::Error::SqliteFailure(f, _)
                    if f.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    RegistryError::Conflict("Another course is registered in that folder.".into())
                }
                other => RegistryError::Database(other),
            })?;
        if changed == 0 {
            return Err(RegistryError::NotRegistered);
        }
        self.get(id)
    }

    /// Note that a course was opened now.
    pub fn opened(&self, id: &str) -> Result<(), RegistryError> {
        self.connect()?.execute(
            "UPDATE workspaces SET last_opened=?1 WHERE id=?2",
            [&utc_now_iso(), id],
        )?;
        Ok(())
    }

    /// Forget the courses whose folder was in a temporary folder and is
    /// gone: left by a test or script run, they would be retried
    /// forever. A course anywhere else may be on an unplugged drive, so it is
    /// kept. Returns the folders forgotten.
    pub fn forget_vanished_temporary(&self) -> Result<Vec<PathBuf>, RegistryError> {
        let roots = temporary_roots();
        let mut forgotten = Vec::new();
        for (id, path, _) in self.rows("SELECT id, path, last_opened FROM workspaces", [])? {
            let path = PathBuf::from(path);
            if path.exists() || !roots.iter().any(|root| inside(&path, root)) {
                continue;
            }
            match self.remove(&id) {
                Ok(()) => forgotten.push(path),
                Err(RegistryError::NotRegistered) => {} // Removed meanwhile.
                Err(e) => return Err(e),
            }
        }
        Ok(forgotten)
    }

    fn storage_settings(&self) -> PathBuf {
        self.home.join("course-storage.json")
    }

    /// The folder new courses go in when the teacher chose none:
    /// `~/GraderCraft`, or one inside a server home of its own.
    pub fn usual_parent(&self) -> PathBuf {
        resolved(&crate::home::default_courses_dir(&self.home))
    }

    /// The folder new courses go in: the teacher's choice, else
    /// [`Self::usual_parent`].
    pub fn default_parent(&self) -> PathBuf {
        let chosen = std::fs::read_to_string(self.storage_settings())
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|value| value.get("parent")?.as_str().map(str::to_string))
            .filter(|parent| !parent.trim().is_empty());
        match chosen {
            Some(parent) => resolved(&expand_home(Path::new(&parent))),
            None => self.usual_parent(),
        }
    }

    /// Choose the folder new courses go in (`None`: back to the default).
    pub fn set_default_parent(&self, parent: Option<&Path>) -> Result<PathBuf, RegistryError> {
        let parent = match parent {
            Some(parent) => {
                let check = check_parent_folder(parent, &self.registered_paths()?, &user_home());
                if let Some(problem) = check.problem {
                    return Err(RegistryError::Conflict(problem));
                }
                Some(resolved(&expand_home(parent)))
            }
            None => None,
        };
        let text =
            serde_json::json!({ "parent": parent.map(|p| p.to_string_lossy().into_owned()) })
                .to_string();
        let temporary = self.storage_settings().with_extension("tmp");
        std::fs::write(&temporary, text)
            .and_then(|()| std::fs::rename(&temporary, self.storage_settings()))
            .map_err(RegistryError::Settings)?;
        Ok(self.default_parent())
    }

    /// A free folder for a new course in the default place, named after it.
    pub fn destination(&self, details: &CourseDetails) -> Result<PathBuf, RegistryError> {
        let registered = self.registered_paths()?;
        let parent = self.default_parent();
        let name = details.folder_name();
        let mut destination = parent.join(&name);
        let mut suffix = 2;
        while destination.exists() || registered.contains(&destination) {
            destination = parent.join(format!("{name}-{suffix}"));
            suffix += 1;
        }
        Ok(destination)
    }

    /// Create a course, in `folder` or in the default place, and list it.
    pub fn create(
        &self,
        details: &CourseDetails,
        folder: Option<&Path>,
    ) -> Result<RegisteredCourse, RegistryError> {
        let destination = match folder {
            None => self.destination(details)?,
            Some(folder) => {
                let check = check_course_folder(folder, &self.registered_paths()?, &user_home());
                if let Some(problem) = check.problem {
                    return Err(RegistryError::Conflict(problem));
                }
                resolved(&expand_home(folder))
            }
        };
        Course::create(&destination, None)?.set_details(details, true)?;
        self.register(&destination, None)
    }

    fn rows<P: rusqlite::Params>(
        &self,
        sql: &str,
        params: P,
    ) -> Result<Vec<(String, String, Option<String>)>, RegistryError> {
        let db = self.connect()?;
        let mut statement = db.prepare(sql)?;
        let rows = statement
            .query_map(params, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// This server's lasting identity, kept across restarts.
    pub fn id(&self) -> Result<String, RegistryError> {
        Ok(self
            .connect()?
            .query_row("SELECT id FROM instance", [], |row| row.get(0))?)
    }

    pub(crate) fn connect(&self) -> Result<Connection, RegistryError> {
        let db = Connection::open(&self.database)?;
        db.busy_timeout(Duration::from_secs(10))?;
        Ok(db)
    }
}

fn registered((id, path, last_opened): (String, String, Option<String>)) -> RegisteredCourse {
    let path = PathBuf::from(path);
    let course = Course::open(&path)
        .and_then(|course| course.info())
        .map(|info| info.course)
        .unwrap_or_else(|_| CourseDetails {
            number: path
                .file_name()
                .map(|n| n.to_string_lossy().chars().take(120).collect())
                .unwrap_or_default(),
            name: None,
            term: None,
            year: None,
        });
    RegisteredCourse {
        id,
        path,
        last_opened,
        course,
    }
}

/// The system's temporary folders. A course made in one is a test's or a
/// script's.
fn temporary_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for candidate in [
        std::env::temp_dir(),
        "/tmp".into(),
        "/var/tmp".into(),
        "/var/folders".into(),
    ] {
        if candidate.is_dir() {
            let candidate = resolved(&candidate);
            if !roots.contains(&candidate) {
                roots.push(candidate);
            }
        }
    }
    roots
}

/// The person's home folder.
pub fn user_home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn expand_home(path: &Path) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) => user_home().join(rest),
        Err(_) => path.to_path_buf(),
    }
}

/// Now in UTC as ISO 8601 with microseconds and offset:
/// `2026-12-17T09:30:00.123456+00:00`.
pub(crate) fn utc_now_iso() -> String {
    iso_utc(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default(),
    )
}

pub(crate) fn iso_utc(now: Duration) -> String {
    let seconds = now.as_secs() as i64;
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:06}+00:00",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60,
        now.subsec_micros()
    )
}

#[cfg(unix)]
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

#[cfg(not(unix))]
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

#[cfg(unix)]
fn make_private_file(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn make_private_file(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_course_is_relocated_after_the_checks() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("server")).unwrap();
        let details = CourseDetails {
            number: "CS 1".into(),
            name: None,
            term: None,
            year: None,
        };
        let first = registry
            .create(&details, Some(&dir.path().join("one")))
            .unwrap();
        let second = registry
            .create(&details, Some(&dir.path().join("two")))
            .unwrap();
        let (_, check) = registry
            .move_check(&first.id, &second.path.join("in").to_string_lossy())
            .unwrap();
        assert!(check.problem.unwrap().contains("another course"));
        let full = dir.path().join("full");
        std::fs::create_dir_all(&full).unwrap();
        std::fs::write(full.join("x"), b"x").unwrap();
        let (_, check) = registry
            .move_check(&first.id, &full.to_string_lossy())
            .unwrap();
        assert_eq!(
            check.problem.as_deref(),
            Some("Choose an empty folder, or a new one.")
        );
        let (target, check) = registry
            .move_check(&first.id, &dir.path().join("new").to_string_lossy())
            .unwrap();
        assert!(check.ok());

        // Not the same course there yet.
        assert!(matches!(
            registry.relocate(&first.id, &second.path),
            Err(RegistryError::Conflict(_))
        ));
        crate::course_move::copy_course_folder(&first.path, &target, &first.id).unwrap();
        let moved = registry.relocate(&first.id, &target).unwrap();
        assert_eq!(moved.path, resolved(&target));
        assert!(matches!(
            registry.relocate("nope", &target),
            Err(RegistryError::Conflict(_))
        ));
    }

    fn new_course(dir: &Path, folder: &str, number: &str) -> PathBuf {
        let root = dir.join(folder);
        let course = Course::create(&root, Some("teacher")).unwrap();
        course
            .set_details(
                &CourseDetails {
                    number: number.into(),
                    name: None,
                    term: None,
                    year: None,
                },
                true,
            )
            .unwrap();
        course.root().to_path_buf()
    }

    #[test]
    fn courses_are_listed_by_last_opened_then_number() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("server")).unwrap();
        let ids: Vec<String> = [("b", "math 31"), ("a", "CS 146"), ("c", "Bio 1")]
            .iter()
            .map(|(folder, number)| {
                registry
                    .register(&new_course(dir.path(), folder, number), None)
                    .unwrap()
                    .id
            })
            .collect();
        registry.opened(&ids[0]).unwrap();
        let numbers: Vec<String> = registry
            .list()
            .unwrap()
            .into_iter()
            .map(|c| c.course.number)
            .collect();
        assert_eq!(numbers, ["math 31", "Bio 1", "CS 146"]);
        let opened = registry.get(&ids[0]).unwrap().last_opened.unwrap();
        assert_eq!(opened.len(), "2026-12-17T09:30:00.123456+00:00".len());
        assert!(opened.ends_with("+00:00"));
    }

    #[test]
    fn registering_refuses_a_second_copy_and_keeps_a_moved_one() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("server")).unwrap();
        let first = new_course(dir.path(), "first", "CS 146");
        let item = registry.register(&first, None).unwrap();
        let copy = dir.path().join("copy");
        std::fs::create_dir_all(copy.join(".gradercraft")).unwrap();
        std::fs::copy(first.join(DATABASE), copy.join(DATABASE)).unwrap();
        assert!(matches!(
            registry.register(&copy, None),
            Err(RegistryError::Conflict(m)) if m.contains("Another copy")
        ));
        std::fs::remove_dir_all(&first).unwrap();
        let moved = registry.register(&copy, None).unwrap();
        assert_eq!(moved.id, item.id);
        assert_eq!(moved.path, resolved(&copy));
        assert!(moved.available());
    }

    #[test]
    fn a_missing_course_stays_listed_under_its_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("server")).unwrap();
        let root = new_course(dir.path(), "cs146-folder", "CS 146");
        let id = registry.register(&root, None).unwrap().id;
        std::fs::rename(&root, dir.path().join("elsewhere")).unwrap();
        let item = registry.get(&id).unwrap();
        assert_eq!(item.course.number, "cs146-folder");
        assert!(!item.available());
    }

    #[test]
    fn update_remove_and_unknown_ids() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("server")).unwrap();
        let id = registry
            .register(&new_course(dir.path(), "c", "CS 146"), None)
            .unwrap()
            .id;
        let details = CourseDetails {
            number: "CS 147".into(),
            name: Some("Algorithms".into()),
            term: Some("spring".into()),
            year: Some(2027),
        };
        assert_eq!(registry.update(&id, &details).unwrap().course, details);
        registry.remove(&id).unwrap();
        assert!(matches!(
            registry.remove(&id),
            Err(RegistryError::NotRegistered)
        ));
        assert!(matches!(
            registry.get(&id),
            Err(RegistryError::NotRegistered)
        ));
    }

    #[test]
    fn create_uses_a_free_folder_in_the_chosen_place() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("server")).unwrap();
        let parent = dir.path().join("Courses");
        std::fs::create_dir_all(parent.join("cs-146-fall-2026")).unwrap();
        registry.set_default_parent(Some(&parent)).unwrap();
        assert_eq!(registry.default_parent(), resolved(&parent));
        let details = CourseDetails {
            number: "CS 146".into(),
            name: Some("Data Structures".into()),
            term: Some("fall".into()),
            year: Some(2026),
        };
        let item = registry.create(&details, None).unwrap();
        assert_eq!(item.path, resolved(&parent.join("cs-146-fall-2026-2")));
        assert_eq!(item.course, details);
        let inner = item.path.join("inner");
        assert!(matches!(
            registry.create(&details, Some(&inner)),
            Err(RegistryError::Conflict(m)) if m.contains("another course")
        ));
    }

    #[test]
    fn vanished_courses_are_forgotten_only_from_temporary_folders() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("server")).unwrap();
        let root = new_course(dir.path(), "gone", "CS 146");
        registry.register(&root, None).unwrap();
        let kept = new_course(dir.path(), "kept", "CS 147");
        registry.register(&kept, None).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(registry.forget_vanished_temporary().unwrap(), [root]);
        assert_eq!(registry.list().unwrap().len(), 1);
    }

    #[test]
    fn old_registry_details_are_handed_to_the_course() {
        let dir = tempfile::tempdir().unwrap();
        let root = Course::create(&dir.path().join("c"), Some("t")).unwrap();
        let id = root.info().unwrap().id;
        let db = Connection::open(dir.path().join("registry.sqlite3")).unwrap();
        for statement in MIGRATIONS[0].iter().chain(MIGRATIONS[1]) {
            db.execute(statement, []).unwrap();
        }
        db.execute("INSERT INTO instance VALUES ('i')", []).unwrap();
        db.execute(
            "INSERT INTO workspaces (id, number, path, term, year) VALUES (?1, 'CS 146', ?2, 'fall', 2026)",
            [&id, &root.root().to_string_lossy().into_owned()],
        )
        .unwrap();
        db.pragma_update(None, "user_version", 2).unwrap();
        drop(db);
        let registry = Registry::open(dir.path()).unwrap();
        assert_eq!(
            registry.get(&id).unwrap().course.label(),
            "CS 146 Fall 2026"
        );
    }

    #[test]
    fn times_are_written_as_utc_iso_8601() {
        assert_eq!(iso_utc(Duration::ZERO), "1970-01-01T00:00:00.000000+00:00");
        // 2024-02-29 23:59:59.5 UTC (a leap day) and 2026-12-17 09:30:00 UTC.
        assert_eq!(
            iso_utc(Duration::from_millis(1_709_251_199_500)),
            "2024-02-29T23:59:59.500000+00:00"
        );
        assert_eq!(
            iso_utc(Duration::from_secs(1_797_499_800)),
            "2026-12-17T09:30:00.000000+00:00"
        );
    }

    #[test]
    fn the_id_is_created_once_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("server");
        let first = Registry::open(&home).unwrap().id().unwrap();
        assert_eq!(first.len(), 36);
        let again = Registry::open(&home).unwrap().id().unwrap();
        assert_eq!(first, again);
    }

    #[test]
    fn a_fresh_registry_has_the_current_layout() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(dir.path()).unwrap();
        let db = registry.connect().unwrap();
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 4);
        let mut columns: Vec<String> = db
            .prepare("SELECT name FROM pragma_table_info('workspaces')")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        columns.sort();
        assert_eq!(columns, ["id", "last_opened", "path"]);
    }

    #[test]
    fn an_older_registry_is_upgraded_keeping_its_courses() {
        let dir = tempfile::tempdir().unwrap();
        let db = Connection::open(dir.path().join("registry.sqlite3")).unwrap();
        for statement in MIGRATIONS[0] {
            db.execute(statement, []).unwrap();
        }
        db.execute("INSERT INTO instance VALUES ('kept-id')", [])
            .unwrap();
        db.execute(
            "INSERT INTO workspaces VALUES ('c1', 'CS 146', '/courses/cs146', NULL)",
            [],
        )
        .unwrap();
        db.pragma_update(None, "user_version", 1).unwrap();
        drop(db);

        let registry = Registry::open(dir.path()).unwrap();
        assert_eq!(registry.id().unwrap(), "kept-id");
        let db = registry.connect().unwrap();
        let path: String = db
            .query_row("SELECT path FROM workspaces WHERE id='c1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(path, "/courses/cs146");
        let pending: String = db
            .query_row(
                "SELECT number FROM pending_details WHERE id='c1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(pending, "CS 146");
    }

    #[test]
    fn a_newer_registry_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db = Connection::open(dir.path().join("registry.sqlite3")).unwrap();
        db.pragma_update(None, "user_version", 99).unwrap();
        drop(db);
        assert!(matches!(
            Registry::open(dir.path()),
            Err(RegistryError::Newer(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_and_file_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("server");
        Registry::open(&home).unwrap();
        let folder = std::fs::metadata(&home).unwrap().permissions().mode() & 0o777;
        let file = std::fs::metadata(home.join("registry.sqlite3"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!((folder, file), (0o700, 0o600));
    }
}
