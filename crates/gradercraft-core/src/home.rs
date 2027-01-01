//! Where the server keeps its own files (the course registry, settings).
//!
//! Tests and scripts set [`HOME_ENV`] to a scratch folder so they never
//! change the person's real course list.

use crate::course_folder::resolved;
use std::path::{Path, PathBuf};

/// Environment variable that overrides the server home (tests and scripts
/// use it so they never touch the person's real course list).
pub const HOME_ENV: &str = "GRADERCRAFT_SERVER_HOME";

/// The server home: `$GRADERCRAFT_SERVER_HOME`, else `~/.gradercraft`.
pub fn resolve_data_home() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let chosen = match std::env::var_os(HOME_ENV) {
        Some(value) if !value.is_empty() => expand_user(Path::new(&value), &home),
        _ => home.join(".gradercraft"),
    };
    std::path::absolute(&chosen).unwrap_or(chosen)
}

/// The folder new courses are created in by default, for the server home
/// `server_home`: `~/GraderCraft` for the usual one (`~/.gradercraft`), else
/// `courses` inside it. So a test or script with its own server home does not
/// leave courses among the person's real ones.
pub fn default_courses_dir(server_home: &Path) -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    courses_dir_for(server_home, &home)
}

/// [`default_courses_dir`] for a person whose home folder is `home`.
fn courses_dir_for(server_home: &Path, home: &Path) -> PathBuf {
    // Links are resolved, so another way to write the usual place is still
    // the usual place.
    if resolved(server_home) == resolved(&home.join(".gradercraft")) {
        home.join("GraderCraft")
    } else {
        server_home.join("courses")
    }
}

fn expand_user(path: &Path, home: &Path) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) => home.join(rest),
        Err(_) => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_usual_server_home_uses_the_real_courses_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        assert_eq!(
            courses_dir_for(&home.join(".gradercraft"), home),
            home.join("GraderCraft")
        );
        // The same place written another way. Both folders must be there for
        // `..` to be resolved, as the server home is once GraderCraft runs.
        std::fs::create_dir(home.join(".gradercraft")).unwrap();
        std::fs::create_dir(home.join("other")).unwrap();
        assert_eq!(
            courses_dir_for(&home.join("other/../.gradercraft"), home),
            home.join("GraderCraft")
        );
        let scratch = home.join("scratch");
        assert_eq!(courses_dir_for(&scratch, home), scratch.join("courses"));
    }

    #[test]
    fn tilde_expands_to_the_home_folder() {
        let home = Path::new("/Users/someone");
        assert_eq!(
            expand_user(Path::new("~/grading"), home),
            PathBuf::from("/Users/someone/grading")
        );
        assert_eq!(
            expand_user(Path::new("/srv/grading"), home),
            PathBuf::from("/srv/grading")
        );
    }
}
