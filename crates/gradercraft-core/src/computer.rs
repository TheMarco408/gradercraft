//! Facts about this computer for Help and Setup, what a course's files take,
//! and showing a course's folder. A fact that cannot be read is `None`, so
//! the page always loads.

use crate::course::{BACKUPS, DATABASE};
use crate::course_folder::{home_relative, resolved};
use crate::course_service::OWN_FOLDER;
use crate::registry::user_home;
use crate::tool;
use serde::Serialize;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// The contract's `ComputerDetails`.
#[derive(Debug, Serialize)]
pub struct ComputerDetails {
    pub app_version: String,
    pub os_name: String,
    pub os_version: String,
    pub architecture: String,
    pub computer_name: Option<String>,
    pub processor: Option<String>,
    pub cores: Option<usize>,
    pub physical_cores: Option<usize>,
    pub memory_bytes: Option<u64>,
    pub tesseract_version: Option<String>,
    /// The folder new courses go in, `~/...` when in the home folder.
    pub courses_folder: String,
    pub disk_free_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
}

/// This computer, with the space on the drive of `courses`.
pub fn details(courses: &Path) -> ComputerDetails {
    let (os_name, os_version) = system();
    let drive = existing(courses);
    ComputerDetails {
        app_version: env!("CARGO_PKG_VERSION").into(),
        os_name,
        os_version,
        architecture: std::env::consts::ARCH.into(),
        computer_name: computer_name(),
        processor: processor(),
        cores: std::thread::available_parallelism().ok().map(Into::into),
        physical_cores: physical_cores(),
        memory_bytes: memory(),
        tesseract_version: tesseract_version(),
        courses_folder: home_relative(courses, &user_home()),
        disk_free_bytes: fs4::available_space(&drive).ok(),
        disk_total_bytes: fs4::total_space(&drive).ok(),
    }
}

/// The folder itself, or the nearest one above it that exists.
pub(crate) fn existing(folder: &Path) -> std::path::PathBuf {
    let path = resolved(folder);
    path.ancestors()
        .find(|p| p.exists())
        .unwrap_or(&path)
        .to_path_buf()
}

fn sysctl(name: &str) -> Option<String> {
    tool::line("/usr/sbin/sysctl", &["-n", name])
}

/// `key: value` or `key=value` from a system text file, without quotes.
fn fact(file: &str, key: &str, separator: char) -> Option<String> {
    std::fs::read_to_string(file)
        .ok()?
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(separator)?;
            (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
        })
}

fn system() -> (String, String) {
    let unknown = || "unknown version".to_string();
    if cfg!(target_os = "macos") {
        let version = tool::line("/usr/bin/sw_vers", &["-productVersion"]);
        ("macOS".into(), version.unwrap_or_else(unknown))
    } else if cfg!(windows) {
        // "Microsoft Windows [Version 10.0.26100.1]"
        let version = tool::line("cmd", &["/C", "ver"]).and_then(|text| {
            let after = text.split("Version ").nth(1)?;
            Some(after.trim_end_matches(']').to_string())
        });
        ("Windows".into(), version.unwrap_or_else(unknown))
    } else {
        let release = |key| fact("/etc/os-release", key, '=');
        (
            release("NAME").unwrap_or_else(|| "Linux".into()),
            release("VERSION_ID").unwrap_or_else(unknown),
        )
    }
}

fn computer_name() -> Option<String> {
    if cfg!(target_os = "macos") {
        tool::line("/usr/sbin/scutil", &["--get", "ComputerName"])
    } else if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        let name = std::fs::read_to_string("/etc/hostname").ok()?;
        Some(name.trim().to_string()).filter(|n| !n.is_empty())
    }
}

fn processor() -> Option<String> {
    if cfg!(target_os = "macos") {
        sysctl("machdep.cpu.brand_string")
    } else if cfg!(windows) {
        std::env::var("PROCESSOR_IDENTIFIER").ok()
    } else {
        fact("/proc/cpuinfo", "model name", ':')
    }
}

fn physical_cores() -> Option<usize> {
    if cfg!(target_os = "macos") {
        return sysctl("hw.physicalcpu")?.parse().ok();
    }
    None
}

fn memory() -> Option<u64> {
    if cfg!(target_os = "macos") {
        return sysctl("hw.memsize")?.parse().ok();
    }
    let text = fact("/proc/meminfo", "MemTotal", ':')?;
    let kilobytes: u64 = text.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

/// The version of Tesseract, when the teacher has it installed.
pub fn tesseract_version() -> Option<String> {
    let first = tool::line("tesseract", &["--version"])?;
    let version = first.lines().next()?.strip_prefix("tesseract ")?;
    Some(version.trim_start_matches('v').to_string())
}

/// What a course's files take.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct CourseFiles {
    pub database_bytes: u64,
    pub scans_bytes: u64,
    pub files_bytes: u64,
    pub feedback_bytes: u64,
    pub other_bytes: u64,
    pub total_bytes: u64,
    pub file_count: u64,
    pub assignments: i64,
    pub submissions: i64,
    pub disk_free_bytes: Option<u64>,
}

/// Measure the course in `root`; `None` when its database is not there.
pub fn course_files(root: &Path) -> Option<CourseFiles> {
    if !root.join(DATABASE).is_file() {
        return None;
    }
    let mut found = CourseFiles {
        disk_free_bytes: fs4::available_space(root).ok(),
        ..CourseFiles::default()
    };
    let own = root.join(OWN_FOLDER);
    let mut pending = vec![own.clone()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                pending.push(path);
                continue;
            }
            // The entry's own size: a link is not followed.
            let size = entry.metadata().map_or(0, |m| m.len());
            *part(&mut found, path.strip_prefix(&own).unwrap_or(&path)) += size;
            found.total_bytes += size;
            found.file_count += 1;
        }
    }
    let count = |table: &str| -> Option<i64> {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY;
        let db = rusqlite::Connection::open_with_flags(root.join(DATABASE), flags).ok()?;
        db.busy_timeout(Duration::from_secs(5)).ok()?;
        db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .ok()
    };
    found.assignments = count("assignments").unwrap_or(0);
    found.submissions = count("submissions").unwrap_or(0);
    Some(found)
}

/// Which sum a file of the course belongs to.
fn part<'a>(found: &'a mut CourseFiles, relative: &Path) -> &'a mut u64 {
    let parts: Vec<_> = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    match parts.first().map(AsRef::as_ref) {
        // The database, and its copies from before each layout upgrade.
        Some(name) if name.starts_with("workspace.sqlite3") || name == BACKUPS => {
            &mut found.database_bytes
        }
        Some("assets") => &mut found.files_bytes,
        Some("feedback") => &mut found.feedback_bytes,
        Some("assignments") if parts.iter().any(|p| p == "scans") => &mut found.scans_bytes,
        _ => &mut found.other_bytes,
    }
}

/// Show a folder in Finder, Explorer or the file manager.
pub fn show_folder(folder: &Path) -> Result<(), String> {
    if !folder.is_dir() {
        return Err("it is not there.".into());
    }
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut command = Command::new(program);
    command.arg(folder);
    match tool::run(command, None, Duration::from_secs(10)) {
        // Explorer says it failed even when the window opened.
        Ok(Some(answer)) if answer.ok || cfg!(windows) => Ok(()),
        Ok(Some(answer)) => Err(answer.stderr.trim().to_string()),
        Ok(None) => Err(format!("{program} did not answer.")),
        Err(e) => Err(format!("{program} could not start: {e}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::Course;

    #[test]
    fn this_computer_is_described_even_for_a_folder_not_made_yet() {
        let dir = tempfile::tempdir().unwrap();
        let found = details(&dir.path().join("not/made"));
        assert!(!found.os_name.is_empty() && !found.architecture.is_empty());
        assert!(found.disk_free_bytes.unwrap() <= found.disk_total_bytes.unwrap());
        if cfg!(target_os = "macos") {
            assert!(found.memory_bytes.unwrap() > 1 << 30);
            assert!(found.processor.is_some() && found.physical_cores.is_some());
        }
    }

    #[test]
    fn course_files_are_counted_by_kind() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(course_files(dir.path()), None);
        let course = Course::create(dir.path(), None).unwrap();
        course
            .write(|db| {
                db.execute("INSERT INTO assignments VALUES ('a', 'Quiz', '')", [])?;
                Ok(())
            })
            .unwrap();
        let own = course.root().join(OWN_FOLDER);
        for (name, size) in [
            ("assets/x.png", 10),
            ("feedback/a/1/1.pdf", 20),
            ("assignments/a/.gradercraft/scans/b/original.pdf", 30),
            ("assignments/a/.gradercraft/qa.md", 5),
        ] {
            let path = own.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; size]).unwrap();
        }
        // Beside the course's own folder: the teacher's, not counted.
        std::fs::write(dir.path().join("notes.txt"), "mine").unwrap();
        let found = course_files(course.root()).unwrap();
        assert_eq!(
            (
                found.files_bytes,
                found.feedback_bytes,
                found.scans_bytes,
                found.other_bytes
            ),
            (10, 20, 30, 5)
        );
        assert!(found.database_bytes > 0);
        assert_eq!(found.total_bytes, found.database_bytes + 65);
        assert_eq!((found.assignments, found.submissions), (1, 0));
    }

    #[test]
    fn copies_from_before_an_upgrade_count_as_the_database() {
        let mut found = CourseFiles::default();
        let copy = Path::new(BACKUPS).join("workspace-layout-22-2026-12-25.sqlite3");
        *part(&mut found, &copy) += 40;
        *part(
            &mut found,
            Path::new(DATABASE).file_name().unwrap().as_ref(),
        ) += 2;
        assert_eq!(found.database_bytes, 42);
    }

    #[test]
    fn a_folder_that_is_gone_is_not_shown() {
        assert!(show_folder(Path::new("/no/such/folder")).is_err());
    }
}
