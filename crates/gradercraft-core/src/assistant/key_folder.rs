//! A folder in which the assistant fills in or corrects an answer key. There
//! is no student work in it: the key as it is now, the key's format, and the
//! teacher's own document when there is one.

use super::copies::Lines;
use super::{
    AssistantError, Done, FORMAT, KEY_FILE, KEY_FORMAT_GUIDE, KEY_GUIDE, Kind, Marker, Program,
    Purpose, free_folder, make_folder, names_nobody, refuse, slug, write, write_instructions,
    write_settings,
};
use crate::ai_work::Class;
use crate::answer_key::replace_key;
use crate::assignments;
use crate::course::Course;
use crate::pdf::PdfDocument;
use crate::qa::answer_import::{ImportReview, review_import};
use crate::qa::{check_answer_key, parse_qa_markdown};
use crate::template::{sha256_hex, stored_outline};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILLED_IN: &str = "filled-in-assignment.pdf";
const BLANK: &str = "blank-assignment.pdf";

/// Which assignment a folder is for, and the key it started from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    course: PathBuf,
    assignment: String,
    /// Of the key the course had then.
    sha256: String,
}

/// The contract's `AssistantKeyFolder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyFolder {
    pub name: String,
    pub path: String,
    pub has_key: bool,
}

impl KeyFolder {
    fn at(path: &Path) -> Self {
        let name = path.file_name().unwrap_or_default();
        Self {
            name: name.to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
            has_key: path.join(KEY_FILE).is_file(),
        }
    }
}

fn digest(key: &str) -> String {
    sha256_hex(key.as_bytes())
}

/// The answer-key folders made for an assignment, newest first.
pub(super) fn list(course: &Course, assignment_id: &str) -> Vec<KeyFolder> {
    let folders = folders(course, assignment_id);
    folders.iter().map(|path| KeyFolder::at(path)).collect()
}

fn folders(course: &Course, assignment_id: &str) -> Vec<PathBuf> {
    let entries = course.root().parent().map(std::fs::read_dir);
    let Some(Ok(entries)) = entries else {
        return Vec::new();
    };
    let mut found: Vec<_> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            name.to_string_lossy().contains("-ai-answer-key")
        })
        .filter_map(|entry| {
            let origin = Marker::read(&entry.path())?.key?;
            let ours = origin.course == course.root() && origin.assignment == assignment_id;
            let made = entry.metadata().ok()?.modified().ok();
            ours.then(|| (made, entry.path()))
        })
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, path)| path).collect()
}

fn find(course: &Course, assignment_id: &str, name: &str) -> Done<PathBuf> {
    folders(course, assignment_id)
        .into_iter()
        .find(|path| path.file_name().is_some_and(|found| found == name))
        .ok_or_else(|| {
            AssistantError::NotFound(format!(
                "No answer-key folder called {name} was made for this assignment."
            ))
        })
}

/// Make a folder for the key. `filled_in` is a copy of the assignment the
/// teacher answered by hand, a PDF: the assistant reads the answers from it.
pub fn make(
    course: &Course,
    assignment_id: &str,
    filled_in: Option<&[u8]>,
    program: &Program,
) -> Done<KeyFolder> {
    // Before anything is read or written: nothing is made unasked where the
    // assistant cannot be fenced.
    program.check_fence()?;
    let current = assignments::source(course, assignment_id)?;
    let key = parse_qa_markdown(&current).map_err(assignments::AssignmentError::from)?;
    names_nobody(&Class::of(course, assignment_id)?, &current)?;
    if let Some(pdf) = filled_in
        && PdfDocument::open(pdf.to_vec()).is_err()
    {
        return refuse("This is not a PDF that can be read.");
    }
    let blank = filled_in
        .map(|_| blank_assignment(course, assignment_id, key.versions.first()))
        .transpose()?
        .flatten();
    let task = match (filled_in, &blank) {
        (None, _) => format!(
            "`{KEY_FILE}` here is the assignment's answer key, and some of its answers are blank. \
             Fill in each blank answer from the question itself. Leave a question blank when its \
             text alone does not settle the answer."
        ),
        (Some(_), blank) => format!(
            "`{FILLED_IN}` is a copy of the assignment the teacher filled in by hand. Read the \
             answers from it, question by question, and write them into `{KEY_FILE}`, whose \
             questions and points stay as they are.{} Leave an answer blank where the handwriting \
             cannot be read, and say so.",
            if blank.is_some() {
                format!(" `{BLANK}` is the same assignment without answers, to compare with.")
            } else {
                String::new()
            }
        ),
    };
    let root = course.root();
    let parent = root.parent().unwrap_or(root);
    let course_name = root.file_name().unwrap_or_default().to_string_lossy();
    let title = slug(&assignments::title_of(&key));
    let name = format!("{course_name}-{title}-ai-answer-key");
    let target = free_folder(parent, &name, |_| false);
    make_folder(&target, |folder| {
        write(&folder.join(KEY_FILE), &current)?;
        write(&folder.join("qa-format.md"), KEY_FORMAT_GUIDE)?;
        if let Some(pdf) = filled_in {
            write(&folder.join(FILLED_IN), pdf)?;
        }
        if let Some(pdf) = blank {
            write(&folder.join(BLANK), pdf)?;
        }
        let og = program.shell();
        write_instructions(folder, KEY_GUIDE, &[("og", &og), ("task", &task)])?;
        write_settings(folder, root, program)?;
        Marker {
            format: FORMAT,
            kind: Kind::AnswerKey,
            purpose: Purpose::default(),
            name: String::new(),
            key: Some(Origin {
                course: root.to_path_buf(),
                assignment: assignment_id.to_string(),
                sha256: digest(&current),
            }),
        }
        .write(folder)
    })?;
    Ok(KeyFolder::at(&target))
}

/// The assignment as it is printed, when the course has it.
fn blank_assignment(
    course: &Course,
    assignment_id: &str,
    version: Option<&String>,
) -> Done<Option<Vec<u8>>> {
    let version = version.map_or("", String::as_str);
    let stored = stored_outline(course, assignment_id, version)
        .map_err(|e| AssistantError::Course(e.into()))?;
    Ok(stored
        .and_then(|(template, _)| crate::submissions::asset_path(course, &template))
        .and_then(|path| std::fs::read(path).ok()))
}

fn written_key(folder: &Path) -> Done<String> {
    std::fs::read_to_string(folder.join(KEY_FILE)).or_else(|e| {
        refuse(if e.kind() == std::io::ErrorKind::NotFound {
            "The assistant has not written the key there yet.".to_string()
        } else {
            format!("The answer key could not be read: {e}")
        })
    })
}

/// What the key the assistant wrote would change; nothing is saved.
pub fn review(course: &Course, assignment_id: &str, name: &str) -> Done<ImportReview> {
    let key = written_key(&find(course, assignment_id, name)?)?;
    let current = assignments::source(course, assignment_id)?;
    review_import(&current, &key, false)
        .or_else(|e| refuse(format!("The answer key could not be read: {e}")))
}

/// Store the key the assistant wrote. A key the teacher changed since the
/// folder was made is only replaced when they say so.
pub fn adopt(course: &Course, assignment_id: &str, name: &str, replace: bool) -> Done<Lines> {
    let folder = find(course, assignment_id, name)?;
    let key = written_key(&folder)?;
    let check = check_answer_key(&key);
    if !check.ok() {
        return refuse(format!(
            "The key cannot be used yet:\n{}",
            check.errors.join("\n")
        ));
    }
    let current = assignments::source(course, assignment_id)?;
    let Some(mut marker) = Marker::read(&folder) else {
        return refuse("This folder no longer says which assignment it is for.");
    };
    let started_from = marker.key.as_ref().map(|origin| origin.sha256.as_str());
    if key != current && started_from != Some(digest(&current).as_str()) && !replace {
        return refuse(
            "The assignment's answer key changed since this folder was made. Replace it on purpose \
             if you are sure.",
        );
    }
    let done = if key == current {
        "The assignment already has this key."
    } else {
        replace_key(course, assignment_id, &key, &current, None)?;
        "Stored as the assignment's answer key."
    };
    // Another round with the assistant starts from here.
    if let Some(origin) = &mut marker.key {
        origin.sha256 = digest(&key);
        marker.write(&folder)?;
    }
    let warnings = check.warnings.iter().map(|w| format!("Warning: {w}"));
    Ok(Lines::say(
        std::iter::once(done.to_string()).chain(warnings).collect(),
    ))
}
