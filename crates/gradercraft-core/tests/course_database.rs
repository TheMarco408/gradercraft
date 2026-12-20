//! The course database against the sample course in `samples/Assignment Template`:
//! a new course must have the same layout as the sample, and the sample must
//! open and read back.

use gradercraft_core::course::{Course, DATABASE, VERSION};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn sample_course() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/Assignment Template")
}

/// A copy of the sample course's database (with its WAL files) in a scratch
/// folder, so opening it never changes the sample.
fn copy_of_sample(dir: &Path) -> PathBuf {
    let root = dir.join("Assignments");
    let to = root.join(".gradercraft");
    std::fs::create_dir_all(&to).unwrap();
    let from = sample_course().join(".gradercraft");
    for name in [
        "workspace.sqlite3",
        "workspace.sqlite3-wal",
        "workspace.sqlite3-shm",
    ] {
        if from.join(name).is_file() {
            std::fs::copy(from.join(name), to.join(name)).unwrap();
        }
    }
    root
}

/// Every table's columns (name, type, not null, default, primary key
/// position), foreign keys and indexes, plus `user_version`.
fn layout(database: &Path) -> (i64, BTreeMap<String, Vec<String>>) {
    let db = Connection::open(database).unwrap();
    let version = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    let mut objects = BTreeMap::new();
    let names: Vec<(String, String)> = db
        .prepare("SELECT type, name FROM sqlite_master WHERE name NOT LIKE 'sqlite_autoindex%'")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for (kind, name) in names {
        let mut facts = vec![format!("type {kind}")];
        if kind == "table" {
            let rows = |sql: &str| -> Vec<String> {
                let mut statement = db.prepare(sql).unwrap();
                let count = statement.column_count();
                statement
                    .query_map([&name], |row| {
                        (0..count)
                            .map(|i| {
                                row.get::<_, rusqlite::types::Value>(i)
                                    .map(|v| format!("{v:?}"))
                            })
                            .collect::<Result<Vec<_>, _>>()
                            .map(|v| v.join(" | "))
                    })
                    .unwrap()
                    .collect::<Result<_, _>>()
                    .unwrap()
            };
            facts.extend(rows(
                "SELECT name, type, \"notnull\", dflt_value, pk FROM pragma_table_info(?1)",
            ));
            facts.extend(rows(
                "SELECT \"table\", \"from\", \"to\", on_update, on_delete FROM pragma_foreign_key_list(?1) ORDER BY id, seq",
            ));
            let mut indexes = rows("SELECT \"unique\", origin, partial FROM pragma_index_list(?1)");
            indexes.sort();
            facts.extend(indexes);
        }
        objects.insert(name, facts);
    }
    (version, objects)
}

#[test]
fn a_new_course_has_the_same_layout_as_the_sample() {
    let dir = tempfile::tempdir().unwrap();
    let sample = copy_of_sample(dir.path());
    Course::open(&sample).unwrap();
    let fresh = Course::create(&dir.path().join("New course"), Some("teacher")).unwrap();

    let (sample_version, sample_layout) = layout(&sample.join(DATABASE));
    let (fresh_version, fresh_layout) = layout(fresh.database());
    assert_eq!(sample_version, VERSION);
    assert_eq!(fresh_version, VERSION);
    assert_eq!(fresh_layout, sample_layout);
}

#[test]
fn the_sample_course_opens_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::open(&copy_of_sample(dir.path())).unwrap();
    let info = course.info().unwrap();
    assert_eq!(info.id, "16c14f0e-9d59-4426-994a-106eaacd6f26");
    assert_eq!(info.course.number, "Assignments");
    // The sample course is empty.
    assert_eq!(course.assignments().unwrap(), []);
    assert_eq!(course.students().unwrap(), []);
}
