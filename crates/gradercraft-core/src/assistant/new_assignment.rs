//! A folder in which the assistant copies a blank assignment, a PDF, into an
//! answer key (`qa.md`) for a new assignment.
//!
//! [`make`], [`list`], [`review`] and [`delete`] are the teacher's side. The
//! assistant's side is [`Transcription`]: it looks at the PDF's pages, cuts
//! pictures out of them and checks the key, all inside the folder.
//!
//! Nothing becomes part of an assignment here. [`review`] hands the key to
//! the Create assignment editor, and the teacher decides there.

use super::{
    AssistantError, Done, FORMAT, KEY_FILE, KEY_FORMAT_GUIDE, Kind, Marker, NEW_ASSIGNMENT_GUIDE,
    NEW_ASSIGNMENT_PROMPT, Program, Purpose, course_name, format_size, free_folder, made_beside,
    make_folder, read_plain, refuse, safe_folder, slug, write, write_instructions, write_settings,
    write_within,
};
use crate::assignments;
use crate::course::Course;
use crate::folder_intake::printable_picture;
use crate::pdf::{PdfDocument, PdfError, RenderedPage};
use crate::qa::media::{MAX_IMAGE_WIDTH, MIN_IMAGE_WIDTH, replace_image_paths};
use crate::qa::{KeyCheck, QaDocument, check_answer_key, parse_qa_markdown};
use crate::question_images::MAX_IMAGE_BYTES;
use crate::registry::utc_now_iso;
use crate::template::{MAX_TEMPLATE_BYTES, add_asset, pdf_filename, template_identity};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The teacher's PDF, as it is called in the folder.
const ASSIGNMENT: &str = "assignment.pdf";
/// Where the pictures cut out of the PDF go.
const PICTURES: &str = "images";
/// Where whole pages go, for the assistant to look at.
const PAGES: &str = "pages";
/// Part of the folder's name, which its list looks for.
const NAMED: &str = "-ai-new-assignment";
/// The largest answer key that is read. A real one is far smaller.
const MAX_KEY_BYTES: usize = 2 * 1024 * 1024;
/// The longest side, in pixels, of a page shown to the assistant: about what
/// such programs look at before they make a picture smaller themselves.
const SHOWN_SIDE: u64 = 1650;
/// The longest side, in pixels, a page is drawn at to cut a picture from it.
const CUT_SIDE: u64 = 5000;
/// How sharp a picture is cut out, in dots per inch: the first of these that
/// gives a file small enough to import.
const CUT_DPI: [u32; 3] = [300, 200, 150];
/// A cut narrower or lower than this, in pixels, is surely a mistake.
const SMALLEST_CUT: u32 = 8;
const LONGEST_NAME: usize = 60;
/// The share of a printed page that a question's text is wide.
const TEXT_SHARE: f64 = 0.76;

/// Which course a folder is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    course: PathBuf,
    /// The PDF's name without `.pdf`.
    title: String,
    /// When the folder was made, as an ISO date and time.
    made: String,
}

/// One folder, for the teacher (the contract's `NewAssignmentFolder`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewAssignmentFolder {
    pub name: String,
    pub path: String,
    pub title: String,
    pub made: String,
    /// Whether the assistant wrote `qa.md` already.
    pub has_key: bool,
}

impl NewAssignmentFolder {
    fn at(path: &Path, origin: Origin) -> Self {
        let name = path.file_name().unwrap_or_default();
        // As `review` reads it: a link does not count as the key.
        let key = std::fs::symlink_metadata(path.join(KEY_FILE));
        Self {
            name: name.to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
            title: origin.title,
            made: origin.made,
            has_key: key.is_ok_and(|found| found.is_file()),
        }
    }
}

/// What Create assignment shows (the contract's `NewAssignmentFolders`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewAssignmentFolders {
    /// Newest first.
    pub folders: Vec<NewAssignmentFolder>,
    /// Whether an assistant is kept inside its folder on this system.
    pub assistant_fenced: bool,
    /// What the teacher says to the assistant.
    pub prompt: String,
}

/// The key the assistant wrote (the contract's `NewAssignmentReview`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NewAssignmentReview {
    pub title: String,
    /// The key for the editor, its pictures in the course; `None` when there
    /// are errors.
    pub qa_markdown: Option<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// Questions and points of the first version, when the key has versions.
    pub questions: usize,
    pub total_points: f64,
}

/// The new-assignment folders made for a course, newest first.
pub fn list(course: &Course, program: &Program) -> NewAssignmentFolders {
    NewAssignmentFolders {
        folders: folders(course),
        assistant_fenced: program.is_fenced(),
        prompt: NEW_ASSIGNMENT_PROMPT.to_string(),
    }
}

fn folders(course: &Course) -> Vec<NewAssignmentFolder> {
    let ours = |marker: &Marker| {
        marker.kind == Kind::NewAssignment
            && marker
                .new_assignment
                .as_ref()
                .is_some_and(|origin| origin.course == course.root())
    };
    let mut found: Vec<_> = made_beside(course, NAMED, ours)
        .into_iter()
        .filter_map(|(path, marker)| Some(NewAssignmentFolder::at(&path, marker.new_assignment?)))
        .collect();
    // Dates of this form sort as text.
    found.sort_by(|a, b| b.made.cmp(&a.made));
    found
}

fn find(course: &Course, name: &str) -> Done<PathBuf> {
    folders(course)
        .into_iter()
        .find(|folder| folder.name == name)
        .map(|folder| PathBuf::from(folder.path))
        .ok_or_else(|| {
            AssistantError::NotFound(format!(
                "No folder called {name} was made for a new assignment in this course."
            ))
        })
}

/// Make a folder beside the course for the assistant to copy `pdf` in, a
/// blank assignment the teacher uploaded as `filename`.
///
/// Fails when the file is not a PDF that can be read, is too large or has
/// too many pages, and where the assistant is not fenced until the teacher
/// confirmed.
pub fn make(
    course: &Course,
    filename: &str,
    pdf: &[u8],
    program: &Program,
) -> Done<NewAssignmentFolder> {
    program.check_fence()?;
    let refused = |e: crate::assignment_pdf::TemplateError| AssistantError::Refused(e.to_string());
    let filename = pdf_filename(filename).map_err(refused)?;
    if pdf.len() > MAX_TEMPLATE_BYTES {
        return refuse(TOO_LARGE);
    }
    // The rules of an uploaded template. The second check is the part of
    // GraderCraft that draws pages, which the assistant depends on.
    template_identity(pdf, &filename).map_err(refused)?;
    if PdfDocument::open(pdf.to_vec()).is_err() {
        return refuse("This is not a PDF that can be read.");
    }
    let title = title_from(&filename);
    let root = course.root();
    let parent = root.parent().unwrap_or(root);
    let name = format!("{}-{}{NAMED}", course_name(course), slug(&title));
    let target = free_folder(parent, &name, |_| false);
    let origin = Origin {
        course: root.to_path_buf(),
        title,
        made: utc_now_iso(),
    };
    make_folder(&target, |folder| {
        write(&folder.join(ASSIGNMENT), pdf)?;
        write(&folder.join("qa-format.md"), KEY_FORMAT_GUIDE)?;
        safe_folder(folder, &folder.join(PICTURES))?;
        write_instructions(folder, NEW_ASSIGNMENT_GUIDE, &[("og", &program.shell())])?;
        write_settings(folder, root, program)?;
        Marker {
            format: FORMAT,
            kind: Kind::NewAssignment,
            purpose: Purpose::default(),
            name: String::new(),
            key: None,
            new_assignment: Some(origin.clone()),
        }
        .write(folder)
    })?;
    Ok(NewAssignmentFolder::at(&target, origin))
}

/// What a PDF over the limit is refused with.
pub const TOO_LARGE: &str = "The assignment's PDF can be at most 50 MB.";

/// The PDF's name without its ending, on one line and not too long.
fn title_from(filename: &str) -> String {
    let stem = &filename[..filename.len() - ".pdf".len()];
    let plain: String = stem.chars().filter(|c| !c.is_control()).take(200).collect();
    match plain.trim() {
        "" => "Assignment".to_string(),
        title => title.to_string(),
    }
}

/// Delete a folder made for a new assignment of this course, and never
/// anything else. Assignments already created from it stay.
pub fn delete(course: &Course, name: &str) -> Done<()> {
    // Only folders with our marker for this course are found, and no links;
    // links inside the folder are removed, not followed.
    let folder = find(course, name)?;
    std::fs::remove_dir_all(&folder).or_else(|e| {
        refuse(format!(
            "The folder could not be deleted: {e}. Close the apps that use {}.",
            folder.display()
        ))
    })
}

/// Read the key the assistant wrote, for the Create assignment editor.
///
/// Its pictures are copied into the course as uploaded ones are, but only
/// when nothing is wrong: with errors the course stays as it was. Fails when
/// there is no such folder, or no readable `qa.md` in it.
pub fn review(course: &Course, name: &str) -> Done<NewAssignmentReview> {
    let folder = find(course, name)?;
    let text = key_text(&folder)?;
    let Checked {
        check,
        document,
        pictures,
    } = check_key(&folder, &text);
    let (questions, total_points) = document.as_ref().map_or((0, 0.0), size);
    let title = document
        .as_ref()
        .map_or_else(String::new, assignments::title_of);
    let qa_markdown = if check.ok() {
        let mut kept = HashMap::new();
        for (src, (bytes, extension)) in pictures {
            let stored = add_asset(course, &bytes, extension)
                .or_else(|e| refuse(format!("Picture {src} could not be kept: {e}")))?;
            kept.insert(src, stored);
        }
        Some(replace_image_paths(&text, &kept))
    } else {
        None
    };
    Ok(NewAssignmentReview {
        title,
        qa_markdown,
        errors: check.errors,
        warnings: check.warnings,
        questions,
        total_points,
    })
}

/// How many questions a key has, and their points together.
fn size(document: &QaDocument) -> (usize, f64) {
    let versions = &document.version_questions;
    let questions = versions.values().next().unwrap_or(&document.questions);
    let points = questions.iter().map(|one| one.points.value()).sum();
    (questions.len(), points)
}

fn key_text(folder: &Path) -> Done<String> {
    let Some(bytes) = read_plain(folder, Path::new(KEY_FILE), MAX_KEY_BYTES)? else {
        return refuse(format!(
            "The assistant has not written {KEY_FILE} in the folder yet."
        ));
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return refuse(format!("{KEY_FILE} is not plain text (UTF-8)."));
    };
    // Some editors put an invisible mark at the start of a file.
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// A picture ready to be kept in a course, and its file extension.
type Printable = (Vec<u8>, &'static str);

/// A key and the pictures it shows, looked at together.
struct Checked {
    check: KeyCheck,
    /// The key as data, when it could be read.
    document: Option<QaDocument>,
    /// By the path the key gives, only those that can be used.
    pictures: BTreeMap<String, Printable>,
}

/// Check a key of `folder`, and that each picture it shows is an ordinary
/// file in the folder's `images` that can be imported. Writes nothing.
fn check_key(folder: &Path, text: &str) -> Checked {
    let mut check = check_answer_key(text);
    let document = parse_qa_markdown(text).ok();
    let mut pictures = BTreeMap::new();
    if let Some(document) = &document {
        for image in assignments::pictures(document) {
            // Several questions may show the same picture.
            if pictures.contains_key(&image.src) {
                continue;
            }
            match picture(folder, &image.src) {
                Ok(ready) => {
                    pictures.insert(image.src.clone(), ready);
                }
                Err(why) => {
                    let error = format!("Picture {}: {why}", image.src);
                    if !check.errors.contains(&error) {
                        check.errors.push(error);
                    }
                }
            }
        }
        if let Some(sheet) = &document.formula_sheet {
            check.errors.push(format!(
                "Formula sheet {sheet}: leave formula_sheet out here. The teacher adds a formula \
                 sheet in GraderCraft."
            ));
        }
    }
    Checked {
        check,
        document,
        pictures,
    }
}

/// The picture a key calls `src`, or why it cannot be used.
fn picture(folder: &Path, src: &str) -> Result<Printable, String> {
    // `./images/a.png` is the same file; anything else must be spelled as
    // cut-picture gives it.
    let relative = Path::new(src.trim_start_matches("./"));
    if relative.parent() != Some(Path::new(PICTURES)) {
        return Err(format!(
            "only pictures in this folder's {PICTURES} folder can be used."
        ));
    }
    let bytes = read_plain(folder, relative, MAX_IMAGE_BYTES)
        .map_err(|e| e.to_string())?
        .ok_or("there is no such file.")?;
    printable_picture(relative, bytes)
}

// ----- The assistant's side -----

/// A new-assignment folder as the assistant works in it.
#[derive(Debug, Clone)]
pub struct Transcription {
    root: PathBuf,
}

/// The part of a page to cut out, each a share of the page from 0 to 1,
/// from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Transcription {
    /// The new-assignment folder that `start` is in, or `None` when it is in
    /// none.
    pub fn find(start: &Path) -> Option<Self> {
        let root = start
            .ancestors()
            .find(|folder| Marker::read(folder).is_some())?;
        let kind = Marker::read(root)?.kind;
        (kind == Kind::NewAssignment).then(|| Self {
            root: root.to_path_buf(),
        })
    }

    /// The same, or an error for the assistant.
    pub fn around(start: &Path) -> Done<Self> {
        Self::find(start).map_or_else(
            || {
                refuse(
                    "This command only works in a folder made for copying a PDF into a new \
                     assignment. The teacher makes one on the Create assignment page; run this \
                     command inside it.",
                )
            },
            Ok,
        )
    }

    fn pdf(&self) -> Done<PdfDocument> {
        let bytes = read_plain(&self.root, Path::new(ASSIGNMENT), MAX_TEMPLATE_BYTES)?;
        let Some(bytes) = bytes else {
            return refuse(format!("{ASSIGNMENT} is no longer in this folder."));
        };
        PdfDocument::open(bytes).or_else(|e| refuse(e.to_string()))
    }

    /// Draw page `number`, counted from 1, and return where the picture is.
    pub fn show_page(&self, number: usize) -> Done<PathBuf> {
        let pdf = self.pdf()?;
        let index = page_index(&pdf, number)?;
        // Any page is drawn to the same size, whatever its paper.
        let page = draw(&pdf, index, u32::MAX, SHOWN_SIDE)?;
        let path = self.root.join(PAGES).join(format!("page-{number}.png"));
        write_within(&self.root, &path, page.to_png().or_else(not_drawn)?)?;
        Ok(path)
    }

    /// Cut a part of page `number` out as `images/<name>.png`, replacing a
    /// picture of that name, and return the Markdown that shows it.
    ///
    /// Fails for a page or a part that is not there, and for a name that is
    /// more than plain letters, digits, `-` and `_`.
    pub fn cut_picture(&self, number: usize, cut: Cut, name: &str) -> Done<String> {
        // Checked first: the name becomes part of a path.
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if name.is_empty() || name.len() > LONGEST_NAME || !name.chars().all(plain) {
            return refuse(format!(
                "Name the picture with up to {LONGEST_NAME} letters, digits, - and _, without an \
                 ending, for example q3-graph."
            ));
        }
        // A little over is a rounding slip, not a mistake.
        let fits = |from: f64, long: f64| from >= 0.0 && long > 0.0 && from + long <= 1.0 + 1e-6;
        // Also refuses "not a number", which no comparison is true for.
        if !fits(cut.x, cut.width) || !fits(cut.y, cut.height) {
            return refuse(
                "The part to cut out must lie on the page. Give x, y, width and height as shares \
                 of the page from 0 to 1, for example 0.1 0.4 0.5 0.25.",
            );
        }
        let pdf = self.pdf()?;
        let index = page_index(&pdf, number)?;
        for dpi in CUT_DPI {
            let part = crop(&draw(&pdf, index, dpi, CUT_SIDE)?, cut)?;
            let png = part.to_png().or_else(not_drawn)?;
            if png.len() <= MAX_IMAGE_BYTES {
                let file = format!("{PICTURES}/{name}.png");
                write_within(&self.root, &self.root.join(&file), png)?;
                let width = printed_width(cut.width);
                return Ok(format!("![Describe the picture]({file}){{width={width}%}}"));
            }
        }
        refuse(format!(
            "That picture would be larger than {}. Cut out a smaller part.",
            format_size(MAX_IMAGE_BYTES as u64)
        ))
    }

    /// What is wrong with a key written for this folder: as for any key, and
    /// also the pictures it shows. The teacher cannot open it with errors.
    pub fn check_key(&self, text: &str) -> KeyCheck {
        check_key(&self.root, text).check
    }
}

fn not_drawn<T>(e: PdfError) -> Done<T> {
    refuse(format!("The page could not be drawn: {e}"))
}

/// The index of page `number`, which is counted from 1.
fn page_index(pdf: &PdfDocument, number: usize) -> Done<usize> {
    let pages = pdf.page_count();
    if (1..=pages).contains(&number) {
        return Ok(number - 1);
    }
    let has = if pages == 1 {
        "1 page".to_string()
    } else {
        format!("pages 1 to {pages}")
    };
    refuse(format!(
        "{ASSIGNMENT} has {has}; there is no page {number}."
    ))
}

/// Draw a page at `dpi`, or less where its longest side would be more than
/// `side` pixels.
fn draw(pdf: &PdfDocument, index: usize, dpi: u32, side: u64) -> Done<RenderedPage> {
    // At 72 dots per inch a pixel is a point, the unit of a PDF's sizes.
    let (width, height) = pdf.page_pixels(index, 72).or_else(not_drawn)?;
    let most = (72 * side / width.max(height)).max(1);
    let dpi = dpi.min(u32::try_from(most).unwrap_or(u32::MAX));
    pdf.render_page(index, dpi).or_else(not_drawn)
}

/// The part `cut` of a drawn page, rounded outward to whole pixels.
fn crop(page: &RenderedPage, cut: Cut) -> Done<RenderedPage> {
    let edges = |from: f64, long: f64, side: u32| {
        let first = (from * f64::from(side)).floor() as u32;
        let last = ((from + long) * f64::from(side)).ceil() as u32;
        (first.min(side), last.min(side))
    };
    let (left, right) = edges(cut.x, cut.width, page.width);
    let (top, bottom) = edges(cut.y, cut.height, page.height);
    if right - left < SMALLEST_CUT || bottom - top < SMALLEST_CUT {
        return refuse("That part is too small to see. Give a larger width and height.");
    }
    // Three bytes (red, green, blue) for each pixel, row after row.
    let at = |x: u32, y: u32| (y as usize * page.width as usize + x as usize) * 3;
    Ok(RenderedPage {
        width: right - left,
        height: bottom - top,
        rgb: (top..bottom)
            .flat_map(|y| &page.rgb[at(left, y)..at(right, y)])
            .copied()
            .collect(),
    })
}

/// The width, in percent of a question's text, that prints a picture about
/// as large as it was on its page, `share` of which it took.
fn printed_width(share: f64) -> u32 {
    let percent = (share / TEXT_SHARE * 100.0).round() as u32;
    percent.clamp(MIN_IMAGE_WIDTH, MAX_IMAGE_WIDTH)
}

#[cfg(test)]
mod tests;
