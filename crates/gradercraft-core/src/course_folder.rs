//! Where a course may live.
//!
//! A course is a folder holding `.gradercraft/` (its database and files). The
//! teacher may choose that folder, with these checks:
//!
//! - Refused: a folder that already holds, sits inside, or contains another
//!   course; and any folder inside the installed app's folder, which updates
//!   replace.
//! - Warned, not refused: a cloud-sync folder (iCloud Drive, OneDrive,
//!   Dropbox, Google Drive). Syncing can leave a stale or "online only" copy
//!   of the database.
//!
//! Moving a course to another folder is in [`crate::course_move`].

use crate::course::DATABASE;
use std::path::{Component, Path, PathBuf};

/// The outcome of a folder check: a problem refuses the folder, a warning
/// only informs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderCheck {
    pub problem: Option<String>,
    pub warning: Option<String>,
}

impl FolderCheck {
    fn problem(message: &str) -> Self {
        Self {
            problem: Some(message.to_string()),
            warning: None,
        }
    }

    pub fn ok(&self) -> bool {
        self.problem.is_none()
    }
}

/// Whether a new course may be made in `folder`. `registered` are the
/// existing courses' folders; `home` the person's home folder.
pub fn check_course_folder(folder: &Path, registered: &[PathBuf], home: &Path) -> FolderCheck {
    let raw = expand_user(folder, home);
    if !raw.is_absolute() {
        return FolderCheck::problem("Enter the folder's full path.");
    }
    let path = resolved(&raw);
    if let Some(problem) = check_common(&path, home) {
        return FolderCheck::problem(problem);
    }
    if path.join(DATABASE).exists() {
        return FolderCheck::problem("That folder already holds a course. Choose another.");
    }
    for other in registered.iter().map(|p| resolved(p)) {
        if inside(&path, &other) || inside(&other, &path) {
            return FolderCheck::problem(
                "That folder holds, or is inside, another course. Choose another.",
            );
        }
    }
    FolderCheck {
        problem: None,
        warning: cloud_warning(&path, home),
    }
}

/// Whether new courses may be made inside `folder` (the default location).
pub fn check_parent_folder(folder: &Path, registered: &[PathBuf], home: &Path) -> FolderCheck {
    let raw = expand_user(folder, home);
    if !raw.is_absolute() {
        return FolderCheck::problem("Enter the folder's full path.");
    }
    let path = resolved(&raw);
    if let Some(problem) = check_common(&path, home) {
        return FolderCheck::problem(problem);
    }
    if path.join(DATABASE).exists()
        || registered
            .iter()
            .any(|other| inside(&path, &resolved(other)))
    {
        return FolderCheck::problem(
            "That folder is a course. Choose a folder to keep courses in.",
        );
    }
    FolderCheck {
        problem: None,
        warning: cloud_warning(&path, home),
    }
}

/// Where the installer puts the app: updates replace it.
///
/// These are the usual places for an app installed for one person. They are an
/// assumption until GraderCraft has installers, which settle the locations.
pub fn app_folders(home: &Path) -> Vec<PathBuf> {
    let mut found = vec![home.join("Library/Application Support/GraderCraft")];
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".local/share"), PathBuf::from);
    found.push(data_home.join("gradercraft"));
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        found.push(PathBuf::from(local).join("GraderCraft"));
    } else if cfg!(windows) {
        found.push(home.join("AppData/Local/GraderCraft"));
    }
    found.iter().map(|p| resolved(p)).collect()
}

const CLOUD_NAMES: &[(&str, &str)] = &[
    ("onedrive", "OneDrive"),
    ("dropbox", "Dropbox"),
    ("google drive", "Google Drive"),
    ("googledrive", "Google Drive"),
    ("icloud drive", "iCloud Drive"),
    ("iclouddrive", "iCloud Drive"),
];

/// The sync service whose folder holds `path`, if any.
pub fn cloud_service(path: &Path, home: &Path) -> Option<&'static str> {
    let home = resolved(home);
    let path = resolved(path);
    if inside(&path, &home.join("Library/Mobile Documents")) {
        return Some("iCloud Drive");
    }
    if inside(&path, &home.join("Library/CloudStorage")) {
        return Some("a cloud storage folder");
    }
    for part in path.components() {
        let Component::Normal(part) = part else {
            continue;
        };
        let lowered = part.to_string_lossy().to_lowercase();
        for (prefix, label) in CLOUD_NAMES {
            if lowered.starts_with(prefix) {
                return Some(label);
            }
        }
    }
    None
}

fn cloud_warning(path: &Path, home: &Path) -> Option<String> {
    cloud_service(path, home).map(|service| {
        format!(
            "This folder is synced by {service}. Syncing can damage the course \
             database. A folder that is not synced is safer."
        )
    })
}

fn check_common(path: &Path, home: &Path) -> Option<&'static str> {
    if path.exists() && !path.is_dir() {
        return Some("That is a file, not a folder.");
    }
    if app_folders(home).iter().any(|app| inside(path, app)) {
        return Some(
            "That folder is inside GraderCraft's own folder, which updates replace. Choose another.",
        );
    }
    None
}

/// Path parts compared the way the file system does: case matters on Linux
/// only.
fn key(path: &Path) -> Vec<String> {
    path.components()
        .map(|part| {
            let part = part.as_os_str().to_string_lossy();
            if cfg!(target_os = "linux") {
                part.into_owned()
            } else {
                part.to_lowercase()
            }
        })
        .collect()
}

/// `~/...` for a path in the home folder, so a path shown on screen names no
/// account; any other path as it is.
pub fn home_relative(path: &Path, home: &Path) -> String {
    let (path, home) = (resolved(path), resolved(home));
    match path.strip_prefix(&home) {
        Ok(rest) => {
            let parts: Vec<String> = rest
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            format!("~/{}", parts.join("/"))
        }
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// Whether `path` is `root` or below it.
pub fn inside(path: &Path, root: &Path) -> bool {
    key(path).starts_with(&key(root))
}

fn expand_user(path: &Path, home: &Path) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) => home.join(rest),
        Err(_) => path.to_path_buf(),
    }
}

/// The path with links and `..` resolved as far as it exists.
pub fn resolved(path: &Path) -> PathBuf {
    if let Ok(found) = std::fs::canonicalize(path) {
        return found;
    }
    // Resolve the deepest existing parent, then add the rest.
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut missing = Vec::new();
    let mut current = absolute.as_path();
    while let Some(parent) = current.parent() {
        missing.push(current.file_name().map(|n| n.to_os_string()));
        if let Ok(found) = std::fs::canonicalize(parent) {
            let mut out = found;
            for name in missing.into_iter().rev().flatten() {
                out.push(name);
            }
            return out;
        }
        current = parent;
    }
    absolute
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let home = resolved(dir.path());
        (dir, home)
    }

    #[test]
    fn a_relative_folder_or_a_file_is_refused() {
        let (_dir, home) = home();
        let check = check_course_folder(Path::new("courses/cs146"), &[], &home);
        assert_eq!(
            check.problem.as_deref(),
            Some("Enter the folder's full path.")
        );
        std::fs::write(home.join("notes.txt"), "x").unwrap();
        let check = check_course_folder(&home.join("notes.txt"), &[], &home);
        assert_eq!(
            check.problem.as_deref(),
            Some("That is a file, not a folder.")
        );
    }

    #[test]
    fn a_folder_inside_or_around_another_course_is_refused() {
        let (_dir, home) = home();
        let course = home.join("Courses/cs146");
        let registered = [course.clone()];
        for folder in [course.join("inner"), home.join("Courses"), course.clone()] {
            assert!(
                !check_course_folder(&folder, &registered, &home).ok(),
                "{folder:?}"
            );
        }
        assert!(check_course_folder(&home.join("Courses/math31"), &registered, &home).ok());
        assert!(!check_parent_folder(&course.join("inner"), &registered, &home).ok());
        assert!(check_parent_folder(&home.join("Courses"), &registered, &home).ok());
    }

    #[test]
    fn the_app_folder_is_refused() {
        let (_dir, home) = home();
        let folder = home.join("Library/Application Support/GraderCraft/courses");
        assert!(!check_course_folder(&folder, &[], &home).ok());
    }

    #[test]
    fn a_synced_folder_is_allowed_with_a_warning() {
        let (_dir, home) = home();
        let check = check_course_folder(&home.join("Dropbox (School)/cs146"), &[], &home);
        assert!(check.ok());
        assert!(check.warning.unwrap().contains("synced by Dropbox"));
        assert_eq!(
            cloud_service(&home.join("Library/Mobile Documents/x"), &home),
            Some("iCloud Drive")
        );
        assert_eq!(cloud_service(&home.join("Courses"), &home), None);
    }

    #[test]
    fn home_paths_are_shown_from_the_home_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("me");
        std::fs::create_dir_all(home.join("Courses/CS 1")).unwrap();
        assert_eq!(
            home_relative(&home.join("Courses/CS 1"), &home),
            "~/Courses/CS 1"
        );
        let elsewhere = dir.path().join("shared");
        assert_eq!(
            home_relative(&elsewhere, &home),
            resolved(&elsewhere).to_string_lossy()
        );
    }
}
