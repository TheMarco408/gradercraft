//! What a teacher's assignment folder holds, for Create assignment → From a
//! folder.
//!
//! The server looks in a folder on its own computer and says what each file
//! probably is: the blank assignment PDF, a class scan, a roster, an answer
//! key, an assignment style. Every guess is only a suggestion: the page lets
//! the teacher change it before anything is created.
//!
//! Looking writes nothing, and reads to a fixed depth and file count, so a
//! whole home folder picked by mistake stays quick. Only `create_from_key`
//! writes: it makes the assignment of a chosen answer key, and copies the
//! pictures that key names into the course.

use crate::assignment_pdf::TemplateError;
use crate::assignments;
use crate::course::Course;
use crate::course_folder::resolved;
use crate::pdf;
use crate::qa::media::replace_image_paths;
use crate::qa::parse_qa_markdown;
use crate::question_images::{MAX_IMAGE_BYTES, add_question_image};
use crate::registry::user_home;
use crate::styles::STYLE_SUFFIX;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const MAX_FILES: usize = 400;
/// The folder and one level of subfolders.
const MAX_DEPTH: usize = 2;
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
const SUFFIXES: [&str; 6] = ["pdf", "csv", "tsv", "txt", "md", "json"];
/// The first pages are enough to tell typed text from pictures.
const PAGES_READ: usize = 2;

/// What a file is used as, in the order the page lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Blank,
    Scan,
    Roster,
    AnswerKey,
    Style,
    Other,
}

/// One file and what it looks like (the contract's `FolderFileModel`).
#[derive(Debug, Clone, Serialize)]
pub struct FolderFile {
    /// Relative to the folder, with `/` separators.
    pub name: String,
    pub size: u64,
    pub kind: Kind,
    pub detail: String,
    pub pages: Option<usize>,
    #[serde(skip)]
    has_text: bool,
}

/// The contract's `FolderContentsModel`.
#[derive(Debug, Serialize)]
pub struct FolderContents {
    pub path: String,
    pub name: String,
    pub files: Vec<FolderFile>,
    pub truncated: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum FolderError {
    #[error("Enter a folder.")]
    Empty,
    #[error("Enter the folder's full path, or use Browse.")]
    Relative,
    #[error("There is no folder at {0}.")]
    Missing(String),
    #[error("That file is not in the folder.")]
    Outside,
    #[error("GraderCraft does not read that kind of file.")]
    Unsupported,
}

/// The folder a person typed: `~` expanded, and a full path.
pub fn typed_folder(raw: &str) -> Result<PathBuf, FolderError> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(FolderError::Empty);
    }
    let path = match Path::new(text).strip_prefix("~") {
        Ok(rest) => user_home().join(rest),
        Err(_) => PathBuf::from(text),
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(FolderError::Relative)
    }
}

/// `name` as a file of any kind inside `folder`, refusing anything that leaves
/// it (`..`, an absolute path, or a link pointing out).
fn inside(folder: &Path, name: &Path) -> Result<PathBuf, FolderError> {
    let root = resolved(folder);
    let target = std::fs::canonicalize(root.join(name)).map_err(|_| FolderError::Outside)?;
    if target.starts_with(&root) && target.is_file() {
        Ok(target)
    } else {
        Err(FolderError::Outside)
    }
}

/// `name` as a file inside `folder` that GraderCraft reads.
pub fn resolve_inside(folder: &Path, name: &str) -> Result<PathBuf, FolderError> {
    let target = inside(folder, Path::new(name))?;
    if !readable(&target) {
        return Err(FolderError::Unsupported);
    }
    Ok(target)
}

/// Look in `folder` and guess what each file is.
pub fn scan_folder(folder: &Path) -> Result<FolderContents, FolderError> {
    let root = resolved(folder);
    if !root.is_dir() {
        return Err(FolderError::Missing(folder.display().to_string()));
    }
    let (paths, truncated) = walk(&root);
    let mut files: Vec<FolderFile> = paths
        .iter()
        .filter_map(|path| describe(&root, path))
        .collect();
    settle_pdfs(&mut files);
    files.sort_by_cached_key(|item| (item.kind, item.name.to_lowercase()));
    Ok(FolderContents {
        path: root.to_string_lossy().into_owned(),
        name: root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        files,
        truncated,
    })
}

/// The assignment made from a folder's answer key (the contract's
/// `FolderKeyAssignment`).
#[derive(Debug, Serialize)]
pub struct CreatedFromKey {
    pub id: String,
    pub title: String,
    /// One message for each picture that could not be brought in. Its path
    /// stays in the answer key, so the editor shows where it belongs.
    pub picture_problems: Vec<String>,
}

/// Add an assignment with the answer key `name` in `folder`, and keep the
/// pictures it names as course pictures. A picture's path is relative to the
/// key's own folder, and must stay inside `folder`.
///
/// A picture that is missing or unreadable does not stop the assignment.
/// Fails when the key cannot be read or has no questions.
pub fn create_from_key(
    course: &Course,
    folder: &Path,
    name: &str,
) -> Result<CreatedFromKey, TemplateError> {
    let path = resolve_inside(folder, name).map_err(|e| TemplateError::NotFound(e.to_string()))?;
    let source = read_text(&path)
        .ok_or_else(|| TemplateError::Invalid("That answer key could not be read.".into()))?;
    let preview = assignments::preview_qa(&source)?;
    let beside = Path::new(name).parent().unwrap_or(Path::new(""));
    // Each picture once, though several questions may show it.
    let wanted: BTreeSet<&str> = assignments::pictures(&preview.document)
        .into_iter()
        .map(|image| image.src.as_str())
        .collect();
    let mut kept = HashMap::new();
    let mut picture_problems = Vec::new();
    for src in wanted {
        match keep_picture(course, folder, &beside.join(src)) {
            Ok(stored) => {
                kept.insert(src.to_string(), stored);
            }
            Err(why) => picture_problems.push(format!("Picture {src}: {why}")),
        }
    }
    let made = assignments::create(course, &replace_image_paths(&source, &kept))?;
    Ok(CreatedFromKey {
        id: made.id,
        title: made.title,
        picture_problems,
    })
}

/// Copy the picture `name` from `folder` into the course and return its path
/// there, or why it could not be kept.
fn keep_picture(course: &Course, folder: &Path, name: &Path) -> Result<String, String> {
    let path = inside(folder, name).map_err(|e| e.to_string())?;
    let unreadable = |e: std::io::Error| format!("That file could not be read ({e}).");
    // Checked before reading, so a huge file is never loaded.
    if path.metadata().map_err(unreadable)?.len() > MAX_IMAGE_BYTES as u64 {
        return Err("A picture can be at most 10 MB.".into());
    }
    let bytes = std::fs::read(&path).map_err(unreadable)?;
    add_question_image(course, &bytes, &path.to_string_lossy())
        .map(|image| image.src)
        .map_err(|e| e.to_string())
}

fn suffix(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn readable(path: &Path) -> bool {
    SUFFIXES.contains(&suffix(path).as_str())
}

/// The files worth looking at, and whether there were more than [`MAX_FILES`].
fn walk(root: &Path) -> (Vec<PathBuf>, bool) {
    let mut found = Vec::new();
    let mut pending = VecDeque::from([(root.to_path_buf(), 1)]);
    while let Some((directory, depth)) = pending.pop_front() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_cached_key(|entry| entry.file_name().to_string_lossy().to_lowercase());
        for entry in entries {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            // The entry's own type: links are neither, so they are skipped.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < MAX_DEPTH {
                    pending.push_back((entry.path(), depth + 1));
                }
            } else if kind.is_file() && readable(&entry.path()) {
                if found.len() >= MAX_FILES {
                    return (found, true);
                }
                found.push(entry.path());
            }
        }
    }
    (found, false)
}

fn counted(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

fn describe(root: &Path, path: &Path) -> Option<FolderFile> {
    let name = path
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    let mut item = FolderFile {
        size: path.metadata().ok()?.len(),
        kind: Kind::Other,
        detail: String::new(),
        pages: None,
        has_text: false,
        name,
    };
    if item.name.to_lowercase().ends_with(STYLE_SUFFIX) {
        item.kind = Kind::Style;
        item.detail = "Assignment style".into();
        return Some(item);
    }
    match suffix(path).as_str() {
        "pdf" => describe_pdf(path, &mut item),
        "csv" | "tsv" | "txt" => describe_table(path, &mut item),
        "md" => describe_markdown(path, &mut item),
        _ => {}
    }
    Some(item)
}

fn describe_pdf(path: &Path, item: &mut FolderFile) {
    let looked = std::fs::read(path)
        .ok()
        .and_then(|bytes| pdf::pages_and_text(&bytes, PAGES_READ).ok());
    let Some((pages, has_text)) = looked else {
        item.detail = "Could not open this PDF".into();
        return;
    };
    item.pages = Some(pages);
    item.has_text = has_text;
    item.detail = counted(pages, "page");
    if !has_text {
        item.detail.push_str(", scanned");
    }
}

fn describe_table(path: &Path, item: &mut FolderFile) {
    static HEADERS: OnceLock<Regex> = OnceLock::new();
    let headers = HEADERS.get_or_init(|| {
        Regex::new(r"(?i)\b(name|first|last|student|sid|id|sis|email|login|section)\b")
            .expect("roster headers")
    });
    let Some(text) = read_text(path) else { return };
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    if lines.next().is_some_and(|header| headers.is_match(header)) {
        item.kind = Kind::Roster;
        item.detail = counted(lines.count(), "student");
    }
}

fn describe_markdown(path: &Path, item: &mut FolderFile) {
    let Some(text) = read_text(path) else { return };
    // Any other Markdown is just "other".
    let questions = parse_qa_markdown(&text).map_or(0, |document| document.questions.len());
    if questions > 0 {
        item.kind = Kind::AnswerKey;
        item.detail = counted(questions, "question");
    }
}

fn read_text(path: &Path) -> Option<String> {
    if path.metadata().ok()?.len() > MAX_TEXT_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// Pick the blank assignment among the PDFs; the rest that look like paper
/// are scans.
fn settle_pdfs(files: &mut [FolderFile]) {
    static NAMES: OnceLock<(Regex, Regex)> = OnceLock::new();
    let (scan_names, blank_names) = NAMES.get_or_init(|| {
        (
            Regex::new(r"(?i)scan|submission|student|class|batch|filled|graded")
                .expect("scan names"),
            Regex::new(r"(?i)blank|template|assignment|quiz|exam|test|homework|hw|worksheet")
                .expect("blank names"),
        )
    });
    let stem = |item: &FolderFile| {
        Path::new(&item.name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let blank = (0..files.len())
        .filter(|&i| files[i].has_text)
        .min_by_key(|&i| {
            let name = stem(&files[i]);
            let named = blank_names.is_match(&name) && !scan_names.is_match(&name);
            (!named, files[i].pages, files[i].name.to_lowercase())
        });
    let blank_pages = blank.and_then(|i| files[i].pages);
    if let Some(i) = blank {
        files[i].kind = Kind::Blank;
    }
    for (i, item) in files.iter_mut().enumerate() {
        let Some(pages) = item.pages else { continue };
        if Some(i) == blank {
            continue;
        }
        // Twice the blank's pages or more: several students' papers.
        let longer = blank_pages.is_some_and(|b| pages >= 2 * b);
        if !item.has_text || scan_names.is_match(&stem(item)) || longer {
            item.kind = Kind::Scan;
            if let Some(b) = blank_pages.filter(|b| pages.is_multiple_of(*b)) {
                item.detail
                    .push_str(&format!(" (about {})", counted(pages / b, "student")));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::generate::{TemplateSpec, generate_template_pdf};
    use lopdf::{Document, Object, Stream, dictionary};
    use std::collections::HashMap;

    const QA: &str =
        "---\ntitle: Quiz 3\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n";

    fn typed(path: &Path, pages: usize) {
        let one = generate_template_pdf(&[], &TemplateSpec::letter("Quiz 3"))
            .unwrap()
            .pdf;
        let all = pdf::merge_pdfs(&vec![one.as_slice(); pages]).unwrap();
        std::fs::write(path, all).unwrap();
    }

    /// Pages that only draw `content`; `form` becomes the form `/F`.
    fn drawn(path: &Path, pages: usize, content: &str, form: &str) {
        let mut doc = Document::with_version("1.5");
        let tree = doc.new_object_id();
        let form = doc.add_object(Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form" },
            form.as_bytes().to_vec(),
        ));
        let kids: Vec<Object> = (0..pages)
            .map(|_| {
                let content =
                    doc.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => tree, "Contents" => content,
                    "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                    "Resources" => dictionary! { "XObject" => dictionary! { "F" => form } },
                })
                .into()
            })
            .collect();
        doc.objects.insert(
            tree,
            dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => pages as i64 }.into(),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        doc.trailer.set("Root", catalog);
        doc.save(path).unwrap();
    }

    fn scanned(path: &Path, pages: usize) {
        drawn(path, pages, "0.5 g 50 50 200 200 re f", "");
    }

    fn found(folder: &Path) -> HashMap<String, FolderFile> {
        scan_folder(folder)
            .unwrap()
            .files
            .into_iter()
            .map(|item| (item.name.clone(), item))
            .collect()
    }

    #[test]
    fn a_full_folder_is_sorted_out() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        typed(&at("quiz3.pdf"), 2);
        scanned(&at("class.pdf"), 10);
        std::fs::write(
            at("roster.csv"),
            "\u{feff}Last,First,SID\nLovelace,Ada,1\nHopper,Grace,2\n",
        )
        .unwrap();
        std::fs::write(at("qa.md"), QA).unwrap();
        std::fs::write(at("look.gcstyle.json"), "{}").unwrap();
        std::fs::write(at("notes.txt"), "remember to curve\n").unwrap();
        std::fs::write(at("broken.pdf"), "not a PDF").unwrap();
        std::fs::write(at("photo.jpg"), "x").unwrap();
        std::fs::write(at("._quiz3.pdf"), "x").unwrap();
        let files = found(dir.path());
        assert_eq!(files.len(), 7);
        assert_eq!(files["quiz3.pdf"].kind, Kind::Blank);
        assert_eq!(files["quiz3.pdf"].detail, "2 pages");
        assert_eq!(files["class.pdf"].kind, Kind::Scan);
        assert_eq!(
            files["class.pdf"].detail,
            "10 pages, scanned (about 5 students)"
        );
        assert_eq!(files["roster.csv"].kind, Kind::Roster);
        assert_eq!(files["roster.csv"].detail, "2 students");
        assert_eq!(files["qa.md"].kind, Kind::AnswerKey);
        assert_eq!(files["qa.md"].detail, "1 question");
        assert_eq!(files["look.gcstyle.json"].kind, Kind::Style);
        assert_eq!(files["notes.txt"].kind, Kind::Other);
        assert_eq!(files["broken.pdf"].detail, "Could not open this PDF");
    }

    #[test]
    fn a_typed_pdf_many_times_longer_is_a_scan() {
        let dir = tempfile::tempdir().unwrap();
        typed(&dir.path().join("blank.pdf"), 3);
        typed(&dir.path().join("other.pdf"), 12);
        let files = found(dir.path());
        assert_eq!(files["blank.pdf"].kind, Kind::Blank);
        assert_eq!(files["other.pdf"].kind, Kind::Scan);
    }

    #[test]
    fn text_inside_a_form_counts_as_typed() {
        let dir = tempfile::tempdir().unwrap();
        drawn(
            &dir.path().join("a.pdf"),
            1,
            "/F Do",
            "BT (Question 1) Tj ET",
        );
        assert_eq!(found(dir.path())["a.pdf"].kind, Kind::Blank);
    }

    #[test]
    fn subfolders_one_level_down_are_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("scans/deeper")).unwrap();
        typed(&dir.path().join("quiz.pdf"), 1);
        scanned(&dir.path().join("scans/batch1.pdf"), 4);
        scanned(&dir.path().join("scans/deeper/old.pdf"), 4);
        let files = found(dir.path());
        assert_eq!(files.len(), 2);
        assert_eq!(files["scans/batch1.pdf"].kind, Kind::Scan);
    }

    #[test]
    fn too_many_files_are_cut_off() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..=MAX_FILES {
            std::fs::write(dir.path().join(format!("{n}.txt")), "").unwrap();
        }
        let contents = scan_folder(dir.path()).unwrap();
        assert!(contents.truncated);
        assert_eq!(contents.files.len(), MAX_FILES);
    }

    #[test]
    fn a_folder_must_be_a_full_path_that_exists() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(typed_folder("  "), Err(FolderError::Empty)));
        assert!(matches!(typed_folder("Quiz 3"), Err(FolderError::Relative)));
        assert_eq!(
            typed_folder("~/Quiz 3").unwrap(),
            user_home().join("Quiz 3")
        );
        assert!(matches!(
            scan_folder(&dir.path().join("nope")),
            Err(FolderError::Missing(_))
        ));
    }

    #[test]
    fn a_file_must_be_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("f");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("a.csv"), "Name\n").unwrap();
        std::fs::write(folder.join("a.key"), "x").unwrap();
        let outside = dir.path().join("b.csv");
        std::fs::write(&outside, "Name\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, folder.join("link.csv")).unwrap();
        assert!(resolve_inside(&folder, "a.csv").is_ok());
        for name in [
            "../b.csv",
            outside.to_str().unwrap(),
            "link.csv",
            "missing.csv",
            "",
        ] {
            assert!(
                matches!(resolve_inside(&folder, name), Err(FolderError::Outside)),
                "{name}"
            );
        }
        assert!(matches!(
            resolve_inside(&folder, "a.key"),
            Err(FolderError::Unsupported)
        ));
    }

    #[test]
    fn an_answer_key_brings_its_pictures() {
        let home = tempfile::tempdir().unwrap();
        let course = Course::create(&home.path().join("course"), Some("t")).unwrap();
        let folder = home.path().join("Quiz 3");
        std::fs::create_dir_all(folder.join("key/img")).unwrap();
        image::RgbImage::new(20, 10)
            .save(folder.join("key/img/graph.png"))
            .unwrap();
        image::RgbImage::new(5, 5)
            .save(home.path().join("outside.png"))
            .unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            home.path().join("outside.png"),
            folder.join("key/img/link.png"),
        )
        .unwrap();
        let key = "- (2 points) Q\n  - **Image**\n    - ![See img/graph.png](img/graph.png){width=55%}\n    - ![](img/link.png)\n    - ![](img/gone.png)\n  - **Answer**\n    - 2\n";
        std::fs::write(folder.join("key/qa.md"), key).unwrap();

        let made = create_from_key(&course, &folder, "key/qa.md").unwrap();
        // The link leaves the folder, so it is refused like a missing file.
        assert_eq!(
            made.picture_problems,
            [
                "Picture img/gone.png: That file is not in the folder.",
                "Picture img/link.png: That file is not in the folder.",
            ]
        );
        let stored = assignments::source(&course, &made.id).unwrap();
        let document = parse_qa_markdown(&stored).unwrap();
        let images = &document.questions[0].images;
        assert!(crate::styles::asset_path(&course, &images[0].src).is_ok());
        assert_eq!(
            (images[0].alt.as_str(), images[0].width),
            ("See img/graph.png", 55)
        );
        assert_eq!(images[2].src, "img/gone.png");
    }

    #[test]
    fn the_sample_folder_holds_every_picture_its_key_names() {
        let folder =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/Complete Course Assignment");
        let key = std::fs::read_to_string(folder.join("course-default-answer-key.md")).unwrap();
        let document = parse_qa_markdown(&key).unwrap();
        let images = assignments::pictures(&document);
        assert!(!images.is_empty());
        for image in images {
            assert!(folder.join(&image.src).is_file(), "{}", image.src);
        }
    }
}
