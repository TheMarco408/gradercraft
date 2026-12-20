//! The Setup page's checks of this computer: only what GraderCraft uses, so
//! a row that is not ready always means something to do.

use crate::ai_setup::{AiSetup, HealthCheck, Status};
use crate::computer;
use crate::course_folder::{check_parent_folder, home_relative};
use crate::key_store::KeyStore;
use crate::registry::{Registry, user_home};
use serde::Serialize;
use std::sync::OnceLock;

/// Less free space than this is worth a warning: one class's scans may need
/// it.
const LITTLE_SPACE: u64 = 2_000_000_000;

/// The contract's `HealthReport`.
#[derive(Debug, Serialize)]
pub struct HealthReport {
    /// The worst of the checks.
    pub status: Status,
    pub checks: Vec<HealthCheck>,
    pub platform: &'static str,
}

/// Check this computer. Starts other programs and asks Ollama: call it off
/// the async threads.
pub fn report(registry: &Registry, keys: &dyn KeyStore, ai: &AiSetup) -> HealthReport {
    let mut checks = vec![
        ready(
            "GraderCraft",
            format!("Version {}.", env!("CARGO_PKG_VERSION")),
        ),
        reading(),
        courses_folder(registry),
        password_store(keys),
    ];
    if let Some(version) = computer::tesseract_version() {
        checks.push(ready(
            "Tesseract",
            format!("Version {version}. Optional: it helps find answer areas on a page."),
        ));
    }
    checks.extend(ai.checks());
    HealthReport {
        status: checks
            .iter()
            .map(|c| c.status)
            .max()
            .unwrap_or(Status::Ready),
        checks,
        platform: std::env::consts::OS,
    }
}

fn ready(name: &str, detail: String) -> HealthCheck {
    HealthCheck {
        name: name.into(),
        status: Status::Ready,
        detail,
        impact: String::new(),
        fix: String::new(),
    }
}

/// Whether the built-in reader works here: it reads a small blank picture,
/// once for as long as the program runs.
fn reading() -> HealthCheck {
    static WORKS: OnceLock<Result<(), String>> = OnceLock::new();
    let works = WORKS.get_or_init(|| {
        let blank = gradercraft_vision::Rgb {
            width: 64,
            height: 64,
            data: vec![255; 64 * 64 * 3],
        };
        gradercraft_vision::read_text(&blank)
            .map(|_| ())
            .map_err(|e| e.to_string())
    });
    let name = "Reading scans";
    match works {
        Ok(()) => ready(
            name,
            "Built in: names, IDs and circled choices are read on this computer.".into(),
        ),
        Err(e) => HealthCheck {
            name: name.into(),
            status: Status::Broken,
            detail: format!("The built-in reader does not work here: {e}"),
            impact: "Names, IDs and circled choices are not read from scans. You can still type them and grade.".into(),
            fix: "Install GraderCraft again.".into(),
        },
    }
}

fn courses_folder(registry: &Registry) -> HealthCheck {
    let name = "Courses folder";
    let parent = registry.default_parent();
    let home = user_home();
    let shown = home_relative(&parent, &home);
    let choose = "Choose another folder in Settings → Course storage.";
    let drive = computer::existing(&parent);
    // Writing is the only sure check: permissions differ by system and drive.
    if let Err(e) = tempfile::Builder::new()
        .prefix(".gradercraft-check-")
        .tempfile_in(&drive)
    {
        return HealthCheck {
            name: name.into(),
            status: Status::Broken,
            detail: format!("GraderCraft can’t write in {shown}: {e}"),
            impact: "New courses can’t be created there.".into(),
            fix: choose.into(),
        };
    }
    let warning = check_parent_folder(&parent, &[], &home).warning;
    let free = fs4::available_space(&drive).ok();
    let space = free.map_or_else(String::new, |free| {
        format!(", {:.0} GB free", free as f64 / 1e9)
    });
    let detail = format!("New courses go in {shown}{space}.");
    let (impact, fix) = match (warning, free) {
        (Some(warning), _) => (warning, choose),
        (None, Some(free)) if free < LITTLE_SPACE => (
            "The drive is almost full: scans may not fit.".into(),
            "Free some space, or save a course copy of an old course and delete the course.",
        ),
        _ => return ready(name, detail),
    };
    HealthCheck {
        name: name.into(),
        status: Status::Degraded,
        detail,
        impact,
        fix: fix.into(),
    }
}

fn password_store(keys: &dyn KeyStore) -> HealthCheck {
    let name = "Password store";
    match keys.unavailable() {
        None => ready(
            name,
            format!("AI keys and remembered passphrases go in {}.", keys.name()),
        ),
        Some(why) => HealthCheck {
            name: name.into(),
            status: Status::Degraded,
            detail: format!("GraderCraft can’t use {}.", keys.name()),
            impact: "Keys and passphrases can’t be remembered on this computer. Grading and encrypted course copies work without it.".into(),
            fix: why,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_setup::{Asked, Reply, Web, WebError};
    use crate::key_store::MemoryStore;
    use std::sync::Arc;

    struct NoWeb;

    impl Web for NoWeb {
        fn ask(&self, _: Asked) -> Result<Reply, WebError> {
            Err(WebError("offline".into()))
        }
    }

    #[test]
    fn a_working_computer_is_ready_without_any_ai() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("home")).unwrap();
        let courses = dir.path().join("courses");
        registry.set_default_parent(Some(&courses)).unwrap();
        let keys = Arc::new(MemoryStore::default());
        let ai = AiSetup::new(registry.home(), keys.clone(), Box::new(NoWeb), |_| None);
        let found = report(&registry, keys.as_ref(), &ai);
        let names: Vec<&str> = found.checks.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names[..4],
            [
                "GraderCraft",
                "Reading scans",
                "Courses folder",
                "Password store"
            ]
        );
        assert!(found.checks[1].detail.starts_with("Built in"));
        // Checking makes no folder and leaves no file.
        assert!(!courses.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_written_is_broken() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("home")).unwrap();
        let courses = dir.path().join("courses");
        std::fs::create_dir(&courses).unwrap();
        registry.set_default_parent(Some(&courses)).unwrap();
        let mode = |bits| {
            std::fs::set_permissions(&courses, std::fs::Permissions::from_mode(bits)).unwrap();
        };
        mode(0o500);
        let writable = tempfile::tempfile_in(&courses).is_ok(); // True for root.
        let check = courses_folder(&registry);
        mode(0o700);
        assert!(writable || check.status == Status::Broken, "{check:?}");
    }
}
