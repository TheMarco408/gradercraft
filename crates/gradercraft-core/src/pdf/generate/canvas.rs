//! What is drawn on a page, and drawing it with `krilla`.
//!
//! The generator first lays every page out as a list of [`Op`]s (this module's
//! plain data), then [`render_pdf`] writes them. Layout never touches the PDF
//! library, so placement rules are testable on the ops.

use std::sync::Arc;

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Size, Transform};
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::pdf::{Pdf, PdfDocument};
use krilla::text::TextDirection;

use super::constants::Color;
use super::fonts::{FontKind, Fonts};
use super::rich_text::FAUX_ITALIC_SLANT;

/// A rectangle in PDF points, from the top-left corner of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        Rect { x0, y0, x1, y1 }
    }

    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    /// The same rectangle `dy` points lower.
    pub fn moved_down(&self, dy: f64) -> Rect {
        Rect::new(self.x0, self.y0 + dy, self.x1, self.y1 + dy)
    }
}

/// A picture to draw: a PNG or JPEG file, or one page of a PDF (from 0).
#[derive(Clone)]
pub enum Picture {
    Raster(Image),
    PdfPage(PdfDocument, usize),
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Picture::Raster(_) => f.write_str("Picture::Raster"),
            Picture::PdfPage(..) => f.write_str("Picture::PdfPage"),
        }
    }
}

impl Picture {
    /// Open an image from its file's bytes; the error is a message for the
    /// teacher. `name` is the file name, for the message and the kind.
    pub fn load(name: &str, bytes: Vec<u8>) -> Result<(Picture, f64), String> {
        let unreadable = || format!("Can't read the image {name}.");
        let lower = name.to_lowercase();
        if lower.ends_with(".pdf") {
            let pdf = Pdf::new(Arc::new(bytes)).map_err(|_| unreadable())?;
            let (w, h) = {
                let page = pdf.pages().first().ok_or_else(unreadable)?;
                page.render_dimensions()
            };
            if w <= 0.0 || h <= 0.0 {
                return Err(format!("The image {name} is empty."));
            }
            let aspect = f64::from(h) / f64::from(w);
            return Ok((Picture::PdfPage(PdfDocument::new(Arc::new(pdf)), 0), aspect));
        }
        let data: krilla::Data = Arc::new(bytes.clone()).into();
        let image = if lower.ends_with(".png") {
            Image::from_png(data, true)
        } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            Image::from_jpeg(data, true)
        } else {
            // A file named wrongly: sniff the content.
            if bytes.starts_with(b"\x89PNG") {
                Image::from_png(data, true)
            } else {
                Image::from_jpeg(data, true)
            }
        }
        .map_err(|_| unreadable())?;
        let (w, h) = image.size();
        if w == 0 || h == 0 {
            return Err(format!("The image {name} is empty."));
        }
        Ok((Picture::Raster(image), f64::from(h) / f64::from(w)))
    }
}

/// One thing drawn on a page. `y` of text is its baseline.
#[derive(Debug, Clone)]
pub enum Op {
    Text {
        x: f64,
        y: f64,
        text: String,
        size: f64,
        font: FontKind,
        color: Color,
        /// Drawn slanted, for italic (no italic font is bundled).
        slant: bool,
    },
    Line {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        color: Color,
        width: f64,
    },
    Rect {
        rect: Rect,
        fill: Option<Color>,
        stroke: Option<(Color, f64)>,
    },
    Image {
        rect: Rect,
        picture: Picture,
    },
    /// A picture of which only `clip` shows: a style's own header, a page of
    /// the teacher's blank assignment cut to the header area.
    ClippedImage {
        rect: Rect,
        clip: Rect,
        picture: Picture,
    },
}

/// A page: its ops in drawing order.
#[derive(Debug, Clone, Default)]
pub struct PageOps {
    pub ops: Vec<Op>,
}

impl PageOps {
    pub fn text(&mut self, x: f64, y: f64, text: &str, size: f64, font: FontKind, color: Color) {
        self.ops.push(Op::Text {
            x,
            y,
            text: text.to_string(),
            size,
            font,
            color,
            slant: false,
        });
    }

    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, color: Color, width: f64) {
        self.ops.push(Op::Line {
            x0,
            y0,
            x1,
            y1,
            color,
            width,
        });
    }

    pub fn rect(&mut self, rect: Rect, fill: Option<Color>, stroke: Option<(Color, f64)>) {
        self.ops.push(Op::Rect { rect, fill, stroke });
    }

    /// The highest and lowest point anything on the page reaches; `None` for
    /// an empty page. Text is taken from the top of its letters to a little
    /// below its baseline.
    pub fn vertical_bounds(&self) -> Option<(f64, f64)> {
        self.ops
            .iter()
            .map(|op| match op {
                Op::Text { y, size, .. } => (y - size, y + size * 0.25),
                Op::Line { y0, y1, .. } => (y0.min(*y1), y0.max(*y1)),
                Op::Rect { rect, .. } | Op::Image { rect, .. } => (rect.y0, rect.y1),
                Op::ClippedImage { clip, .. } => (clip.y0, clip.y1),
            })
            .reduce(|(top, bottom), (y0, y1)| (top.min(y0), bottom.max(y1)))
    }

    /// Move everything on the page `dy` points down.
    pub fn move_down(&mut self, dy: f64) {
        for op in &mut self.ops {
            match op {
                Op::Text { y, .. } => *y += dy,
                Op::Line { y0, y1, .. } => {
                    *y0 += dy;
                    *y1 += dy;
                }
                Op::Rect { rect, .. } | Op::Image { rect, .. } => *rect = rect.moved_down(dy),
                Op::ClippedImage { rect, clip, .. } => {
                    *rect = rect.moved_down(dy);
                    *clip = clip.moved_down(dy);
                }
            }
        }
    }

    /// Every text op's string, in order: what a reader of the page would read.
    pub fn texts(&self) -> Vec<&str> {
        self.ops
            .iter()
            .filter_map(|op| match op {
                Op::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
}

fn paint(color: Color) -> krilla::paint::Paint {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    rgb::Color::new(byte(color.0), byte(color.1), byte(color.2)).into()
}

fn fill(color: Color) -> Fill {
    Fill {
        paint: paint(color),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    }
}

fn stroke(color: Color, width: f64) -> Stroke {
    Stroke {
        paint: paint(color),
        width: width as f32,
        ..Default::default()
    }
}

/// Write `pages` (each `width` by `height` points) as a PDF.
pub fn render_pdf(
    pages: &[PageOps],
    width: f64,
    height: f64,
    fonts: &Fonts,
) -> Result<Vec<u8>, String> {
    let mut document = Document::new();
    for ops in pages {
        let settings = PageSettings::from_wh(width as f32, height as f32)
            .ok_or("The page size is not usable.")?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        for op in &ops.ops {
            match op {
                Op::Text {
                    x,
                    y,
                    text,
                    size,
                    font,
                    color,
                    slant,
                } => {
                    if text.is_empty() {
                        continue;
                    }
                    surface.set_fill(Some(fill(*color)));
                    surface.set_stroke(None);
                    if *slant {
                        // x moves right by the slant times the height above the baseline.
                        let k = FAUX_ITALIC_SLANT as f32;
                        surface.push_transform(&Transform::from_row(
                            1.0,
                            0.0,
                            -k,
                            1.0,
                            k * *y as f32,
                            0.0,
                        ));
                    }
                    let face = fonts.face(*font);
                    let mut from = *x;
                    // More than one piece only with subscripts or superscripts.
                    for piece in face.pieces(text) {
                        let piece_size = size * piece.scale;
                        surface.draw_text(
                            Point::from_xy(from as f32, (y + size * piece.drop) as f32),
                            face.font.clone(),
                            piece_size as f32,
                            &piece.text,
                            false,
                            TextDirection::Auto,
                        );
                        from += face.text_length(&piece.text, piece_size);
                    }
                    if *slant {
                        surface.pop();
                    }
                }
                Op::Line {
                    x0,
                    y0,
                    x1,
                    y1,
                    color,
                    width,
                } => {
                    let mut builder = PathBuilder::new();
                    builder.move_to(*x0 as f32, *y0 as f32);
                    builder.line_to(*x1 as f32, *y1 as f32);
                    if let Some(path) = builder.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(stroke(*color, *width)));
                        surface.draw_path(&path);
                    }
                }
                Op::Rect {
                    rect,
                    fill: fill_color,
                    stroke: stroke_style,
                } => {
                    let Some(r) = krilla::geom::Rect::from_ltrb(
                        rect.x0 as f32,
                        rect.y0 as f32,
                        rect.x1 as f32,
                        rect.y1 as f32,
                    ) else {
                        continue;
                    };
                    let mut builder = PathBuilder::new();
                    builder.push_rect(r);
                    if let Some(path) = builder.finish() {
                        surface.set_fill(fill_color.map(fill));
                        surface.set_stroke(stroke_style.map(|(c, w)| stroke(c, w)));
                        surface.draw_path(&path);
                    }
                }
                Op::ClippedImage {
                    rect,
                    clip,
                    picture,
                } => {
                    let Some(size) = Size::from_wh(rect.width() as f32, rect.height() as f32)
                    else {
                        continue;
                    };
                    let Some(area) = krilla::geom::Rect::from_ltrb(
                        clip.x0 as f32,
                        clip.y0 as f32,
                        clip.x1 as f32,
                        clip.y1 as f32,
                    ) else {
                        continue;
                    };
                    let mut builder = PathBuilder::new();
                    builder.push_rect(area);
                    let Some(path) = builder.finish() else {
                        continue;
                    };
                    surface.push_clip_path(&path, &FillRule::NonZero);
                    surface
                        .push_transform(&Transform::from_translate(rect.x0 as f32, rect.y0 as f32));
                    match picture {
                        Picture::Raster(image) => surface.draw_image(image.clone(), size),
                        Picture::PdfPage(pdf, index) => surface.draw_pdf_page(pdf, size, *index),
                    }
                    surface.pop();
                    surface.pop();
                }
                Op::Image { rect, picture } => {
                    let Some(size) = Size::from_wh(rect.width() as f32, rect.height() as f32)
                    else {
                        continue;
                    };
                    surface
                        .push_transform(&Transform::from_translate(rect.x0 as f32, rect.y0 as f32));
                    match picture {
                        Picture::Raster(image) => surface.draw_image(image.clone(), size),
                        Picture::PdfPage(pdf, index) => surface.draw_pdf_page(pdf, size, *index),
                    }
                    surface.pop();
                }
            }
        }
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map_err(|e| format!("Could not write the PDF: {e:?}"))
}
