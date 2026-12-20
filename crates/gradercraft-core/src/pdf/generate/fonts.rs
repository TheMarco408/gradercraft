//! The fonts of a generated assignment.
//!
//! Computer Modern (the bundled regular and bold) draws the text, Computer
//! Modern Typewriter draws code. Widths come from the font's own advances, without
//! kerning.
//!
//! Not supported yet: the Times, Helvetica and Courier families of a style.
//! `krilla` embeds every font, and no such font file is bundled.

use std::sync::Arc;

use krilla::text::Font;
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};

static REGULAR: &[u8] = include_bytes!("../../../../../assets/fonts/cmu/cmunrm.ttf");
static BOLD: &[u8] = include_bytes!("../../../../../assets/fonts/cmu/cmunbx.ttf");
static MONO: &[u8] = include_bytes!("../../../../../assets/fonts/cmu/cmuntt.otf");

/// Which face a piece of text is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    Regular,
    Bold,
    /// Fixed width, for code.
    Mono,
}

/// A font to draw with and to measure with.
#[derive(Clone)]
pub struct Face {
    pub font: Font,
    bytes: &'static [u8],
}

impl Face {
    fn load(bytes: &'static [u8]) -> Face {
        let font =
            Font::new(Arc::new(bytes.to_vec()).into(), 0).expect("a bundled font is a valid font");
        Face { font, bytes }
    }

    /// `text` with "?" for each character the font cannot draw.
    pub fn drawable(&self, text: &str) -> String {
        let Ok(font) = FontRef::new(self.bytes) else {
            return text.to_string();
        };
        let charmap = font.charmap();
        text.chars()
            .map(|c| match charmap.map(c) {
                Some(_) => c,
                None if c.is_whitespace() => c,
                None => '?',
            })
            .collect()
    }

    /// The width of `text` at `fontsize` points: the sum of its glyph advances.
    pub fn text_length(&self, text: &str, fontsize: f64) -> f64 {
        let Ok(font) = FontRef::new(self.bytes) else {
            return 0.0;
        };
        let charmap = font.charmap();
        let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        let upem = f64::from(
            font.metrics(Size::unscaled(), LocationRef::default())
                .units_per_em,
        );
        let mut total = 0.0;
        for ch in text.chars() {
            let glyph = charmap.map(ch).unwrap_or_default();
            total += f64::from(metrics.advance_width(glyph).unwrap_or(0.0));
        }
        total / upem * fontsize
    }
}

/// The faces of an assignment.
#[derive(Clone)]
pub struct Fonts {
    regular: Face,
    bold: Face,
    mono: Face,
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    pub fn new() -> Fonts {
        Fonts {
            regular: Face::load(REGULAR),
            bold: Face::load(BOLD),
            mono: Face::load(MONO),
        }
    }

    pub fn face(&self, kind: FontKind) -> &Face {
        match kind {
            FontKind::Regular => &self.regular,
            FontKind::Bold => &self.bold,
            FontKind::Mono => &self.mono,
        }
    }

    /// `measure_text_width`.
    pub fn width(&self, text: &str, fontsize: f64, bold: bool) -> f64 {
        let kind = if bold {
            FontKind::Bold
        } else {
            FontKind::Regular
        };
        self.face(kind).text_length(text, fontsize)
    }
}
