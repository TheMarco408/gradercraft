//! What is in the folder new courses go in, for the This computer page: how
//! many listed courses are there, the space they use, and course folders that
//! are not on the course list, such as ones a test or a restored backup left.
//! It only looks: nothing is opened, changed or deleted.

use crate::course::DATABASE;
use crate::course_folder::{home_relative, inside, resolved};
use crate::course_service::freed_bytes;
use crate::registry::{Registry, RegistryError, user_home};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The contract's `CoursesFolder`.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct CoursesFolder {
    /// `~/...` when in the home folder.
    pub folder: String,
    /// Whether the folder is there: it is made with the first course.
    pub exists: bool,
    /// How many courses on the list are in this folder.
    pub courses: usize,
    /// What those courses' files take together.
    pub courses_bytes: u64,
    /// How many courses on the list are kept somewhere else, including on a
    /// drive that is not connected.
    pub elsewhere: usize,
    /// Course folders here that are not on the list, by name.
    pub unlisted: Vec<UnlistedCourse>,
}

/// A folder that holds a course the course list does not have.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct UnlistedCourse {
    /// The folder's name.
    pub name: String,
    pub bytes: u64,
}

/// Look in the folder new courses go in. It measures every course there, so
/// call it off the async threads.
pub fn look(registry: &Registry) -> Result<CoursesFolder, RegistryError> {
    let parent = registry.default_parent();
    let listed: Vec<PathBuf> = registry
        .registered_paths()?
        .iter()
        .map(|path| resolved(path))
        .collect();
    let here: Vec<&PathBuf> = listed.iter().filter(|p| inside(p, &parent)).collect();
    Ok(CoursesFolder {
        folder: home_relative(&parent, &user_home()),
        exists: parent.is_dir(),
        courses: here.len(),
        courses_bytes: here.iter().map(|path| freed_bytes(path)).sum(),
        elsewhere: listed.len() - here.len(),
        unlisted: unlisted(&parent, &listed),
    })
}

/// The course folders directly in `parent` that are not in `listed`. A link
/// is skipped: what it points to is kept somewhere else.
fn unlisted(parent: &Path, listed: &[PathBuf]) -> Vec<UnlistedCourse> {
    let mut found: Vec<UnlistedCourse> = std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| {
            let path = entry.path();
            path.join(DATABASE).is_file() && !listed.contains(&resolved(&path))
        })
        .map(|entry| UnlistedCourse {
            name: entry.file_name().to_string_lossy().into_owned(),
            bytes: freed_bytes(&entry.path()),
        })
        .collect();
    found.sort_by_key(|course| course.name.to_lowercase());
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::Course;

    /// A registry whose new courses go in `courses`, not made yet.
    fn scratch() -> (tempfile::TempDir, Registry, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("home")).unwrap();
        let courses = dir.path().join("courses");
        registry.set_default_parent(Some(&courses)).unwrap();
        (dir, registry, courses)
    }

    #[test]
    fn a_folder_not_made_yet_is_empty_and_stays_unmade() {
        let (_dir, registry, courses) = scratch();
        let found = look(&registry).unwrap();
        assert!(!found.exists);
        assert_eq!(
            (found.courses, found.courses_bytes, found.elsewhere),
            (0, 0, 0)
        );
        assert!(found.unlisted.is_empty());
        assert!(!courses.exists());
    }

    #[test]
    fn listed_unlisted_and_other_folders_are_told_apart() {
        let (dir, registry, courses) = scratch();
        for folder in [courses.join("cs-146"), dir.path().join("other/cs-2")] {
            Course::create(&folder, Some("teacher")).unwrap();
            registry.register(&folder, None).unwrap();
        }
        for name in ["bench-2", "Bench-1"] {
            Course::create(&courses.join(name), Some("teacher")).unwrap();
        }
        // Not courses: a folder of the teacher's own, and a file.
        std::fs::create_dir(courses.join("notes")).unwrap();
        std::fs::write(courses.join("list.txt"), b"mine").unwrap();

        let found = look(&registry).unwrap();
        assert!(found.exists);
        assert_eq!((found.courses, found.elsewhere), (1, 1));
        assert_eq!(found.courses_bytes, freed_bytes(&courses.join("cs-146")));
        assert!(found.courses_bytes > 0);
        let names: Vec<&str> = found.unlisted.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Bench-1", "bench-2"]);
        assert!(found.unlisted.iter().all(|c| c.bytes > 0));
    }
}
