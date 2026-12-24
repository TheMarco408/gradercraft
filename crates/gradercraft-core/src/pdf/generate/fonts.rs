//! The fonts of a generated assignment.
//!
//! Computer Modern (the bundled regular and bold) draws the text, Computer
//! Modern Typewriter draws code. Widths come from the font's own advances, without
//! kerning.
//!
//! Computer Modern has no small raised or lowered digits beyond ¹, ² and ³, so
//! "H₂O" is drawn with an ordinary 2, smaller and lower. [`Face::pieces`] cuts
//! a text into such stretches, for measuring and drawing alike.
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

/// The size of a drawn subscript or superscript beside the text around it.
const SCRIPT_SCALE: f64 = 0.7;
/// How far below the baseline a subscript stands, as a share of the text size.
const SUBSCRIPT_DROP: f64 = 0.16;
/// How far above the baseline a superscript stands.
const SUPERSCRIPT_RISE: f64 = 0.36;

/// The ordinary character a Unicode subscript or superscript is made from, and
/// how far down it moves (up is negative), as a share of the text size.
fn script(c: char) -> Option<(char, f64)> {
    const SUBSCRIPTS: &str = "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₒₓₕₖₗₘₙₚₛₜᵢᵣᵤᵥⱼ";
    const SUBSCRIPT_BASES: &str = "0123456789+-=()aeoxhklmnpstiruvj";
    const SUPERSCRIPTS: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁱⁿ";
    const SUPERSCRIPT_BASES: &str = "0123456789+-=()in";
    let base = |scripts: &str, bases: &str| {
        let place = scripts.chars().position(|script| script == c)?;
        bases.chars().nth(place)
    };
    base(SUBSCRIPTS, SUBSCRIPT_BASES)
        .map(|c| (c, SUBSCRIPT_DROP))
        .or_else(|| base(SUPERSCRIPTS, SUPERSCRIPT_BASES).map(|c| (c, -SUPERSCRIPT_RISE)))
}

/// A stretch of text drawn at one size and height.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub text: String,
    /// Its size, as a share of the text size.
    pub scale: f64,
    /// How far below the baseline it stands, as a share of the text size.
    pub drop: f64,
}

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

    /// `text` as it is drawn: subscripts and superscripts the font lacks become
    /// small ordinary characters, moved down or up. Scripts next to each other
    /// are treated alike, so that the ² of "10²⁴" is not another size than the ⁴.
    pub fn pieces(&self, text: &str) -> Vec<Piece> {
        let plain = |text: String| Piece {
            text,
            scale: 1.0,
            drop: 0.0,
        };
        // Most text has none, and is measured often.
        if !text.chars().any(|c| script(c).is_some()) {
            return vec![plain(text.to_string())];
        }
        let Ok(font) = FontRef::new(self.bytes) else {
            return vec![plain(text.to_string())];
        };
        let charmap = font.charmap();
        let mut pieces: Vec<Piece> = Vec::new();
        let mut push = |piece: Piece| match pieces.last_mut() {
            Some(last) if (last.scale, last.drop) == (piece.scale, piece.drop) => {
                last.text.push_str(&piece.text);
            }
            _ => pieces.push(piece),
        };
        let chars: Vec<char> = text.chars().collect();
        for group in chars.chunk_by(|a, b| script(*a).is_some() == script(*b).is_some()) {
            if group
                .iter()
                .all(|c| script(*c).is_none() || charmap.map(*c).is_some())
            {
                push(plain(group.iter().collect()));
                continue;
            }
            for (base, drop) in group.iter().filter_map(|c| script(*c)) {
                push(Piece {
                    text: base.to_string(),
                    scale: SCRIPT_SCALE,
                    drop,
                });
            }
        }
        pieces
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
                None if c.is_whitespace() || script(c).is_some() => c,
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
        for piece in self.pieces(text) {
            for ch in piece.text.chars() {
                let glyph = charmap.map(ch).unwrap_or_default();
                total += f64::from(metrics.advance_width(glyph).unwrap_or(0.0)) * piece.scale;
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscripts_are_small_lowered_digits_and_as_wide_as_they_are_drawn() {
        let fonts = Fonts::new();
        for kind in [FontKind::Regular, FontKind::Bold, FontKind::Mono] {
            let face = fonts.face(kind);
            let pieces = face.pieces("C₃H₁₀ + O");
            let texts: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
            assert_eq!(texts, ["C", "3", "H", "10", " + O"], "{kind:?}");
            assert!(pieces[1].scale < 1.0 && pieces[1].drop > 0.0);
            assert_eq!((pieces[2].scale, pieces[2].drop), (1.0, 0.0));
            let drawn: f64 = pieces
                .iter()
                .map(|p| face.text_length(&p.text, 11.0 * p.scale))
                .sum();
            assert!((face.text_length("C₃H₁₀ + O", 11.0) - drawn).abs() < 1e-9);
            assert_eq!(face.drawable("H₂O"), "H₂O");
        }
    }

    #[test]
    fn superscripts_are_raised_and_drawn_alike() {
        let face = Fonts::new().face(FontKind::Regular).clone();
        let pieces = face.pieces("10²⁴");
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[1].text, "24");
        assert!(pieces[1].drop < 0.0);
        // Text without scripts stays one piece.
        assert_eq!(face.pieces("a + b").len(), 1);
    }

    #[test]
    fn every_script_character_has_its_base() {
        assert_eq!(script('₉'), Some(('9', SUBSCRIPT_DROP)));
        assert_eq!(script('ⱼ'), Some(('j', SUBSCRIPT_DROP)));
        assert_eq!(script('ᵢ'), Some(('i', SUBSCRIPT_DROP)));
        assert_eq!(script('ⁿ'), Some(('n', -SUPERSCRIPT_RISE)));
        assert_eq!(script('2'), None);
    }
}
