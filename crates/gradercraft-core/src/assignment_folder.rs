//! An assignment written out as an ordinary folder that a teacher can keep and
//! use again, in this course or another.
//!
//! The folder holds the answer key (`answer-key.md`), the pictures and formula
//! sheet the key names (`assets/`), a short `README.txt` and, when wanted, the
//! blank assignment PDF of each version. It never holds student work, names or grades,
//! and names no place on this computer. [`crate::folder_intake`] reads such a
//! folder back.
//!
//! [`collect`] gathers the files in memory; [`write_into`] puts them in a new
//! folder and [`zip`] packs them for a browser on another computer.

use crate::assignment_pdf::TemplateError;
use crate::assignments;
use crate::course::Course;
use crate::outline::outline_versions;
use crate::qa::{QaDocument, QaQuestion, parse_qa_markdown};
use crate::styles::asset_path;
use crate::template::blank_assignment;
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// The answer key's file name in the folder.
pub const KEY_FILE: &str = "answer-key.md";
/// The note that says what the folder is.
pub const README_FILE: &str = "README.txt";
/// The blank assignment's file name, without its `.pdf`; a version adds
/// ` version B`.
pub const TEMPLATE_STEM: &str = "assignment";
/// The words between [`TEMPLATE_STEM`] and a version's letter.
pub const VERSION_WORD: &str = " version ";

/// The most a folder may hold, so that packing it cannot fill the memory.
const MAX_TOTAL_BYTES: usize = 300 * 1024 * 1024;
/// The longest folder name, in characters and in bytes. Linux allows 255
/// bytes; the rest is room for a number such as ` 12` and for `.zip`.
const MAX_NAME_CHARS: usize = 100;
const MAX_NAME_BYTES: usize = 200;

/// An assignment's files, ready to be written or packed.
#[derive(Debug)]
pub struct AssignmentFiles {
    /// The folder's name: the title, made safe on every system.
    pub name: String,
    /// Each file's path inside the folder (with `/`) and its bytes.
    pub files: BTreeMap<String, Vec<u8>>,
    /// One plain sentence for each file that could not be included.
    pub problems: Vec<String>,
}

/// `title` as a file or folder name that macOS, Windows and Linux all accept.
///
/// For example `Quiz 3: "Loops"?` becomes `Quiz 3 Loops`.
pub fn safe_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            // Characters Windows refuses, and the path separators.
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    // A leading dot would hide the folder.
    let mut name = joined.trim_start_matches(['.', ' ']).to_string();
    while name.chars().count() > MAX_NAME_CHARS || name.len() > MAX_NAME_BYTES {
        name.pop();
    }
    // Windows drops trailing dots and spaces, so the name would not match.
    let name = name.trim_end_matches(['.', ' ']).to_string();
    if name.is_empty() {
        return "Assignment".into();
    }
    // Windows keeps these names for devices, with or without an extension.
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let upper = stem.to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|port| {
        upper
            .strip_prefix(port)
            .is_some_and(|n| n.len() == 1 && n.starts_with(|c: char| c.is_ascii_digit()))
    });
    if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str()) {
        return format!("{stem}_{}", &name[stem.len()..]);
    }
    name
}

/// The file name of a version's blank assignment; `""` for a key without
/// versions.
pub fn template_name(version: &str) -> String {
    if version.is_empty() {
        format!("{TEMPLATE_STEM}.pdf")
    } else {
        format!("{TEMPLATE_STEM}{VERSION_WORD}{}.pdf", safe_name(version))
    }
}

/// Every file the key names, each with words that tell the teacher where it
/// is used, for example `The picture by the instructions`.
fn named_files(document: &QaDocument) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut add = |src: &str, alt: &str, what: String| {
        let what = if alt.is_empty() {
            what
        } else {
            format!("{what} ({alt})")
        };
        found.push((src.to_string(), what));
    };
    if let Some(image) = &document.heading_image {
        add(&image.src, &image.alt, "The picture above the title".into());
    }
    if let Some(placed) = &document.instructions_image {
        let image = &placed.image;
        add(
            &image.src,
            &image.alt,
            "The picture by the instructions".into(),
        );
    }
    let lists: Vec<(&str, &Vec<QaQuestion>)> = if document.version_questions.is_empty() {
        vec![("", &document.questions)]
    } else {
        document
            .version_questions
            .iter()
            .map(|(version, questions)| (version.as_str(), questions))
            .collect()
    };
    for (version, questions) in lists {
        let within = if version.is_empty() {
            String::new()
        } else {
            format!("version {version}, ")
        };
        for (number, question) in (1..).zip(questions) {
            for image in question.images.iter().chain(&question.answer_images) {
                let what = format!("A picture of {within}question {number}");
                add(&image.src, &image.alt, what);
            }
            // Parts are lettered a, b, c as they are printed.
            for (letter, part) in ('a'..='z').zip(&question.subquestions) {
                for image in part.images.iter().chain(&part.answer_images) {
                    let what = format!("A picture of {within}question {number}{letter}");
                    add(&image.src, &image.alt, what);
                }
            }
        }
    }
    if let Some(sheet) = &document.formula_sheet {
        add(sheet, "", "The formula sheet".into());
    }
    found
}

/// The files of one assignment. A picture, formula sheet or template that
/// cannot be read is listed in `problems` and left out; the rest is kept.
/// `with_pdf` adds the blank assignment of each version, made from the answer
/// key when the version has no template yet.
///
/// Fails when there is no such assignment, its answer key cannot be read, or
/// its files are too large to pack.
pub fn collect(
    course: &Course,
    assignment_id: &str,
    with_pdf: bool,
) -> Result<AssignmentFiles, TemplateError> {
    let source = assignments::source(course, assignment_id)?;
    let document = parse_qa_markdown(&source).map_err(assignments::AssignmentError::from)?;
    let title = assignments::title_of(&document);
    let mut files = BTreeMap::new();
    let mut problems = Vec::new();
    for (src, what) in named_files(&document) {
        if files.contains_key(&src) {
            continue;
        }
        // `asset_path` only opens files inside the course's assets folder, so
        // a key cannot pull any other file of this computer into the folder.
        let read = src
            .starts_with("assets/")
            .then(|| asset_path(course, &src).ok())
            .flatten()
            .and_then(|path| std::fs::read(path).ok());
        match read {
            Some(bytes) => {
                files.insert(src, bytes);
            }
            None => problems.push(format!("{what} is missing and was not included.")),
        }
    }
    let mut templates = 0;
    let versions = if with_pdf {
        outline_versions(&document)
    } else {
        Vec::new()
    };
    for version in versions {
        match blank_assignment(course, assignment_id, Some(&version)) {
            Ok(bytes) => {
                files.insert(template_name(&version), bytes);
                templates += 1;
            }
            Err(_) => {
                let of = if version.is_empty() {
                    String::new()
                } else {
                    format!(" of version {version}")
                };
                problems.push(format!(
                    "The blank assignment PDF{of} is missing or could not be made, and was not included."
                ));
            }
        }
    }
    let readme = readme(&title, &files, templates, &problems);
    files.insert(README_FILE.into(), readme.into_bytes());
    files.insert(KEY_FILE.into(), source.into_bytes());
    if files.values().map(Vec::len).sum::<usize>() > MAX_TOTAL_BYTES {
        return Err(TemplateError::Invalid(
            "This assignment's files are over 300 MB, too large to download.".into(),
        ));
    }
    Ok(AssignmentFiles {
        name: safe_name(&title),
        files,
        problems,
    })
}

/// The plain words of `README.txt`, naming only what the folder holds.
fn readme(
    title: &str,
    assets: &BTreeMap<String, Vec<u8>>,
    templates: usize,
    problems: &[String],
) -> String {
    let mut lines = vec![
        format!("This folder holds one GraderCraft assignment: {title}"),
        String::new(),
        "In it:".into(),
        format!("- {KEY_FILE}: the questions, answers and rubric"),
    ];
    if assets.keys().any(|name| name.starts_with("assets/")) {
        lines.push("- assets: the pictures and formula sheet it uses".into());
    }
    if templates > 0 {
        lines.push("- the blank assignment PDF that students write on".into());
    }
    lines.extend([
        String::new(),
        "It has no student work, names or grades.".into(),
        String::new(),
        "To use it again, on the computer running GraderCraft (unzip it first if".into(),
        "it came as a .zip file):".into(),
        "- For a new assignment: open Create assignment, then From a folder, and".into(),
        "  choose this folder.".into(),
        "- For answers only: open an assignment's Answers & rubric page, press".into(),
        "  Import answers, then Choose folder.".into(),
    ]);
    if !problems.is_empty() {
        lines.extend([String::new(), "Not included:".into()]);
        lines.extend(problems.iter().map(|problem| format!("- {problem}")));
    }
    // Windows line endings, so that Notepad of any age shows the lines.
    lines.join("\r\n") + "\r\n"
}

/// Removes the half-written folder unless it was renamed into place.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        // After a successful rename there is nothing here to remove.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Write `assignment` into a new folder inside `parent` and return its path.
///
/// The folder is named after the assignment; when something of that name is
/// there, ` 2`, ` 3` and so on are tried. Nothing is ever overwritten or
/// merged. The files are first written beside it and renamed when complete,
/// so a failure leaves nothing behind.
pub fn write_into(parent: &Path, assignment: &AssignmentFiles) -> std::io::Result<PathBuf> {
    if !parent.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "there is no such folder",
        ));
    }
    let staging = Staging(parent.join(format!(".gradercraft-{}.part", uuid::Uuid::new_v4())));
    std::fs::create_dir(&staging.0)?;
    for (name, bytes) in &assignment.files {
        let path = staging.0.join(name);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(path, bytes)?;
    }
    for number in 1..1000 {
        let name = if number == 1 {
            assignment.name.clone()
        } else {
            format!("{} {number}", assignment.name)
        };
        let target = parent.join(name);
        // Also true for a link that leads nowhere.
        if target.symlink_metadata().is_ok() {
            continue;
        }
        // Outside Windows a rename replaces an empty folder, so the name is
        // claimed first: creating a folder fails if anything has it.
        #[cfg(unix)]
        match std::fs::create_dir(&target) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
        let renamed = std::fs::rename(&staging.0, &target);
        // After a failed rename, give up the name claimed above. This removes
        // only an empty folder; it fails on any other.
        #[cfg(unix)]
        if renamed.is_err() {
            let _ = std::fs::remove_dir(&target);
        }
        renamed?;
        return Ok(target);
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "there are too many folders with this name",
    ))
}

/// The same folder as one `.zip` file, with everything under the folder's name.
pub fn zip(assignment: &AssignmentFiles) -> Result<Vec<u8>, TemplateError> {
    let failed = |e: String| TemplateError::Internal(format!("The download failed: {e}"));
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in &assignment.files {
        writer
            .start_file(
                format!("{}/{name}", assignment.name),
                SimpleFileOptions::default(),
            )
            .map_err(|e| failed(e.to_string()))?;
        writer.write_all(bytes).map_err(|e| failed(e.to_string()))?;
    }
    let done = writer.finish().map_err(|e| failed(e.to_string()))?;
    Ok(done.into_inner())
}

#[cfg(test)]
mod tests;
