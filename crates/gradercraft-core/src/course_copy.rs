//! A course copy: one file holding a whole course, opened again as a new
//! course.
//!
//! The file is a zip, encrypted (see [`crate::encryption`]) when a
//! passphrase is given:
//!
//! - `course/.gradercraft/workspace.sqlite3`: the database as of one moment;
//! - `course/.gradercraft/assets/...` and `.../feedback/...`: only the files
//!   the database names;
//! - `course/.gradercraft/assignments/<id>/.gradercraft/...`: each uploaded
//!   scan (`batch.json`, `original.pdf`) and `submission-ids.json`;
//! - `Readable/grades.csv` and `README.txt`, for people; never read back;
//! - `manifest.json`: the format, the app and course versions, the course,
//!   and the size and SHA-256 of every other file.
//!
//! Working files (crops, page pictures) are left out: the app makes them
//! again. Saving never replaces a file, and opening never writes into an
//! existing course: nothing is put in place until every file checks out.
//! A copy holding any file not listed above, a link, or an asset not named
//! by its own SHA-256 is refused as a whole.

use crate::course::{Course, CourseDetails, CourseError, DATABASE, VERSION, discover};
use crate::encryption::{self, EncryptionError, Encryptor};
use crate::next_term::{ASSET, files_named};
use crate::registry::{RegisteredCourse, Registry, RegistryError, utc_now_iso};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// What a course copy's file name ends in.
pub const SUFFIX: &str = ".gradercraft-copy";

const APP: &str = "gradercraft-course-copy";
const FORMAT: u32 = 1;
const MANIFEST: &str = "manifest.json";
const README: &str = "README.txt";
const GRADES: &str = "Readable/grades.csv";
/// Where a course's own files are, inside the copy.
const STATE: &str = "course/.gradercraft/";
const OWN_FOLDER: &str = ".gradercraft";
/// The largest manifest read: some 100 bytes a file.
const MANIFEST_LIMIT: u64 = 64 * 1024 * 1024;

static FEEDBACK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"feedback/[A-Za-z0-9_-]+/[0-9]+/[0-9]+\.pdf").expect("feedback regex")
});

/// The other files of a course's own folder a copy may hold, besides the
/// database and its assets: a feedback PDF, and an assignment's scan records
/// and scanned PDFs (assignment and batch ids are letters, digits and `-`).
/// Anchored at both ends, so the whole name must match.
static KEPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:feedback/[A-Za-z0-9_-]+/[0-9]+/[0-9]+\.pdf|assignments/[A-Za-z0-9-]+/\.gradercraft/(?:submission-ids\.json|scans/[A-Za-z0-9-]+/(?:batch\.json|original\.pdf)))$",
    )
    .expect("kept files regex")
});

/// A course copy could not be saved or opened; the message is for the
/// teacher.
#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    #[error("This course copy is locked. Enter its passphrase.")]
    PassphraseNeeded,
    #[error("Wrong passphrase, or the copy has been damaged or changed.")]
    WrongPassphrase,
    #[error("This file is not a GraderCraft course copy, or it is damaged.")]
    NotACopy,
    #[error(
        "This course copy was made by a newer GraderCraft. Update GraderCraft, then open it again."
    )]
    Newer,
    #[error("{0}")]
    Refused(String),
    #[error("The files could not be read or written: {0}. Check that there is free space.")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Course(#[from] CourseError),
    #[error(transparent)]
    Registry(#[from] RegistryError),
}

impl From<rusqlite::Error> for CopyError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(e.into())
    }
}

impl From<zip::result::ZipError> for CopyError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::Io(e.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedCopy {
    pub path: PathBuf,
    pub size: u64,
    pub encrypted: bool,
    /// Files the course names that were already gone.
    pub missing: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    app: String,
    format: u32,
    #[serde(default)]
    app_version: String,
    #[serde(default)]
    schema_version: i64,
    #[serde(default)]
    created: String,
    #[serde(default)]
    course: serde_json::Value,
    #[serde(default)]
    missing: Vec<String>,
    files: BTreeMap<String, FileRecord>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct FileRecord {
    size: u64,
    sha256: String,
}

/// `<Course> – <date>.gradercraft-copy`, a name every system accepts.
fn copy_name(course: &CourseDetails, date: &str) -> String {
    let label = [Some(course.number.as_str()), course.name.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(|c: char| c.is_control() || "\\/:*?\"<>|".contains(c), " ");
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let label: String = label.trim_matches([' ', '.']).chars().take(100).collect();
    let label = label.trim_end_matches([' ', '.']);
    let label = if label.is_empty() { "Course" } else { label };
    format!("{label} – {date}{SUFFIX}")
}

/// Save the course in `root` as one new file in `folder`, encrypted when a
/// passphrase is given. The course may be in use. `progress` is told each
/// step, in words for the teacher.
pub fn save(
    root: &Path,
    folder: &Path,
    passphrase: Option<&str>,
    progress: &dyn Fn(&str),
) -> Result<SavedCopy, CopyError> {
    let root = Course::resolved_root(root);
    if !root.join(DATABASE).is_file() {
        return Err(CopyError::Refused(
            "There is no course in this folder.".into(),
        ));
    }
    let folder = folder.canonicalize()?;
    if folder.starts_with(&root) {
        return Err(CopyError::Refused(
            "Save the copy outside the course folder.".into(),
        ));
    }
    let working = tempfile::Builder::new()
        .prefix(".gradercraft-copy-")
        .tempdir_in(&folder)?;
    progress("Copying the grades database…");
    // A course without a number is called by its folder's name, so the
    // snapshot's folder keeps it.
    let named = root.file_name().unwrap_or("Course".as_ref());
    let snapshot = snapshot(&root, &working.path().join("course").join(named))?;
    let details = snapshot.info()?.course;
    let date: String = snapshot
        .read(|db| Ok(db.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))?))?;

    let made = working.path().join("copy");
    let out = BufWriter::new(crate::settings::create_private(&made)?);
    let packing = Packing {
        root: &root,
        snapshot: &snapshot,
        details: &details,
    };
    progress(match passphrase {
        Some(_) => "Packing and encrypting scans, papers and feedback…",
        None => "Packing scans, papers and feedback…",
    });
    let (out, missing) = match passphrase {
        Some(passphrase) => {
            let sealed = Encryptor::new(out, passphrase).map_err(encryption_error)?;
            let (sealed, missing) = packing.write(sealed)?;
            (sealed.finish()?, missing)
        }
        None => packing.write(out)?,
    };
    out.into_inner()
        .map_err(std::io::IntoInnerError::into_error)?
        .sync_all()?;
    let target = folder.join(copy_name(&details, &date));
    place(&made, &target)?;
    Ok(SavedCopy {
        size: std::fs::metadata(&target)?.len(),
        path: target,
        encrypted: passphrase.is_some(),
        missing,
    })
}

/// The database as of one moment, as a course of its own in `folder`, in
/// this version's layout. The live course is not touched.
fn snapshot(root: &Path, folder: &Path) -> Result<Course, CopyError> {
    let copy = folder.join(DATABASE);
    std::fs::create_dir_all(folder.join(OWN_FOLDER))?;
    let live = rusqlite::Connection::open(root.join(DATABASE))?;
    live.busy_timeout(std::time::Duration::from_secs(10))?;
    live.execute("VACUUM INTO ?1", [copy.to_string_lossy()])?;
    drop(live);
    crate::course::make_private_file(&copy)?;
    check_database(&copy).map_err(|e| match e {
        CopyError::Newer => CopyError::Course(CourseError::Incompatible),
        _ => CopyError::Refused(
            "The course database failed its integrity check, so no copy was saved.".into(),
        ),
    })?;
    Ok(Course::open(folder)?)
}

/// What goes in a copy.
struct Packing<'a> {
    root: &'a Path,
    snapshot: &'a Course,
    details: &'a CourseDetails,
}

impl Packing<'_> {
    /// Write the zip to `out` in one pass: files go from the course straight
    /// into it, so no unencrypted copy of student work is written to disk
    /// beside the database snapshot.
    fn write<W: Write>(&self, out: W) -> Result<(W, Vec<String>), CopyError> {
        let mut archive = Archive {
            zip: ZipWriter::new_stream(out),
            files: BTreeMap::new(),
        };
        let created = format!("{}Z", &utc_now_iso()[..19]);
        archive.text(GRADES, &self.grades()?)?;
        archive.text(README, &self.readme(&created))?;
        let state = self.root.join(OWN_FOLDER);
        let mut names = files_named(self.snapshot, &ASSET)?;
        names.extend(files_named(self.snapshot, &FEEDBACK)?);
        let mut missing = Vec::new();
        for name in names {
            if !archive.file(&format!("{STATE}{name}"), &state.join(&name))? {
                missing.push(name);
            }
        }
        for name in self.scans(&state)? {
            archive.file(&format!("{STATE}{name}"), &state.join(&name))?;
        }
        archive.file(&format!("course/{DATABASE}"), self.snapshot.database())?;
        let manifest = Manifest {
            app: APP.into(),
            format: FORMAT,
            app_version: env!("CARGO_PKG_VERSION").into(),
            schema_version: VERSION,
            created,
            course: serde_json::to_value(self.details).map_err(std::io::Error::other)?,
            missing: missing.clone(),
            files: std::mem::take(&mut archive.files),
        };
        let text = serde_json::to_string_pretty(&manifest).map_err(std::io::Error::other)?;
        archive.text(MANIFEST, &text)?;
        Ok((archive.zip.finish()?.into_inner(), missing))
    }

    /// The scan files of every assignment, relative to the course's own
    /// folder.
    fn scans(&self, state: &Path) -> Result<BTreeSet<String>, CopyError> {
        let mut found = BTreeSet::new();
        for assignment in self.snapshot.assignments()? {
            let id = assignment.id;
            if id.is_empty() || id.starts_with('.') || id.contains(['/', '\\']) {
                continue;
            }
            let own = format!("assignments/{id}/{OWN_FOLDER}");
            let ids = format!("{own}/submission-ids.json");
            if state.join(&ids).is_file() {
                found.insert(ids);
            }
            let entries = match std::fs::read_dir(state.join(&own).join("scans")) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            for entry in entries {
                let batch = entry?.file_name().to_string_lossy().into_owned();
                let record = format!("{own}/scans/{batch}/batch.json");
                if !state.join(&record).is_file() {
                    continue;
                }
                found.insert(record);
                let pdf = format!("{own}/scans/{batch}/original.pdf");
                if state.join(&pdf).is_file() {
                    found.insert(pdf);
                }
            }
        }
        Ok(found)
    }

    /// Every score, for a spreadsheet.
    fn grades(&self) -> Result<String, CopyError> {
        let mut csv = String::from("Assignment,Student,Student ID,Version,Question,Points\r\n");
        for assignment in self.snapshot.assignments()? {
            for paper in self.snapshot.submissions(&assignment.id)? {
                for (question, points) in &paper.question_scores {
                    let cells = [
                        csv_text(&assignment.title),
                        csv_text(&paper.student_name),
                        csv_text(&paper.student_id),
                        csv_text(paper.version.as_deref().unwrap_or("")),
                        csv_text(question),
                        points.map_or_else(String::new, |p| p.to_string()),
                    ];
                    csv.push_str(&cells.join(","));
                    csv.push_str("\r\n");
                }
            }
        }
        Ok(csv)
    }

    fn readme(&self, created: &str) -> String {
        format!(
            "GraderCraft course copy\n\
             =======================\n\n\
             Course: {}\n\
             Saved: {created}\n\
             GraderCraft {} (course format {VERSION})\n\n\
             Open this file in GraderCraft with \"Open a course copy…\" on the course\n\
             list to get the course back with every grade, comment and history entry.\n\n\
             {GRADES} lists every score for people to read. GraderCraft never reads\n\
             it back: changes made there are not part of the course.\n",
            self.details.label(),
            env!("CARGO_PKG_VERSION"),
        )
    }
}

/// A cell of text: quoted when it must be, and never a formula a spreadsheet
/// would run.
fn csv_text(value: &str) -> String {
    let value = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

/// A zip being written, with what the manifest says of each file.
struct Archive<W: Write> {
    zip: ZipWriter<zip::write::StreamWriter<W>>,
    files: BTreeMap<String, FileRecord>,
}

impl<W: Write> Archive<W> {
    fn text(&mut self, name: &str, text: &str) -> Result<(), CopyError> {
        self.add(name, &mut text.as_bytes())
    }

    /// Add a file; `false` when it is not there.
    fn file(&mut self, name: &str, path: &Path) -> Result<bool, CopyError> {
        if !path.is_file() {
            return Ok(false);
        }
        self.add(name, &mut File::open(path)?)?;
        Ok(true)
    }

    fn add(&mut self, name: &str, from: &mut impl Read) -> Result<(), CopyError> {
        // Scans and pictures are compressed already.
        let packed = [".pdf", ".png", ".jpg", ".jpeg", ".webp"]
            .iter()
            .any(|end| name.ends_with(end));
        let options = SimpleFileOptions::default()
            .compression_method(if packed {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            })
            .large_file(true);
        self.zip.start_file(name, options)?;
        let record = copy_measured(from, &mut self.zip)?;
        self.files.insert(name.to_string(), record);
        Ok(())
    }
}

/// Copy everything, and say how much it was and its SHA-256.
fn copy_measured(from: &mut impl Read, to: &mut impl Write) -> std::io::Result<FileRecord> {
    let mut digest = Sha256::new();
    let mut size = 0;
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        digest.update(&buffer[..read]);
        to.write_all(&buffer[..read])?;
        size += read as u64;
    }
    Ok(FileRecord {
        size,
        sha256: digest
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    })
}

/// Move a finished file to `target` without ever replacing one.
fn place(made: &Path, target: &Path) -> Result<(), CopyError> {
    let exists = || {
        CopyError::Refused(format!(
            "{} already exists. Choose another folder.",
            target.file_name().unwrap_or_default().to_string_lossy()
        ))
    };
    match std::fs::hard_link(made, target) {
        Ok(()) => Ok(()), // The first name goes with the working folder.
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(exists()),
        // Drives without hard links (exFAT, some network shares).
        Err(_) if target.exists() => Err(exists()),
        Err(_) => Ok(std::fs::rename(made, target)?),
    }
}

fn encryption_error(e: EncryptionError) -> CopyError {
    match e {
        EncryptionError::Unreadable => CopyError::NotACopy,
        EncryptionError::Refused => CopyError::WrongPassphrase,
        EncryptionError::NoPassphrase => CopyError::PassphraseNeeded,
        EncryptionError::Io(e) => CopyError::Io(e),
    }
}

/// Open a course copy as a new course in the folder new courses go in, and
/// add it to the list. `name` is the file's own name, for a course without a
/// number.
pub fn open_as_course(
    registry: &Registry,
    file: &Path,
    name: &str,
    passphrase: Option<&str>,
) -> Result<RegisteredCourse, CopyError> {
    let parent = registry.default_parent();
    let root = unpack(file, &parent, passphrase, |details| {
        let named = CourseDetails {
            number: name.strip_suffix(SUFFIX).unwrap_or(name).to_string(),
            name: None,
            term: None,
            year: None,
        };
        Ok(registry.destination(details.unwrap_or(&named))?)
    })?;
    registry.register(&root, None).map_err(|e| {
        // It is on no list, and the copy is still there to open again.
        let _ = std::fs::remove_dir_all(&root);
        e.into()
    })
}

/// Unpack a course copy into a new folder in `parent`, chosen by
/// `destination` from the course's details. The course gets a new id, so it
/// can be listed beside the one it was copied from.
fn unpack(
    file: &Path,
    parent: &Path,
    passphrase: Option<&str>,
    destination: impl FnOnce(Option<&CourseDetails>) -> Result<PathBuf, CopyError>,
) -> Result<PathBuf, CopyError> {
    if discover(parent).is_some() {
        return Err(CopyError::Refused(
            "The folder for new courses is inside another course. Choose another in Settings → Course storage.".into(),
        ));
    }
    std::fs::create_dir_all(parent)?;
    let working = tempfile::Builder::new()
        .prefix(".gradercraft-open-")
        .tempdir_in(parent)?;
    let unpacked = working.path().join("course");
    if encryption::is_encrypted(file)? {
        let passphrase = passphrase.ok_or(CopyError::PassphraseNeeded)?;
        free_space_for(std::fs::metadata(file)?.len(), parent)?;
        let plain = working.path().join("copy.zip");
        let mut out = BufWriter::new(crate::settings::create_private(&plain)?);
        encryption::decrypt(BufReader::new(File::open(file)?), &mut out, passphrase)
            .map_err(encryption_error)?;
        out.flush()?;
        drop(out);
        extract(File::open(&plain)?, &unpacked)?;
        std::fs::remove_file(&plain)?;
    } else {
        extract(File::open(file)?, &unpacked)?;
    }
    let database = unpacked.join(DATABASE);
    if !database.is_file() {
        return Err(CopyError::Refused(
            "This course copy has no course database.".into(),
        ));
    }
    crate::course::make_private_file(&database)?;
    check_database(&database)?;
    let course = Course::open(&unpacked)?; // Brings an older copy up to date.
    let details = {
        let db = rusqlite::Connection::open(&database)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        let changed = db.execute(
            "UPDATE workspace SET id=?1",
            [uuid::Uuid::new_v4().to_string()],
        )?;
        if changed != 1 {
            return Err(CopyError::NotACopy);
        }
        let numbered: bool = db.query_row(
            "SELECT coalesce(number, '') <> '' FROM workspace",
            [],
            |row| row.get(0),
        )?;
        numbered.then(|| course.info().map(|info| info.course))
    }
    .transpose()?;
    let target = destination(details.as_ref())?;
    if target.exists() {
        return Err(CopyError::Refused(format!(
            "{} already exists. Try again.",
            target.display()
        )));
    }
    std::fs::rename(&unpacked, &target)?;
    Ok(target)
}

fn free_space_for(needed: u64, folder: &Path) -> Result<(), CopyError> {
    // A drive that cannot say how much is free fails later, at the write.
    if fs4::available_space(folder).is_ok_and(|free| needed > free) {
        return Err(CopyError::Refused(format!(
            "Not enough free space: the course needs {:.1} MB.",
            needed as f64 / 1e6
        )));
    }
    Ok(())
}

/// Whether a name in a copy stays inside the folder it is unpacked to, on
/// every system.
fn safe_name(name: &str) -> bool {
    !name.contains(['\\', ':', '\0'])
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Refuse a file a course copy never holds. A copy holds the database, the
/// two files for people (`README.txt`, `Readable/grades.csv`, never
/// unpacked), assets, feedback PDFs and scans (see the module comment).
/// An asset must be named by its own SHA-256 as the manifest records it, so
/// it cannot claim to be a different picture than it is. Anything else (an
/// HTML page, an SVG drawing, a file in another folder) could be shown by
/// the browser as a page on GraderCraft's own address, so it stops the whole
/// copy rather than being skipped.
fn check_entry(name: &str, record: &FileRecord) -> Result<(), CopyError> {
    if name == README || name == GRADES || name == format!("course/{DATABASE}") {
        return Ok(());
    }
    let own = name.strip_prefix(STATE).unwrap_or_default();
    if let Some(asset) = own.strip_prefix("assets/")
        && crate::course_service::asset_type(asset).is_some()
    {
        // The name is `<hash>.<extension>`; the content is checked against
        // the manifest's hash when it is unpacked.
        let hash = asset.split_once('.').map_or("", |(hash, _)| hash);
        if hash != record.sha256 {
            return Err(CopyError::Refused(format!(
                "The course copy is damaged: {name} does not match its name."
            )));
        }
        return Ok(());
    }
    if KEPT.is_match(own) {
        return Ok(());
    }
    Err(CopyError::Refused(format!(
        "This course copy holds a file GraderCraft does not make ({name}), so it was not opened."
    )))
}

/// Check the manifest against what the zip holds and write the course's own
/// files to `destination`, each checked against its size and SHA-256. Every
/// name is checked before anything is written; a copy that fails a check
/// part way leaves its files in the working folder, which the caller removes.
fn extract(file: impl Read + Seek, destination: &Path) -> Result<(), CopyError> {
    let damaged = |_| CopyError::NotACopy;
    let mut zip = ZipArchive::new(BufReader::new(file)).map_err(damaged)?;
    let mut text = Vec::new();
    zip.by_name(MANIFEST)
        .map_err(damaged)?
        .take(MANIFEST_LIMIT)
        .read_to_end(&mut text)
        .map_err(|_| CopyError::NotACopy)?;
    // The version first: a newer manifest may hold anything else.
    let value: serde_json::Value =
        serde_json::from_slice(&text).map_err(|_| CopyError::NotACopy)?;
    if value["app"] != APP {
        return Err(CopyError::NotACopy);
    }
    if value["format"] != FORMAT {
        return Err(CopyError::Newer);
    }
    let manifest: Manifest = serde_json::from_value(value).map_err(|_| CopyError::NotACopy)?;
    let mut held = BTreeSet::new();
    for name in zip.file_names() {
        held.insert(name.map_err(damaged)?.into_owned());
    }
    held.remove(MANIFEST);
    if !held.iter().eq(manifest.files.keys()) || !held.iter().all(|name| safe_name(name)) {
        return Err(CopyError::NotACopy);
    }
    for (name, record) in &manifest.files {
        check_entry(name, record)?;
    }
    // A link or folder entry is never written by GraderCraft; a link could
    // point anywhere on the computer once unpacked.
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(damaged)?;
        if entry.is_symlink() || entry.is_dir() {
            return Err(CopyError::Refused(format!(
                "This course copy holds a link or folder GraderCraft does not make ({}), so it was not opened.",
                entry.name().map_err(damaged)?
            )));
        }
    }
    let wanted: Vec<(&String, &FileRecord)> = manifest
        .files
        .iter()
        .filter(|(name, _)| name.starts_with(STATE))
        .collect();
    let needed = wanted
        .iter()
        .try_fold(0u64, |sum, (_, record)| sum.checked_add(record.size))
        .ok_or(CopyError::NotACopy)?;
    std::fs::create_dir_all(destination)?;
    free_space_for(needed, destination)?;
    for (name, expected) in wanted {
        let target = destination.join(name.trim_start_matches("course/"));
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut out = File::create_new(&target)?;
        // One byte more than it should be is enough to refuse it, so a file
        // that unpacks to far more than it says cannot fill the drive.
        let mut from = zip
            .by_name(name)
            .map_err(damaged)?
            .take(expected.size.saturating_add(1));
        let copied = copy_measured(&mut from, &mut out).map_err(|e| match e.kind() {
            std::io::ErrorKind::InvalidData
            | std::io::ErrorKind::InvalidInput
            | std::io::ErrorKind::UnexpectedEof => CopyError::NotACopy,
            _ => CopyError::Io(e),
        })?;
        if copied != *expected {
            return Err(CopyError::Refused(format!(
                "The course copy is damaged: {name} does not match."
            )));
        }
    }
    Ok(())
}

/// Refuse a database this version cannot use or that is damaged.
fn check_database(database: &Path) -> Result<(), CopyError> {
    let unreadable =
        |_| CopyError::Refused("The course database in this copy cannot be read.".into());
    let db = rusqlite::Connection::open(database).map_err(unreadable)?;
    // Nothing in a file from elsewhere may call functions with side effects.
    db.pragma_update(None, "trusted_schema", "OFF")
        .map_err(unreadable)?;
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(unreadable)?;
    if version > VERSION {
        return Err(CopyError::Newer);
    }
    let result: String = db
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(unreadable)?;
    if result != "ok" {
        return Err(CopyError::Refused(
            "The course database in this copy failed its integrity check.".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
