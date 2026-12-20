//! The text of a typed answer key in a file: Markdown, plain text, CSV, a
//! Word document or a PDF that carries its text. Nothing is read by OCR.

use crate::pdf::PdfDocument;
use crate::qa::answer_import::{ImportReview, review_import};
use regex::Regex;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::LazyLock;

/// The largest file read as an answer key.
pub const MAX_KEY_FILE_BYTES: usize = 10 * 1024 * 1024;
/// The most text a Word document may unpack to.
const MAX_DOCX_TEXT: u64 = 50 * 1024 * 1024;
/// Names the refusal of a PDF without text, for the web app to act on.
pub const NO_TEXT_PDF_CODE: &str = "no_text_pdf";

const NO_TEXT_PDF: &str = "This PDF has no text to read: it looks like a scan or a photo. Choose a typed key (.md, .txt, .docx, .csv or a PDF with text), paste its rows from a spreadsheet, or have your AI assistant read a copy you filled in by hand.";

/// Why a file cannot be imported; the message is for the teacher.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct KeyFileError {
    pub message: String,
    pub code: Option<&'static str>,
}

impl From<String> for KeyFileError {
    fn from(message: String) -> Self {
        Self {
            message,
            code: None,
        }
    }
}

fn refuse<T>(message: impl Into<String>) -> Result<T, KeyFileError> {
    Err(message.into().into())
}

/// What importing this file would change in the answer key `current`.
pub fn review_key_file(
    current: &str,
    filename: &str,
    data: &[u8],
) -> Result<ImportReview, KeyFileError> {
    let text = read_key_text(filename, data)?;
    let table = matches!(extension(filename).as_str(), "csv" | "tsv");
    Ok(review_import(current, &text, table)?)
}

fn extension(filename: &str) -> String {
    Path::new(filename)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn read_key_text(filename: &str, data: &[u8]) -> Result<String, KeyFileError> {
    let text = match extension(filename).as_str() {
        "md" | "txt" | "text" | "csv" | "tsv" => decode_text(data),
        "docx" => match docx_text(data) {
            Some(text) => text,
            None => return refuse("This is not a Word (.docx) document that can be read."),
        },
        "pdf" => {
            let text = pdf_text(data)?;
            if text.trim().is_empty() {
                return Err(KeyFileError {
                    message: NO_TEXT_PDF.into(),
                    code: Some(NO_TEXT_PDF_CODE),
                });
            }
            text
        }
        other => {
            let shown = match other {
                "" => filename.to_string(),
                other => format!(".{other}"),
            };
            return refuse(format!(
                "Cannot read a '{shown}' file. Use .md, .txt, .docx, a PDF with text, or .csv."
            ));
        }
    };
    if text.trim().is_empty() {
        return refuse("This file is empty.");
    }
    Ok(text)
}

/// UTF-8, UTF-16 with its mark, else Windows-1252, which is what Excel on
/// Windows writes.
fn decode_text(data: &[u8]) -> String {
    let utf16 = |read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = data[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| read(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    if data.starts_with(&[0xff, 0xfe]) {
        return utf16(u16::from_le_bytes);
    }
    if data.starts_with(&[0xfe, 0xff]) {
        return utf16(u16::from_be_bytes);
    }
    match std::str::from_utf8(data) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
        Err(_) => data.iter().map(|byte| windows_1252(*byte)).collect(),
    }
}

fn windows_1252(byte: u8) -> char {
    // 0x80 to 0x9f; the rest is as in Latin-1. Unused places are U+FFFD.
    const HIGH: &str = "€\u{fffd}‚ƒ„…†‡ˆ‰Š‹Œ\u{fffd}Ž\u{fffd}\u{fffd}‘’“”•–—˜™š›œ\u{fffd}žŸ";
    match byte {
        0x80..=0x9f => HIGH
            .chars()
            .nth(usize::from(byte - 0x80))
            .unwrap_or('\u{fffd}'),
        _ => char::from(byte),
    }
}

/// The paragraphs of a Word document outside its tables, one to a line.
fn docx_text(data: &[u8]) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).ok()?;
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .ok()?
        .take(MAX_DOCX_TEXT)
        .read_to_string(&mut xml)
        .ok()?;
    let mut text = String::new();
    // How deep in tables and text boxes, and in a run of text.
    let (mut aside, mut run) = (0usize, 0usize);
    let mut pieces = xml.split('<');
    pieces.next();
    for piece in pieces {
        let (tag, content) = piece.split_once('>')?;
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .find(|part| !part.is_empty())
            .unwrap_or("");
        let closes = tag.starts_with('/');
        let empty = tag.ends_with('/');
        match (name, closes) {
            _ if empty && matches!(name, "w:tbl" | "w:txbxContent" | "w:r" | "w:t") => {}
            ("w:tbl" | "w:txbxContent", false) => aside += 1,
            ("w:tbl" | "w:txbxContent", true) => aside = aside.saturating_sub(1),
            ("w:r", false) => run += 1,
            ("w:r", true) => run = run.saturating_sub(1),
            _ if aside > 0 => {}
            ("w:t", false) => text.push_str(&unescape(content)),
            // Tab stops, outside runs, have the same name.
            ("w:tab", false) if run > 0 => text.push('\t'),
            ("w:br" | "w:cr", false) => text.push('\n'),
            ("w:p", true) => text.push('\n'),
            _ => {}
        }
    }
    Some(text)
}

/// XML text with its entities read.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let Some((entity, next)) = after.split_once(';') else {
            out.push('&');
            rest = after;
            continue;
        };
        let code = match entity.strip_prefix('#') {
            Some(number) => match number.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => number.parse().ok(),
            },
            None => None,
        };
        out.push(match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => code.and_then(char::from_u32).unwrap_or('\u{fffd}'),
        });
        rest = next;
    }
    out.push_str(rest);
    out
}

/// The text a PDF carries itself, one printed line to a line; empty for a
/// scan. An answer after its question on the same line gets its own line.
fn pdf_text(data: &[u8]) -> Result<String, KeyFileError> {
    static INLINE_ANSWER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s+((?:Solution|Answers?)\s*:)").expect("a valid pattern")
    });
    let document = PdfDocument::open(data.to_vec())
        .map_err(|e| KeyFileError::from(format!("This PDF could not be read. {e}")))?;
    let mut lines: Vec<String> = Vec::new();
    for page in 0..document.page_count() {
        // A page that cannot be read counts as a scan.
        let mut last = None;
        for word in document.page_words(page).unwrap_or_default() {
            match lines.last_mut() {
                Some(line) if last == Some(word.line) => {
                    line.push(' ');
                    line.push_str(&word.text);
                }
                _ => lines.push(word.text),
            }
            last = Some(word.line);
        }
    }
    let lines: Vec<_> = lines
        .iter()
        .map(|line| INLINE_ANSWER.replace_all(line, "\n$1"))
        .collect();
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn docx(body: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        write!(
            zip,
            "<?xml version=\"1.0\"?><w:document><w:body>{body}</w:body></w:document>"
        )
        .unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn text_files_are_decoded_however_they_were_saved() {
        assert_eq!(read_key_text("a.md", b"\xef\xbb\xbf1: x").unwrap(), "1: x");
        assert_eq!(
            read_key_text("a.CSV", b"1;Caf\xe9 \x80;2").unwrap(),
            "1;Café €;2"
        );
        assert_eq!(read_key_text("a.txt", b"\xff\xfe1\0:\0x\0").unwrap(), "1:x");
    }

    #[test]
    fn a_word_documents_paragraphs_are_read() {
        let data = docx(
            "<w:p><w:pPr><w:tabs><w:tab w:val=\"left\"/></w:tabs></w:pPr><w:r><w:t>1. Is 2 &lt; 3 &amp; 4?</w:t></w:r></w:p>\
             <w:tbl><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
             <w:p/><w:p><w:r><w:t xml:space=\"preserve\">Answer: </w:t></w:r><w:r><w:t/><w:tab/><w:t>caf&#233;</w:t></w:r></w:p>",
        );
        assert_eq!(
            read_key_text("a.docx", &data).unwrap(),
            "1. Is 2 < 3 & 4?\nAnswer: \tcafé\n"
        );
    }

    #[test]
    fn a_pdf_with_text_is_read_and_a_scan_is_refused_by_its_code() {
        let sample = |name: &str| {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
            std::fs::read(folder.join(name)).unwrap()
        };
        let text = read_key_text(
            "key.pdf",
            &sample("Assignment Template/Course Default Assignment.pdf"),
        )
        .unwrap();
        assert!(text.contains("1. (4 pts) The graph below"), "{text}");
        let scan = crate::pdf::split_pages(
            &sample("Course Assignment Scan/Entire Course Submission Scan.pdf"),
            &[0],
        )
        .unwrap();
        let refused = read_key_text("scan.pdf", &scan).unwrap_err();
        assert_eq!(refused.code, Some(NO_TEXT_PDF_CODE));
    }

    #[test]
    fn other_files_are_refused_with_the_reason() {
        let refused = |name: &str, data: &[u8]| read_key_text(name, data).unwrap_err().message;
        assert!(refused("key.xlsx", b"x").contains("Cannot read a '.xlsx' file"));
        assert!(refused("a.txt", b"  \n").contains("empty"));
        assert!(refused("a.pdf", b"not a pdf").contains("could not be read"));
        assert!(refused("a.docx", b"not a docx").contains("not a Word"));
    }
}
