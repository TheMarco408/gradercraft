//! Where the server keeps its own files (the course registry, settings).
//!
//! Tests and scripts set [`HOME_ENV`] to a scratch folder so they never
//! change the person's real course list.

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

/// The folder new courses are created in by default.
pub fn default_courses_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("GraderCraft")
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
