//! A Canvas "Download Submissions" zip: which student each file is from, and
//! one PDF per student.
//!
//! Canvas names every file `smithjohn_late_123456_7890123_Quiz 1.pdf`: the
//! student's name squashed, whether it was late, the user and submission
//! numbers, and the file's own name. The zip is read in place.

use super::photos::{BlankPages, from_heic, photo_page};
use crate::identity::name_words;
use crate::pdf::{merge_pdfs, page_count};
use crate::scans::{MAX_SCAN_BYTES, ScanStudent};
use regex::Regex;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use zip::ZipArchive;

/// The largest zip accepted, in bytes (2 GB).
pub const MAX_DOWNLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// What a file's name says about who uploaded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasName {
    /// Letters only, in lower case; empty when grading was anonymous.
    pub name: String,
    pub user: String,
    pub submission: String,
    pub late: bool,
}

impl CanvasName {
    /// The student for a message.
    pub fn label(&self) -> String {
        if self.name.is_empty() {
            format!("Canvas user {}", self.user)
        } else {
            self.name.clone()
        }
    }

    /// The name of the student's PDF.
    pub fn filename(&self) -> String {
        let name = if self.name.is_empty() {
            "anonymous"
        } else {
            &self.name
        };
        let late = if self.late { "_late" } else { "" };
        format!("{name}{late}_{}_{}.pdf", self.user, self.submission)
    }
}

/// The parts of a name Canvas gave, and the file's own name; `None` for a
/// file Canvas did not name.
fn canvas_name(filename: &str) -> Option<(CanvasName, String)> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^([^\W\d_]+)(_late)?_(\d{3,})_(\d{3,})(?:_(.*))?$")
            .expect("Canvas file name regex")
    });
    let (stem, suffix) = filename.rsplit_once('.').unwrap_or((filename, ""));
    let found = NAME.captures(stem)?;
    let name: String = found[1]
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphabetic())
        .collect();
    let own = found.get(5).map_or("", |own| own.as_str());
    Some((
        CanvasName {
            name: if name == "anon" || name == "anonymous" {
                String::new()
            } else {
                name
            },
            user: found[3].to_string(),
            submission: found[4].to_string(),
            late: found.get(2).is_some(),
        },
        format!("{own}.{suffix}"),
    ))
}

/// What a file is, by its ending.
enum Kind {
    Pdf,
    Photo,
    Heic,
    /// No pages to grade: what it is.
    Other(String),
}

fn kind(filename: &str) -> Kind {
    let suffix = filename
        .rsplit_once('.')
        .map(|(_, suffix)| suffix.to_lowercase())
        .unwrap_or_default();
    let what = match suffix.as_str() {
        "pdf" => return Kind::Pdf,
        "jpg" | "jpeg" | "png" => return Kind::Photo,
        "heic" | "heif" => return Kind::Heic,
        "doc" | "docx" => "a Word file".to_string(),
        "pages" => "a Pages file".into(),
        "odt" | "rtf" => "a text document".into(),
        "txt" => "a plain-text file".into(),
        "html" | "htm" => "a text entry typed into Canvas".into(),
        "" => "a file without an ending".into(),
        other => format!("a .{other} file"),
    };
    Kind::Other(what)
}

/// Compare names so that "page 2" comes before "page 10".
fn natural(a: &str, b: &str) -> Ordering {
    fn parts(text: &str) -> Vec<(bool, String)> {
        let mut parts: Vec<(bool, String)> = Vec::new();
        for c in text.to_lowercase().chars() {
            let digit = c.is_ascii_digit();
            match parts.last_mut() {
                Some((number, part)) if *number == digit => part.push(c),
                _ => parts.push((digit, c.to_string())),
            }
        }
        parts
    }
    for (a, b) in parts(a).iter().zip(&parts(b)) {
        let order = if a.0 && b.0 {
            let (a, b) = (a.1.trim_start_matches('0'), b.1.trim_start_matches('0'));
            a.len().cmp(&b.len()).then_with(|| a.cmp(b))
        } else {
            a.1.cmp(&b.1)
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

struct Upload {
    /// Its place in the zip.
    index: usize,
    filename: String,
    own_name: String,
}

/// One student's files, in page order.
pub struct StudentFiles {
    pub canvas: CanvasName,
    uploads: Vec<Upload>,
}

/// One student's PDF.
#[derive(Debug, Default)]
pub struct StudentPdf {
    /// `None` when none of the files could be used.
    pub pdf: Option<Vec<u8>>,
    /// Photos that could not be laid on the blank assignment.
    pub crooked: usize,
    /// Files left out: name and reason.
    pub skipped: Vec<String>,
}

pub struct Download {
    archive: ZipArchive<BufReader<File>>,
    pub students: Vec<StudentFiles>,
    /// Files that are nobody's paper: name and reason.
    pub skipped: Vec<String>,
}

impl Download {
    /// Read what a zip holds. The error is for the teacher.
    pub fn open(path: &Path) -> Result<Self, String> {
        const NOT_A_ZIP: &str =
            "This file could not be opened as a zip file. Download the submissions again.";
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|_| NOT_A_ZIP)?;
        let mut skipped = Vec::new();
        let mut students: BTreeMap<String, StudentFiles> = BTreeMap::new();
        for index in 0..archive.len() {
            let entry = archive.by_index_raw(index).map_err(|_| NOT_A_ZIP)?;
            let whole = entry.name().map_err(|_| NOT_A_ZIP)?.replace('\\', "/");
            let filename = whole.rsplit('/').next().unwrap_or_default().to_string();
            if entry.is_dir() || filename.starts_with('.') || whole.starts_with("__MACOSX/") {
                continue;
            }
            let Some((canvas, own_name)) = canvas_name(&filename) else {
                skipped.push(format!(
                    "{filename}: not named by Canvas, so its student is unknown"
                ));
                continue;
            };
            if let Kind::Other(what) = kind(&filename) {
                skipped.push(format!("{filename}: {what}, which has no pages to grade"));
                continue;
            }
            let student = students
                .entry(canvas.user.clone())
                .or_insert_with(|| StudentFiles {
                    canvas: canvas.clone(),
                    uploads: Vec::new(),
                });
            student.canvas.late |= canvas.late;
            // The newest submission names the paper.
            if natural(&canvas.submission, &student.canvas.submission) == Ordering::Greater {
                student.canvas.submission = canvas.submission;
            }
            student.uploads.push(Upload {
                index,
                filename,
                own_name,
            });
        }
        if students.is_empty() {
            return Err(format!(
                "No PDF or photo from Canvas was found in this zip{}. In Canvas, open the \
                 assignment and choose Download Submissions.",
                match skipped.len() {
                    0 => String::new(),
                    count => format!(" ({count} file(s) skipped)"),
                }
            ));
        }
        let mut students: Vec<StudentFiles> = students.into_values().collect();
        for student in &mut students {
            student
                .uploads
                .sort_by(|a, b| natural(&a.own_name, &b.own_name));
        }
        Ok(Self {
            archive,
            students,
            skipped,
        })
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let damaged = |_| "damaged in the zip".to_string();
        let entry = self
            .archive
            .by_index(index)
            .map_err(|_| "damaged in the zip")?;
        // The size a zip states can be wrong, so what is read is counted.
        let mut bytes = Vec::new();
        entry
            .take(MAX_SCAN_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(damaged)?;
        if bytes.len() as u64 > MAX_SCAN_BYTES {
            return Err("larger than 250 MB".into());
        }
        Ok(bytes)
    }

    /// Every page a student handed in, as one PDF. `blank` is asked for the
    /// blank assignment when there is a photo to lay on it.
    pub fn student_pdf<'b>(
        &mut self,
        position: usize,
        blank: impl Fn() -> Option<&'b BlankPages>,
    ) -> StudentPdf {
        let mut made = StudentPdf::default();
        let files: Vec<(usize, String)> = self.students[position]
            .uploads
            .iter()
            .map(|upload| (upload.index, upload.filename.clone()))
            .collect();
        let mut parts = Vec::new();
        for (index, filename) in files {
            let part = self.read(index).and_then(|bytes| {
                let photo = match kind(&filename) {
                    Kind::Photo => bytes,
                    Kind::Heic => from_heic(&bytes)?,
                    _ => {
                        return match page_count(&bytes) {
                            Ok(0) => Err("a PDF with no pages".into()),
                            Ok(_) => Ok(bytes),
                            Err(e) => Err(e.to_string()),
                        };
                    }
                };
                let (page, straight) = photo_page(&photo, blank())?;
                made.crooked += usize::from(!straight);
                Ok(page)
            });
            match part {
                Ok(part) => parts.push(part),
                Err(why) => made.skipped.push(format!("{filename}: {why}")),
            }
        }
        made.pdf = match &parts[..] {
            [] => None,
            // Kept as it came, so importing it again is recognised.
            [_] => parts.pop(),
            several => {
                let several: Vec<&[u8]> = several.iter().map(Vec::as_slice).collect();
                match merge_pdfs(&several) {
                    Ok(joined) => Some(joined),
                    Err(e) => {
                        let who = self.students[position].canvas.label();
                        made.skipped
                            .push(format!("{who}: the files could not be joined ({e})"));
                        None
                    }
                }
            }
        };
        made
    }
}

/// Who on the roster Canvas's squashed name is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameMatch<'a> {
    One(&'a ScanStudent),
    /// Fits these alike, or only starts like one: a person decides.
    Maybe(Vec<&'a ScanStudent>),
    Nobody,
}

/// The ways Canvas could have squashed a name: its words in any order.
fn squashed(name: &str) -> HashSet<String> {
    let words = name_words(name);
    if words.len() > 4 {
        let (last, rest) = (&words[words.len() - 1], &words[..words.len() - 1]);
        return HashSet::from([words.concat(), format!("{last}{}", rest.concat())]);
    }
    let mut orders = vec![(String::new(), words)];
    let mut found = HashSet::new();
    while let Some((start, rest)) = orders.pop() {
        if rest.is_empty() {
            if !start.is_empty() {
                found.insert(start);
            }
            continue;
        }
        for index in 0..rest.len() {
            let mut rest = rest.clone();
            let word = rest.remove(index);
            orders.push((format!("{start}{word}"), rest));
        }
    }
    found
}

pub fn match_name<'a>(canvas: &CanvasName, roster: &'a [ScanStudent]) -> NameMatch<'a> {
    let name = canvas.name.as_str();
    if name.is_empty() {
        return NameMatch::Nobody;
    }
    let who = |fits: &dyn Fn(&str) -> bool| -> Vec<&'a ScanStudent> {
        roster
            .iter()
            .filter(|student| squashed(&student.name).iter().any(|key| fits(key)))
            .collect()
    };
    let whole = who(&|key| key == name);
    match whole[..] {
        [student] => return NameMatch::One(student),
        [] => {}
        _ => return NameMatch::Maybe(whole),
    }
    let start = who(&|key| {
        key.len().min(name.len()) >= 4 && (key.starts_with(name) || name.starts_with(key))
    });
    if start.is_empty() {
        NameMatch::Nobody
    } else {
        NameMatch::Maybe(start)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub(crate) fn zip_of(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn sample(name: &str) -> Vec<u8> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
        std::fs::read(folder.join(name)).unwrap()
    }

    fn named(name: &str) -> CanvasName {
        canvas_name(&format!("{name}_1234_5678_x.pdf")).unwrap().0
    }

    #[test]
    fn canvas_file_names_are_read() {
        let (name, own) = canvas_name("obrienzoë_LATE_123456_7890123_Quiz_1-2.pdf").unwrap();
        assert_eq!(
            (name.name.as_str(), name.user.as_str(), name.late),
            ("obrienzoe", "123456", true)
        );
        assert_eq!(own, "Quiz_1-2.pdf");
        assert_eq!(name.filename(), "obrienzoe_late_123456_7890123.pdf");
        assert_eq!(named("anon").label(), "Canvas user 1234");
        for other in ["quiz_1_alice.pdf", "notes.txt", "ada_12_34_x.pdf"] {
            assert!(canvas_name(other).is_none(), "{other}");
        }
    }

    #[test]
    fn names_match_one_student_or_wait_for_a_person() {
        let roster: Vec<ScanStudent> = [
            ("1", "John Smith"),
            ("2", "Zoë Ann O'Brien"),
            ("3", "Ana María de la Cruz Vega"),
            ("4", "Lee Kim"),
            ("5", "Kim Lee"),
        ]
        .map(|(id, name)| ScanStudent {
            student_id: id.into(),
            name: name.into(),
        })
        .into();
        let ids = |found: NameMatch<'_>| -> (bool, Vec<String>) {
            match found {
                NameMatch::One(student) => (true, vec![student.student_id.clone()]),
                NameMatch::Maybe(some) => {
                    (false, some.iter().map(|s| s.student_id.clone()).collect())
                }
                NameMatch::Nobody => (false, vec![]),
            }
        };
        let of = |name: &str| ids(match_name(&named(name), &roster));
        let one = |id: &str| (true, vec![id.to_string()]);
        assert_eq!(of("smithjohn"), one("1"));
        assert_eq!(of("obrienzoeann"), one("2"));
        assert_eq!(of("vegaanamariadelacruz"), one("3"));
        // The same words in both orders, and a name that only starts alike.
        assert_eq!(of("leekim"), (false, vec!["4".into(), "5".into()]));
        assert_eq!(of("smithjohnpaul"), (false, vec!["1".into()]));
        assert_eq!(of("hoppergrace"), (false, vec![]));
        assert_eq!(of("anonymous"), (false, vec![]));
    }

    #[test]
    fn a_students_files_become_one_pdf_in_order() {
        let scan = sample("Course Assignment Scan/Entire Course Submission Scan.pdf");
        let page = |index: usize| crate::pdf::split_pages(&scan, &[index]).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("submissions.zip");
        zip_of(
            &path,
            &[
                ("smithjohn_111_900_page 10.pdf", &page(2)),
                ("smithjohn_111_900_page 2.pdf", &scan),
                ("leekim_late_222_901_quiz.pdf", &page(0)),
                ("leekim_222_901_essay.docx", b"x"),
                ("coxbob_333_902_bad.pdf", b"not a pdf"),
                ("__MACOSX/._smithjohn_111_900_page 2.pdf", b"x"),
                ("README.txt", b"x"),
            ],
        );
        let mut download = Download::open(&path).unwrap();
        assert_eq!(download.skipped.len(), 2, "{:?}", download.skipped);
        let labels: Vec<_> = download
            .students
            .iter()
            .map(|s| (s.canvas.label(), s.canvas.late))
            .collect();
        assert_eq!(
            labels,
            [
                ("smithjohn".to_string(), false),
                ("leekim".into(), true),
                ("coxbob".into(), false)
            ]
        );
        let joined = download.student_pdf(0, || None).pdf.unwrap();
        assert_eq!(page_count(&joined).unwrap(), page_count(&scan).unwrap() + 1);
        assert_eq!(download.student_pdf(1, || None).pdf.unwrap(), page(0));
        let bad = download.student_pdf(2, || None);
        assert!(bad.pdf.is_none() && bad.skipped[0].starts_with("coxbob_333_902_bad.pdf: "));

        zip_of(&path, &[("README.txt", b"x")]);
        assert!(Download::open(&path).is_err());
        std::fs::write(&path, b"not a zip").unwrap();
        assert!(Download::open(&path).is_err());
    }

    #[test]
    fn a_photo_is_laid_on_the_blank_page_it_shows() {
        let scan = sample("Course Assignment Scan/Entire Course Submission Scan.pdf");
        let blank = crate::pdf::split_range(&scan, 0..2).unwrap();
        let document = crate::pdf::PdfDocument::open(blank.clone()).unwrap();
        let page = document.render_page(1, 130).unwrap();
        let (width, height) = (page.width, page.height);
        let page = image::RgbImage::from_raw(width, height, page.rgb).unwrap();
        // On a grey table, off centre and turned on its side.
        let mut photo =
            image::RgbImage::from_pixel(width + 300, height + 200, image::Rgb([120, 110, 100]));
        image::imageops::overlay(&mut photo, &page, 200, 60);
        let photo = image::DynamicImage::ImageRgb8(photo).rotate90();
        let mut jpeg = std::io::Cursor::new(Vec::new());
        photo.write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
        let jpeg = jpeg.into_inner();

        let pages = BlankPages::new(blank).unwrap();
        let (made, straight) = photo_page(&jpeg, Some(&pages)).unwrap();
        assert!(straight);
        let made = crate::pdf::PdfDocument::open(made).unwrap();
        assert_eq!(
            made.page_pixels(0, 72).unwrap(),
            document.page_pixels(1, 72).unwrap()
        );
        let (a, b) = (
            made.render_page(0, 40).unwrap(),
            document.render_page(1, 40).unwrap(),
        );
        assert_eq!((a.width, a.height), (b.width, b.height));
        let apart: u64 = a
            .rgb
            .iter()
            .zip(&b.rgb)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        let apart = apart as f64 / a.rgb.len() as f64;
        assert!(apart < 8.0, "{apart}");

        // Nothing to lay it on: a page all the same, and it says so.
        let (made, straight) = photo_page(&jpeg, None).unwrap();
        assert!(!straight);
        assert_eq!(page_count(&made).unwrap(), 1);
        assert!(photo_page(b"not a photo", None).is_err());
    }
}
