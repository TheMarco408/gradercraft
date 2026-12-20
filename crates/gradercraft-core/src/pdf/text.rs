//! The words in a PDF's own text, and where they are on the page: what the
//! renderer draws, gathered glyph by glyph.

use super::{PdfDocument, PdfError};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::kurbo::{Affine, BezPath, Point, Rect};

/// How far a font's letters reach above and below the line they stand on,
/// as fractions of its size.
const ABOVE: f64 = 0.935;
const BELOW: f64 = 0.25;
/// The smallest gaps between words and between columns, as fractions of the
/// font size.
const WORD_GAP: f64 = 0.15;
const COLUMN_GAP: f64 = 3.0;

/// A word of a page's text.
#[derive(Debug, Clone, PartialEq)]
pub struct PageWord {
    pub text: String,
    /// Left, top, right and bottom as fractions of the page as shown.
    pub bounds: [f64; 4],
    /// Words of one printed line share its number.
    pub line: usize,
}

struct Letter {
    text: String,
    left: f64,
    right: f64,
    /// Where the line it stands on is, from the top.
    base: f64,
    size: f64,
}

#[derive(Default)]
struct Letters(Vec<Letter>);

impl<'a> Device<'a> for Letters {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            let advance = match &**glyph {
                Glyph::Outline(outline) => outline.advance_width(),
                Glyph::Type3(drawn) => drawn.advance_width(),
            };
            let place = props.transform * glyph.transform();
            let start = place * Point::ORIGIN;
            let end = place * Point::new(f64::from(advance.unwrap_or(500.0)), 0.0);
            let top = place * Point::new(0.0, 1000.0);
            // Text running up or down the page is no label.
            if (end.y - start.y).abs() > (end.x - start.x).abs() {
                continue;
            }
            self.0.push(Letter {
                text,
                left: start.x.min(end.x),
                right: start.x.max(end.x),
                base: start.y,
                size: (start.y - top.y).abs(),
            });
        }
    }
}

impl PdfDocument {
    /// The words of page `index` (from 0), line by line from the top; none
    /// for a page that is only a picture.
    pub fn page_words(&self, index: usize) -> Result<Vec<PageWord>, PdfError> {
        let pages = self.pdf.pages();
        let page = pages.get(index).ok_or(PdfError::NoPage(index + 1))?;
        let (width, height) = page.render_dimensions();
        let (width, height) = (f64::from(width), f64::from(height));
        let transform: Affine = page.initial_transform(true).to_kurbo();
        let cache = InterpreterCache::new();
        let mut context = Context::new(
            transform,
            Rect::new(0.0, 0.0, width, height),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        let mut letters = Letters::default();
        interpret_page(page, &mut context, &mut letters);
        let mut words = words(letters.0);
        for word in &mut words {
            let [left, top, right, bottom] = word.bounds;
            word.bounds = [left / width, top / height, right / width, bottom / height];
        }
        Ok(words)
    }
}

fn words(mut letters: Vec<Letter>) -> Vec<PageWord> {
    letters.retain(|letter| letter.size > 0.0);
    letters.sort_by(|a, b| a.base.total_cmp(&b.base));
    // Letters that stand on about the same line; a superscript or an index
    // stands a little off it.
    let mut lines: Vec<(f64, f64, Vec<Letter>)> = Vec::new();
    for letter in letters {
        match lines.last_mut() {
            Some((base, size, line)) if letter.base - *base <= 0.4 * size.max(letter.size) => {
                if letter.size > *size {
                    (*base, *size) = (letter.base, letter.size);
                }
                line.push(letter);
            }
            _ => lines.push((letter.base, letter.size, vec![letter])),
        }
    }
    let mut words: Vec<PageWord> = Vec::new();
    let mut number = 0;
    for (base, size, mut line) in lines {
        line.sort_by(|a, b| a.left.total_cmp(&b.left));
        number += 1;
        let mut open = false;
        let mut end = f64::MIN;
        for letter in line {
            if letter.text.trim().is_empty() {
                open = false;
                continue;
            }
            let gap = letter.left - end;
            if end > f64::MIN && gap > COLUMN_GAP * size {
                number += 1;
            }
            let (top, bottom) = (base - ABOVE * size, base + BELOW * size);
            match words.last_mut() {
                Some(word) if open && gap <= WORD_GAP * size => {
                    word.text.push_str(&letter.text);
                    word.bounds[2] = word.bounds[2].max(letter.right);
                }
                _ => words.push(PageWord {
                    text: letter.text,
                    bounds: [letter.left, top, letter.right, bottom],
                    line: number,
                }),
            }
            open = true;
            end = letter.right;
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_assignments_words_are_where_they_are_printed() {
        let sample = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../samples/Assignment Template/Course Default Assignment.pdf"
        );
        let document = PdfDocument::open(std::fs::read(sample).unwrap()).unwrap();
        let words = document.page_words(1).unwrap();
        let label = words.iter().position(|word| word.text == "1.").unwrap();
        let line: Vec<&str> = words[label..label + 6]
            .iter()
            .map(|word| word.text.as_str())
            .collect();
        assert_eq!(line, ["1.", "(4", "pts)", "The", "graph", "below"]);
        assert!(
            words[label..label + 6]
                .iter()
                .all(|w| w.line == words[label].line)
        );
        // MuPDF puts "1." at 82.0 to 91.8 across and 80.9 to 94.6 down, in
        // points on a 612 x 792 page.
        let [left, top, right, bottom] = words[label].bounds;
        assert!((left * 612.0 - 82.0).abs() < 1.0 && (right * 612.0 - 91.8).abs() < 1.0);
        assert!((top * 792.0 - 80.9).abs() < 3.0 && (bottom * 792.0 - 94.6).abs() < 3.0);
    }
}
