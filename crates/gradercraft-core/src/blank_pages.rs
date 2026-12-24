//! The blank assignment's pages, to lay a student's page on.
//!
//! Answers are cut from a paper by where the boxes are on the blank
//! assignment, as shares of the page. A page that a phone scanning app
//! tilted, shifted or shrank has its answers somewhere else, so such a page
//! is first laid on the blank page it shows: found by matching features of
//! both (see [`gradercraft_vision::align`]), then redrawn so every point sits
//! where it is on the blank page. Both a Canvas photo import and cutting a
//! scanned paper do this.

use crate::crop::CROP_DPI;
use crate::page_match::{MATCH_DPI, features_of, in_parallel};
use crate::pdf::{PdfDocument, PdfError};
use gradercraft_vision::{Alignment, PageFeatures, Rgb, align, laid_on_rgb, page_features};

/// A page lying further off its blank page than this share of its width or
/// height, at a corner or the centre, is straightened before it is cut.
/// About 1.3 mm on a Letter page, or a turn of about 0.6 degrees: well above
/// how exactly two pages can be matched (about 0.1%), and below the margin
/// that keeps writing inside its box. Closer pages are cut as they are, since
/// redrawing a page takes time and softens it a little.
const STRAIGHT_ENOUGH: f64 = 0.006;

/// A blank page that matches itself in this many places is well above the 25 a
/// scan of it needs to be recognised. A normal printed page has 200 or more.
const PLENTY_OF_PRINT: i64 = 100;

/// The blank assignment's pages, ready to lay pages on.
pub struct BlankPages {
    document: PdfDocument,
    features: Vec<PageFeatures>,
}

impl BlankPages {
    /// Read the blank assignment's PDF and the features of each of its pages.
    /// Fails when the PDF cannot be opened or drawn.
    pub fn new(pdf: Vec<u8>) -> Result<Self, PdfError> {
        let document = PdfDocument::open(pdf)?;
        let pages: Vec<usize> = (0..document.page_count()).collect();
        let features = in_parallel(&pages, |&index| features_of(&document, index))
            .into_iter()
            .collect::<Result<_, _>>()?;
        Ok(Self { document, features })
    }

    /// Whether a page of this assignment has enough print to be recognised on
    /// a scan. When none has (an almost empty answer sheet), a scan that
    /// matches nothing says nothing about what the student wrote on.
    pub(crate) fn recognisable(&self) -> bool {
        in_parallel(&self.features, |page| {
            align(page, page).is_some_and(|same| same.inliers as i64 >= PLENTY_OF_PRINT)
        })
        .contains(&true)
    }

    /// `photo` redrawn as the blank page it best matches, and that page's
    /// size in points; `None` when it clearly shows none of them.
    pub(crate) fn photo_as_page(&self, photo: &Rgb) -> Option<(Rgb, (f32, f32))> {
        let found = page_features(&photo.to_gray());
        let matched = in_parallel(&self.features, |page| align(&found, page));
        let (index, alignment) = matched
            .into_iter()
            .enumerate()
            .filter_map(|(index, alignment)| Some((index, alignment?)))
            .max_by_key(|(_, alignment)| alignment.inliers)?;
        let image = self.laid_on(photo, &alignment, index)?;
        let size = self.document.page_pixels(index, 72).ok()?;
        Some((image, (size.0 as f32, size.1 as f32)))
    }

    /// A page of a paper, drawn at [`CROP_DPI`], laid on blank page `printed`
    /// (from 1) when it clearly is that page and lies clearly off it: the
    /// page as if it had been scanned exactly square, the blank page's size.
    /// `None` means cut it as it is: it lies straight, or it does not match
    /// that page well enough to move it.
    pub(crate) fn straightened(&self, page: &Rgb, printed: usize) -> Option<Rgb> {
        let reference = self.features.get(printed.checked_sub(1)?)?;
        // Features are found at the size the blank pages were drawn at, which
        // is quicker than at the cutting size and matches as well.
        let gray = page.to_gray();
        let scale = f64::from(MATCH_DPI) / f64::from(CROP_DPI);
        let smaller = gray.shrink(
            ((gray.width as f64 * scale).round() as usize).max(1),
            ((gray.height as f64 * scale).round() as usize).max(1),
        );
        let alignment = align(&page_features(&smaller), reference)?;
        if alignment.offset() <= STRAIGHT_ENOUGH {
            return None;
        }
        self.laid_on(page, &alignment, printed - 1)
    }

    /// `picture` laid on blank page `index` (from 0), the size that page
    /// draws at [`CROP_DPI`].
    fn laid_on(&self, picture: &Rgb, alignment: &Alignment, index: usize) -> Option<Rgb> {
        let (width, height) = self.document.page_pixels(index, CROP_DPI).ok()?;
        Some(laid_on_rgb(
            picture,
            alignment,
            width as usize,
            height as usize,
        ))
    }
}
