//! How finely the picture on a scanned page was scanned: a scanner stores a
//! page as a picture, and the picture's pixels per inch of paper say how
//! sharp handwriting will be.

use super::{PdfDocument, PdfError};
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::kurbo::{BezPath, Rect};

/// Points, the unit of PDF pages, in an inch.
const POINTS_PER_INCH: f64 = 72.0;
/// A page is a scan when its pictures cover at least this share of it. A
/// typed page with a small logo has no scan resolution.
const LEAST_COVER: f64 = 0.5;

/// Gathers the pictures a page draws, without drawing them.
#[derive(Default)]
struct Pictures {
    /// The area of all pictures, in square points.
    area: f64,
    /// The largest picture's area and dots per inch.
    largest: Option<(f64, f64)>,
}

impl<'a> Device<'a> for Pictures {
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
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        // The transform takes the picture's pixels to points on the page: how
        // long one pixel is, across and down.
        let [a, b, c, d, _, _] = props.transform.as_coeffs();
        let (across, down) = (a.hypot(b), c.hypot(d));
        let area = across * f64::from(image.width()) * down * f64::from(image.height());
        if area <= 0.0 {
            return;
        }
        self.area += area;
        if self.largest.is_none_or(|(most, _)| area > most) {
            // The coarser direction decides how well writing can be read.
            self.largest = Some((area, POINTS_PER_INCH / across.max(down)));
        }
    }
}

impl PdfDocument {
    /// The dots per inch page `index` (from 0) was scanned at, or `None` when
    /// the page is not a scan.
    pub fn scan_resolution(&self, index: usize) -> Result<Option<u32>, PdfError> {
        let pages = self.pdf.pages();
        let page = pages.get(index).ok_or(PdfError::NoPage(index + 1))?;
        let (width, height) = page.render_dimensions();
        let (width, height) = (f64::from(width), f64::from(height));
        let cache = InterpreterCache::new();
        let mut context = Context::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0.0, 0.0, width, height),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        let mut pictures = Pictures::default();
        interpret_page(page, &mut context, &mut pictures);
        Ok(pictures
            .largest
            .filter(|_| pictures.area >= LEAST_COVER * width * height)
            .map(|(_, dpi)| dpi.round() as u32))
    }
}
