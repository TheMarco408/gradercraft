//! A photo of a page made into a page. Papers are cut by where the boxes are
//! on the blank assignment, so a photo is laid on the blank page it shows:
//! that straightens it and leaves out the table around it.

use crate::crop::CROP_DPI;
use crate::page_match::{features_of, in_parallel};
use crate::pdf::{PdfDocument, PdfError};
use crate::question_images::{JPEG_QUALITY, decoded};
use gradercraft_vision::{Gray, PageFeatures, Rgb, align, laid_on, page_features};
use image::DynamicImage;
use std::io::Cursor;

/// The width of a page made from a photo that matched no blank page, in
/// points (US Letter).
const PAGE_WIDTH: f32 = 612.0;
/// The longest side kept of such a photo, in pixels.
const LONGEST_SIDE: u32 = 3000;

/// The blank assignment's pages, to lay photos on.
pub struct BlankPages {
    document: PdfDocument,
    features: Vec<PageFeatures>,
}

impl BlankPages {
    pub fn new(pdf: Vec<u8>) -> Result<Self, PdfError> {
        let document = PdfDocument::open(pdf)?;
        let pages: Vec<usize> = (0..document.page_count()).collect();
        let features = in_parallel(&pages, |&index| features_of(&document, index))
            .into_iter()
            .collect::<Result<_, _>>()?;
        Ok(Self { document, features })
    }

    /// `photo` as the page it shows, and that page's size in points; `None`
    /// when it clearly shows none of them.
    fn straightened(&self, photo: &Rgb) -> Option<(Rgb, (f32, f32))> {
        let found = page_features(&photo.to_gray());
        let matched = in_parallel(&self.features, |page| align(&found, page));
        let (index, alignment) = matched
            .into_iter()
            .enumerate()
            .filter_map(|(index, alignment)| Some((index, alignment?)))
            .max_by_key(|(_, alignment)| alignment.inliers)?;
        let (width, height) = self.document.page_pixels(index, CROP_DPI).ok()?;
        let size = self.document.page_pixels(index, 72).ok()?;
        let (width, height) = (width as usize, height as usize);
        let channels = in_parallel(&[0, 1, 2], |&channel| {
            let one = Gray {
                width: photo.width,
                height: photo.height,
                data: photo
                    .data
                    .iter()
                    .skip(channel)
                    .step_by(3)
                    .copied()
                    .collect(),
            };
            laid_on(&one, &alignment, width, height).data
        });
        let mut data = vec![255; width * height * 3];
        for (channel, values) in channels.iter().enumerate() {
            for (pixel, value) in data.iter_mut().skip(channel).step_by(3).zip(values) {
                *pixel = *value;
            }
        }
        Some((
            Rgb {
                width,
                height,
                data,
            },
            (size.0 as f32, size.1 as f32),
        ))
    }
}

/// A one-page PDF of a photo, and whether it was laid on a blank page. The
/// error says why not, for the teacher.
pub fn photo_page(bytes: &[u8], blank: Option<&BlankPages>) -> Result<(Vec<u8>, bool), String> {
    let picture = decoded(bytes).map_err(|e| e.to_string())?.into_rgb8();
    let photo = Rgb {
        width: picture.width() as usize,
        height: picture.height() as usize,
        data: picture.into_raw(),
    };
    let (page, size, straight) = match blank.and_then(|blank| blank.straightened(&photo)) {
        Some((page, size)) => (page, size, true),
        None => {
            let height = PAGE_WIDTH * photo.height as f32 / photo.width.max(1) as f32;
            (photo, (PAGE_WIDTH, height), false)
        }
    };
    let image = image::RgbImage::from_raw(page.width as u32, page.height as u32, page.data)
        .ok_or("the photo could not be read")?;
    let mut image = DynamicImage::ImageRgb8(image);
    if image.width().max(image.height()) > LONGEST_SIDE {
        image = image.resize(
            LONGEST_SIDE,
            LONGEST_SIDE,
            image::imageops::FilterType::CatmullRom,
        );
    }
    let mut jpeg = Cursor::new(Vec::new());
    image
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut jpeg,
            JPEG_QUALITY,
        ))
        .map_err(|e| e.to_string())?;
    Ok((picture_pdf(jpeg.into_inner(), size)?, straight))
}

/// A PDF whose one page is a JPEG picture.
fn picture_pdf(jpeg: Vec<u8>, (width, height): (f32, f32)) -> Result<Vec<u8>, String> {
    let unusable = || "the photo has no usable size".to_string();
    let image = krilla::image::Image::from_jpeg(jpeg.into(), true).map_err(|e| e.to_string())?;
    let settings = krilla::page::PageSettings::from_wh(width, height).ok_or_else(unusable)?;
    let size = krilla::geom::Size::from_wh(width, height).ok_or_else(unusable)?;
    let mut document = krilla::Document::new();
    let mut page = document.start_page_with(settings);
    let mut surface = page.surface();
    surface.draw_image(image, size);
    surface.finish();
    page.finish();
    document.finish().map_err(|e| format!("{e:?}"))
}

/// An iPhone's HEIC photo as a JPEG. Only macOS can read one, with its own
/// `sips`.
pub fn from_heic(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if !cfg!(target_os = "macos") {
        return Err(
            "an iPhone HEIC photo, which only a Mac can open. Ask for a JPEG or PDF".into(),
        );
    }
    let failed = |e: std::io::Error| format!("an iPhone HEIC photo that could not be opened ({e})");
    let folder = tempfile::tempdir().map_err(failed)?;
    let (from, to) = (folder.path().join("in.heic"), folder.path().join("out.jpg"));
    std::fs::write(&from, bytes).map_err(failed)?;
    let mut command = std::process::Command::new("/usr/bin/sips");
    command
        .args(["-s", "format", "jpeg", "-s", "formatOptions", "90"])
        .arg(&from)
        .arg("--out")
        .arg(&to);
    crate::tool::run(command, None, std::time::Duration::from_secs(60)).map_err(failed)?;
    std::fs::read(&to).map_err(|_| "an iPhone HEIC photo that could not be opened".into())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// Whether the picture's left half is dark, upright at 60 x 40.
    fn dark_left(picture: &[u8]) -> bool {
        let shown = decoded(picture).unwrap().into_luma8();
        assert_eq!(shown.dimensions(), (60, 40));
        shown.get_pixel(10, 20)[0] < 90 && shown.get_pixel(50, 20)[0] > 160
    }

    #[test]
    fn an_iphone_photo_is_opened_the_right_way_up() {
        let mut picture = image::RgbImage::from_pixel(60, 40, image::Rgb([240; 3]));
        for pixel in picture.enumerate_pixels_mut().filter(|(x, _, _)| *x < 30) {
            *pixel.2 = image::Rgb([20; 3]);
        }
        // Held sideways: stored turned, with a note of how to turn it back.
        let stored = DynamicImage::ImageRgb8(picture).rotate270();
        let mut jpeg = Cursor::new(Vec::new());
        stored
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let jpeg = jpeg.into_inner();
        let note = b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let jpeg = [&jpeg[..2], note, &jpeg[2..]].concat();
        assert!(dark_left(&jpeg));

        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.jpg"), folder.path().join("a.heic"));
        std::fs::write(&from, jpeg).unwrap();
        let made = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "heic"])
            .arg(&from)
            .arg("--out")
            .arg(&to)
            .output()
            .unwrap();
        let Ok(heic) = std::fs::read(&to) else {
            eprintln!("This Mac cannot write HEIC: {made:?}");
            return;
        };
        assert!(dark_left(&from_heic(&heic).unwrap()));
        assert!(from_heic(b"not a photo").is_err());
    }
}
