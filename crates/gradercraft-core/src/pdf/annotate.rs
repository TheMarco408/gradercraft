//! Notes put on a page with `lopdf`: a line of text in a box, and comments
//! behind an icon. Places are given as the page is shown (points from its
//! top-left corner), whatever its rotation; each note carries its own
//! drawing, so every PDF reader shows it the same.

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};

use super::PdfError;
use super::edit::{PageGeometry, geometry, load, save};

/// One note on page `page` (from 0).
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// Text shown in a box, from `(left, top)` to `(right, bottom)`.
    Line {
        page: usize,
        area: [f64; 4],
        text: String,
        size: f64,
        color: [f64; 3],
    },
    /// A comment that opens from an icon with its corner at `at`.
    Comment {
        page: usize,
        at: (f64, f64),
        text: String,
    },
}

const ICON: f64 = 20.0;
const ICON_DRAWING: &str = "q 1 0.86 0.35 rg 0.45 0.35 0 RG 1 w 1.5 4.5 17 14 re B \
     4.5 14.5 m 15.5 14.5 l 4.5 11.5 m 15.5 11.5 l 4.5 8.5 m 11.5 8.5 l S \
     0.45 0.35 0 rg 5 4.5 m 5 0.5 l 9.5 4.5 l f Q";

/// Where a shown point is in the page's own coordinates.
fn on_page(page: &PageGeometry, x: f64, y: f64) -> (f64, f64) {
    let area = page.crop_box;
    let (u, v) = match page.rotation {
        90 => (y, x),
        180 => (area.width() - x, y),
        270 => (area.width() - y, area.height() - x),
        _ => (x, area.height() - y),
    };
    (area.left + u, area.bottom + v)
}

/// A text string of the PDF: UTF-16 unless plain ASCII.
fn text_string(text: &str) -> Object {
    if text.is_ascii() {
        return Object::String(text.as_bytes().to_vec(), StringFormat::Literal);
    }
    let mut bytes = vec![0xFE, 0xFF];
    bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    Object::String(bytes, StringFormat::Hexadecimal)
}

fn numbers(values: impl IntoIterator<Item = f64>) -> Object {
    Object::Array(values.into_iter().map(Object::Real).collect())
}

/// The drawing of a note `width` x `height` points, upright as shown.
fn appearance(
    doc: &mut Document,
    rotation: u32,
    (width, height): (f64, f64),
    drawing: String,
    resources: Dictionary,
) -> ObjectId {
    let matrix = match rotation {
        90 => [0.0, 1.0, -1.0, 0.0, 0.0, 0.0],
        180 => [-1.0, 0.0, 0.0, -1.0, 0.0, 0.0],
        270 => [0.0, -1.0, 1.0, 0.0, 0.0, 0.0],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    let form = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "BBox" => numbers([0.0, 0.0, width, height]),
        "Matrix" => numbers(matrix),
        "Resources" => resources,
    };
    doc.add_object(Stream::new(form, drawing.into_bytes()))
}

/// The PDF with `notes` added.
pub fn add_notes(bytes: &[u8], notes: &[Note]) -> Result<Vec<u8>, PdfError> {
    let mut doc = load(bytes)?;
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    for note in notes {
        let (index, area, text) = match note {
            Note::Line {
                page, area, text, ..
            } => (*page, *area, text),
            Note::Comment { page, at, text } => {
                (*page, [at.0, at.1, at.0 + ICON, at.1 + ICON], text)
            }
        };
        let id = *pages.get(index).ok_or(PdfError::NoPage(index + 1))?;
        let shown = geometry(&doc, id);
        let size = (area[2] - area[0], area[3] - area[1]);
        let (a, b) = (
            on_page(&shown, area[0], area[1]),
            on_page(&shown, area[2], area[3]),
        );
        let rect = numbers([a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]);
        // Printed with the page.
        let mut annotation = dictionary! {
            "Type" => "Annot", "Rect" => rect, "Contents" => text_string(text), "F" => 4,
        };
        let drawn = match note {
            Note::Line {
                size: letters,
                color: [r, g, b],
                ..
            } => {
                let style = format!("{r} {g} {b} rg /Helv {letters} Tf");
                let escaped = text
                    .chars()
                    .filter(char::is_ascii)
                    .flat_map(|c| {
                        matches!(c, '(' | ')' | '\\')
                            .then_some('\\')
                            .into_iter()
                            .chain([c])
                    })
                    .collect::<String>();
                annotation.set("Subtype", "FreeText");
                annotation.set("DA", Object::string_literal(style.clone()));
                appearance(
                    &mut doc,
                    shown.rotation,
                    size,
                    format!(
                        "q BT {style} 2 {} Td ({escaped}) Tj ET Q",
                        size.1 - letters - 2.0
                    ),
                    dictionary! { "Font" => dictionary! { "Helv" => font } },
                )
            }
            Note::Comment { .. } => {
                annotation.set("Subtype", "Text");
                annotation.set("Name", "Comment");
                annotation.set("C", numbers([1.0, 0.86, 0.35]));
                appearance(
                    &mut doc,
                    shown.rotation,
                    size,
                    ICON_DRAWING.into(),
                    Dictionary::new(),
                )
            }
        };
        annotation.set("AP", dictionary! { "N" => drawn });
        let annotation = doc.add_object(annotation);
        let mut kept = doc
            .get_dictionary(id)
            .and_then(|page| page.get(b"Annots"))
            .and_then(|notes| doc.dereference(notes))
            .and_then(|(_, notes)| notes.as_array())
            .cloned()
            .unwrap_or_default();
        kept.push(Object::Reference(annotation));
        doc.get_object_mut(id)
            .and_then(Object::as_dict_mut)
            .map_err(|e| PdfError::Damaged(e.to_string()))?
            .set("Annots", Object::Array(kept));
    }
    save(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::{PdfDocument, rotate_page};

    /// The red and yellow parts of a page as fractions of it.
    fn coloured(pdf: &[u8], wanted: impl Fn(&[u8]) -> bool) -> [f64; 4] {
        let page = PdfDocument::open(pdf.to_vec())
            .unwrap()
            .render_page(0, 72)
            .unwrap();
        let mut found = [f64::MAX, f64::MAX, 0.0, 0.0];
        for (at, pixel) in page.rgb.as_chunks::<3>().0.iter().enumerate() {
            if wanted(pixel) {
                let x = (at as u32 % page.width) as f64;
                let y = (at as u32 / page.width) as f64;
                found = [
                    found[0].min(x),
                    found[1].min(y),
                    found[2].max(x),
                    found[3].max(y),
                ];
            }
        }
        found
    }

    #[test]
    fn notes_are_upright_and_in_place_however_the_page_is_turned() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../samples/Assignment Template/Course Default Assignment.pdf"
        );
        let blank = crate::pdf::split_pages(&std::fs::read(path).unwrap(), &[0]).unwrap();
        for turn in [0, 90, 180, 270] {
            let page = rotate_page(&blank, 0, turn).unwrap();
            let made = add_notes(
                &page,
                &[
                    Note::Line {
                        page: 0,
                        area: [400.0, 20.0, 550.0, 50.0],
                        text: "Total Score: (1) / 2".into(),
                        size: 14.0,
                        color: [0.8, 0.0, 0.0],
                    },
                    Note::Comment {
                        page: 0,
                        at: (30.0, 300.0),
                        text: "Très bien — 好".into(),
                    },
                ],
            )
            .unwrap();
            let red = coloured(&made, |p| p[0] > 180 && p[1] < 60 && p[2] < 60);
            assert!(
                red[0] >= 400.0 && red[1] >= 20.0 && red[2] <= 550.0 && red[3] <= 50.0,
                "{turn}: {red:?}"
            );
            // Wider than tall: the text is not on its side.
            assert!(
                red[2] - red[0] > 80.0 && red[3] - red[1] < 20.0,
                "{turn}: {red:?}"
            );
            let icon = coloured(&made, |p| {
                p[0] > 240 && p[1] > 200 && p[1] < 235 && p[2] < 120
            });
            assert!(
                icon[0] >= 30.0 && icon[1] >= 300.0 && icon[2] <= 50.0 && icon[3] <= 320.0,
                "{turn}: {icon:?}"
            );
        }
        assert!(matches!(
            add_notes(
                &blank,
                &[Note::Comment {
                    page: 3,
                    at: (0.0, 0.0),
                    text: String::new()
                }]
            ),
            Err(PdfError::NoPage(4))
        ));
    }
}
