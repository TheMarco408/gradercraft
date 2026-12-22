//! Reading PDFs: the one place GraderCraft touches a PDF library.
//! No other module or crate uses `hayro` (or, later, `lopdf` and `krilla`)
//! directly, so a library can be swapped here alone.
//!
//! Rendering (`hayro`) is here; the structural edits (`lopdf`: split, merge,
//! crop, rotate, page geometry) are in [`edit`].

mod annotate;
mod edit;
pub mod generate;
mod images;
mod text;

pub use annotate::{Note, add_notes};
pub use edit::{
    PageGeometry, PageSource, PdfRect, crop_page, merge_pdfs, page_count, page_geometry,
    pages_and_text, rotate_page, rotate_pages, shown_sizes, split_pages, split_range,
};
pub use text::PageWord;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};

/// The most pixels one rendered page may have (300 megapixels), so a
/// malformed or huge page cannot exhaust memory.
pub const MAX_RENDER_PIXELS: u64 = 300_000_000;

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("This PDF is password protected. Remove the password, then try again.")]
    Encrypted,
    #[error("This file could not be read as a PDF.")]
    Invalid,
    #[error("This PDF has no page {0}.")]
    NoPage(usize),
    /// The page would render past [`MAX_RENDER_PIXELS`], or past the
    /// renderer's 65,535-pixel side.
    #[error(
        "page {page} would render to {width}x{height} px at {dpi} DPI, exceeding the safety limit"
    )]
    TooLarge {
        page: usize,
        width: u64,
        height: u64,
        dpi: u32,
    },
    /// Splitting needs at least one page, merging at least one PDF.
    #[error("Choose at least one page.")]
    NothingChosen,
    #[error("Rotation must be a multiple of 90 degrees, not {0}.")]
    BadRotation(i32),
    #[error("The crop rectangle is empty or lies outside the page.")]
    BadCropBox,
    /// A PDF that read but could not be edited or written back.
    #[error("This PDF could not be edited: {0}")]
    Damaged(String),
}

/// An opened PDF.
pub struct PdfDocument {
    pdf: Pdf,
}

/// A page rendered on white, as 8-bit RGB rows, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedPage {
    pub width: u32,
    pub height: u32,
    /// `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

impl RenderedPage {
    /// The page as a PNG file.
    pub fn to_png(&self) -> Result<Vec<u8>, PdfError> {
        encode_png(self.width, self.height, png::ColorType::Rgb, &self.rgb)
    }
}

/// RGBA pixels as a PNG file.
pub(crate) fn rgba_png(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, PdfError> {
    encode_png(width, height, png::ColorType::Rgba, pixels)
}

fn encode_png(
    width: u32,
    height: u32,
    color: png::ColorType,
    pixels: &[u8],
) -> Result<Vec<u8>, PdfError> {
    let damaged = |e: png::EncodingError| PdfError::Damaged(e.to_string());
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(damaged)?;
    writer.write_image_data(pixels).map_err(damaged)?;
    writer.finish().map_err(damaged)?;
    Ok(out)
}

impl PdfDocument {
    /// Open a PDF from its bytes.
    pub fn open(bytes: Vec<u8>) -> Result<Self, PdfError> {
        match Pdf::new(bytes) {
            Ok(pdf) => Ok(Self { pdf }),
            Err(LoadPdfError::Decryption(_)) => Err(PdfError::Encrypted),
            Err(LoadPdfError::Invalid) => Err(PdfError::Invalid),
        }
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// The pixel size page `index` (from 0) renders to at `dpi`: its shown
    /// size in points times `dpi / 72`, rounded up as MuPDF rounds a page
    /// rectangle (a tiny tolerance first, so 1275.0000001 stays 1275).
    pub fn page_pixels(&self, index: usize, dpi: u32) -> Result<(u64, u64), PdfError> {
        let pages = self.pdf.pages();
        let page = pages.get(index).ok_or(PdfError::NoPage(index + 1))?;
        let (width, height) = page.render_dimensions();
        let zoom = f64::from(dpi) / 72.0;
        let side = |points: f32| ((f64::from(points) * zoom - 0.001).ceil().max(1.0)) as u64;
        Ok((side(width), side(height)))
    }

    /// Render page `index` (from 0) at `dpi`, on white, honouring the
    /// page's crop box and rotation.
    pub fn render_page(&self, index: usize, dpi: u32) -> Result<RenderedPage, PdfError> {
        let (width, height) = self.page_pixels(index, dpi)?;
        if width * height > MAX_RENDER_PIXELS
            || width > u64::from(u16::MAX)
            || height > u64::from(u16::MAX)
        {
            return Err(PdfError::TooLarge {
                page: index,
                width,
                height,
                dpi,
            });
        }
        let pages = self.pdf.pages();
        let page = pages.get(index).ok_or(PdfError::NoPage(index + 1))?;
        let (w, h) = (width as u16, height as u16);
        let zoom = f64::from(dpi) / 72.0;
        let mut ctx = RenderContext::new(w, h);
        let transform = Affine::scale(zoom) * page.initial_transform(true).to_kurbo();
        let cache = RenderCache::new();
        render_into(
            page,
            &cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &mut ctx,
            transform,
        );
        ctx.flush();
        let mut pixmap = Pixmap::new(w, h);
        ctx.render_with(
            &mut pixmap,
            &mut Resources::default(),
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );
        // On an opaque white background every pixel is opaque, so the
        // premultiplied colour is the colour.
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for pixel in pixmap.data() {
            rgb.extend_from_slice(&[pixel.r, pixel.g, pixel.b]);
        }
        Ok(RenderedPage {
            width: width as u32,
            height: height as u32,
            rgb,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples")
            .join(name);
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn a_non_pdf_is_refused() {
        assert!(matches!(
            PdfDocument::open(b"not a pdf".to_vec()),
            Err(PdfError::Invalid)
        ));
    }

    #[test]
    fn sample_scan_pages_render_at_their_full_size() {
        let pdf = PdfDocument::open(sample(
            "Course Assignment Scan/Entire Course Submission Scan.pdf",
        ))
        .unwrap();
        assert_eq!(pdf.page_count(), 39);
        for index in 0..pdf.page_count() {
            assert_eq!(
                pdf.page_pixels(index, 150).unwrap(),
                (1275, 1650),
                "page {index}"
            );
        }
        // Drawing is slow in a debug build: the first, a middle and the last
        // page.
        for index in [0, 19, 38] {
            let page = pdf.render_page(index, 150).unwrap();
            // US Letter at 150 dpi; the spike's hayro size was one row short
            // (1649).
            assert_eq!((page.width, page.height), (1275, 1650), "page {index}");
            assert_eq!(page.rgb.len(), 1275 * 1650 * 3);
            // A scan is not blank: some pixels are dark.
            assert!(page.rgb.iter().any(|&v| v < 100), "page {index}");
        }
        assert!(matches!(
            pdf.render_page(39, 150),
            Err(PdfError::NoPage(40))
        ));
    }

    #[test]
    fn a_page_too_large_to_render_is_refused() {
        let pdf = PdfDocument::open(sample(
            "Course Assignment Scan/Entire Course Submission Scan.pdf",
        ))
        .unwrap();
        assert!(matches!(
            pdf.render_page(0, 20_000),
            Err(PdfError::TooLarge { .. })
        ));
    }

    const SCAN: &str = "Course Assignment Scan/Entire Course Submission Scan.pdf";

    fn reopen(bytes: Vec<u8>) -> PdfDocument {
        PdfDocument::open(bytes).expect("output reopens")
    }

    fn some_assignment_pdf() -> Vec<u8> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/Assignment Template");
        let mut found = Vec::new();
        for entry in walk(&dir) {
            if entry.extension().is_some_and(|e| e == "pdf") {
                found.push(entry);
            }
        }
        found.sort();
        std::fs::read(found.first().expect("an assignment PDF")).unwrap()
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
        out
    }

    #[test]
    fn page_count_and_geometry_come_from_bytes() {
        let scan = sample(SCAN);
        assert_eq!(page_count(&scan).unwrap(), 39);
        let g = page_geometry(&scan, 0).unwrap();
        assert_eq!(g.shown_size(), (612.0, 792.0));
        assert_eq!(g.rotation, 0);
        assert_eq!(g.crop_box, g.media_box);
        assert!(matches!(
            page_geometry(&scan, 39),
            Err(PdfError::NoPage(40))
        ));
    }

    #[test]
    fn split_keeps_chosen_pages_in_order_and_reopens() {
        let scan = sample(SCAN);
        let part = split_pages(&scan, &[5, 2, 2, 38]).unwrap();
        let doc = reopen(part.clone());
        assert_eq!(doc.page_count(), 4);
        assert_eq!(doc.page_pixels(3, 150).unwrap(), (1275, 1650));
        // Only the kept pages' images remain, so the file shrinks a lot.
        assert!(
            part.len() < scan.len() / 4,
            "{} vs {}",
            part.len(),
            scan.len()
        );
        assert!(doc.render_page(0, 72).unwrap().rgb.iter().any(|&v| v < 100));
        let range = split_range(&scan, 10..15).unwrap();
        assert_eq!(reopen(range).page_count(), 5);
    }

    #[test]
    fn split_then_merge_round_trips_the_page_count() {
        let scan = sample(SCAN);
        let a = split_range(&scan, 0..13).unwrap();
        let b = split_range(&scan, 13..26).unwrap();
        let c = split_range(&scan, 26..39).unwrap();
        let merged = merge_pdfs(&[&a, &b, &c]).unwrap();
        assert_eq!(page_count(&merged).unwrap(), 39);
        let doc = reopen(merged);
        assert_eq!(doc.page_count(), 39);
        for i in [0, 13, 38] {
            assert_eq!(doc.page_pixels(i, 150).unwrap(), (1275, 1650));
        }
        let page = doc.render_page(38, 72).unwrap();
        let original = reopen(scan).render_page(38, 72).unwrap();
        assert_eq!(
            page, original,
            "last page draws the same after the round trip"
        );
    }

    #[test]
    fn merge_mixes_pdfs_of_different_origin() {
        let scan = sample(SCAN);
        let assignment = some_assignment_pdf();
        let n = page_count(&assignment).unwrap();
        let merged = merge_pdfs(&[&assignment, &scan, &assignment]).unwrap();
        let doc = reopen(merged);
        assert_eq!(doc.page_count(), n + 39 + n);
        assert_eq!(
            doc.page_pixels(n, 150).unwrap(),
            (1275, 1650),
            "scan page follows the assignment"
        );
        assert_eq!(
            doc.page_pixels(0, 100).unwrap(),
            reopen(assignment.clone()).page_pixels(0, 100).unwrap()
        );
        assert_eq!(
            doc.render_page(n + 39, 50).unwrap(),
            reopen(assignment).render_page(0, 50).unwrap()
        );
    }

    #[test]
    fn crop_changes_the_rendered_size() {
        let scan = sample(SCAN);
        let rect = PdfRect {
            left: 100.0,
            bottom: 200.0,
            right: 450.0,
            top: 600.0,
        };
        let cropped = crop_page(&scan, 0, rect).unwrap();
        let g = page_geometry(&cropped, 0).unwrap();
        assert_eq!(g.shown_size(), (350.0, 400.0));
        assert_eq!(g.media_box.width(), 612.0);
        let doc = reopen(cropped.clone());
        assert_eq!(doc.page_pixels(0, 150).unwrap(), (730, 834));
        let page = doc.render_page(0, 150).unwrap();
        assert_eq!((page.width, page.height), (730, 834));
        // Other pages are untouched.
        assert_eq!(doc.page_pixels(1, 150).unwrap(), (1275, 1650));
        // A crop is cut to the page; one outside it is refused.
        let wide = PdfRect {
            left: -50.0,
            bottom: 0.0,
            right: 700.0,
            top: 100.0,
        };
        let g = page_geometry(&crop_page(&scan, 0, wide).unwrap(), 0).unwrap();
        assert_eq!(g.shown_size(), (612.0, 100.0));
        for bad in [
            PdfRect {
                left: 700.0,
                bottom: 0.0,
                right: 800.0,
                top: 100.0,
            },
            PdfRect {
                left: 10.0,
                bottom: 10.0,
                right: 10.0,
                top: 100.0,
            },
        ] {
            assert!(matches!(
                crop_page(&scan, 0, bad),
                Err(PdfError::BadCropBox)
            ));
        }
        assert!(matches!(
            crop_page(&scan, 99, rect),
            Err(PdfError::NoPage(100))
        ));
    }

    #[test]
    fn rotate_swaps_width_and_height_and_adds_up() {
        let scan = sample(SCAN);
        let turned = rotate_page(&scan, 3, 90).unwrap();
        let doc = reopen(turned.clone());
        assert_eq!(doc.page_pixels(3, 150).unwrap(), (1650, 1275));
        assert_eq!(doc.page_pixels(2, 150).unwrap(), (1275, 1650));
        let page = doc.render_page(3, 72).unwrap();
        assert_eq!((page.width, page.height), (792, 612));
        let g = page_geometry(&turned, 3).unwrap();
        assert_eq!((g.rotation, g.shown_size()), (90, (792.0, 612.0)));
        // Adds to the existing rotation, normalised.
        let again = rotate_page(&turned, 3, 270).unwrap();
        assert_eq!(page_geometry(&again, 3).unwrap().rotation, 0);
        let back = rotate_page(&turned, 3, -180).unwrap();
        assert_eq!(page_geometry(&back, 3).unwrap().rotation, 270);
        let two = rotate_pages(&scan, &[(0, 90), (0, 90), (1, 180)]).unwrap();
        assert_eq!(page_geometry(&two, 0).unwrap().rotation, 180);
        assert_eq!(page_geometry(&two, 1).unwrap().rotation, 180);
        // Rotation survives a split.
        let part = split_pages(&turned, &[3]).unwrap();
        assert_eq!(reopen(part).page_pixels(0, 150).unwrap(), (1650, 1275));
    }

    #[test]
    fn bad_input_is_refused_with_plain_messages() {
        let scan = sample(SCAN);
        let junk: &[u8] = b"not a pdf";
        assert!(matches!(page_count(junk), Err(PdfError::Invalid)));
        assert!(matches!(split_pages(junk, &[0]), Err(PdfError::Invalid)));
        assert!(matches!(merge_pdfs(&[&scan, junk]), Err(PdfError::Invalid)));
        assert!(matches!(merge_pdfs(&[]), Err(PdfError::NothingChosen)));
        assert!(matches!(
            split_pages(&scan, &[]),
            Err(PdfError::NothingChosen)
        ));
        assert!(matches!(
            split_pages(&scan, &[0, 39]),
            Err(PdfError::NoPage(40))
        ));
        assert!(matches!(
            split_range(&scan, 5..5),
            Err(PdfError::NothingChosen)
        ));
        assert!(matches!(
            rotate_page(&scan, 0, 45),
            Err(PdfError::BadRotation(45))
        ));
        assert!(matches!(
            rotate_page(&scan, 39, 90),
            Err(PdfError::NoPage(40))
        ));
        assert_eq!(
            PdfError::BadRotation(45).to_string(),
            "Rotation must be a multiple of 90 degrees, not 45."
        );
    }
}
