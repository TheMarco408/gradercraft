//! Pictures shown with a question: checking an uploaded file and storing it.
//!
//! An uploaded picture becomes a printable copy kept as a course asset: photos
//! are turned the right way up (EXIF orientation) and made at most 2400 px on
//! their long side, transparent pictures are put on white, pictures with few
//! colors (diagrams, screenshots) are kept as PNG and photos become JPEG, which
//! keeps assignment PDFs small. A PDF keeps its first page.
//!
//! Not supported: SVG and HEIC/HEIF, which each need a converter of their own.

use crate::assignment_pdf::TemplateError;
use crate::course::{Course, asset_url};
use crate::pdf::{self, PdfError};
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageReader};
use serde::Serialize;
use std::collections::HashSet;
use std::io::Cursor;

pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: u64 = 50_000_000;
pub const MAX_IMAGE_SIDE: u32 = 2400;
pub const JPEG_QUALITY: u8 = 88;

const RASTER_SUFFIXES: &[&str] = &[
    "png", "jpg", "jpeg", "heic", "heif", "gif", "webp", "bmp", "tif", "tiff",
];

const UNREADABLE: &str = "Can't read this file as an image. Try a PNG or JPEG.";

/// The contract's `UploadedImage`: the path the answer key refers to and the
/// address that shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UploadedImage {
    pub src: String,
    pub url: String,
}

fn invalid<T>(message: &str) -> Result<T, TemplateError> {
    Err(TemplateError::Invalid(message.to_string()))
}

/// A printable copy of `bytes` (uploaded as `filename`) and its file
/// extension: `png`, `jpg` or `pdf`.
pub fn normalize_question_image(
    bytes: &[u8],
    filename: &str,
) -> Result<(Vec<u8>, &'static str), TemplateError> {
    let suffix = filename
        .rsplit_once('.')
        .map(|(_, suffix)| suffix.to_lowercase())
        .unwrap_or_default();
    match suffix.as_str() {
        "pdf" => Ok((first_page(bytes)?, "pdf")),
        "svg" => invalid("SVG pictures are not supported yet. Export the picture as PNG or PDF."),
        "heic" | "heif" => invalid("HEIC photos are not supported yet. Export the photo as JPEG."),
        s if RASTER_SUFFIXES.contains(&s) => raster(bytes),
        _ => invalid("Choose a PNG, JPEG, HEIC, PDF or SVG image."),
    }
}

fn first_page(bytes: &[u8]) -> Result<Vec<u8>, TemplateError> {
    let unreadable = |e: PdfError| match e {
        PdfError::Encrypted => TemplateError::Invalid(
            "This PDF is password protected. Remove the password and add it again.".into(),
        ),
        _ => TemplateError::Invalid(UNREADABLE.into()),
    };
    if pdf::page_count(bytes).map_err(unreadable)? < 1 {
        return invalid("This file has no pages.");
    }
    let page = pdf::split_pages(bytes, &[0]).map_err(unreadable)?;
    let (width, height) = pdf::page_geometry(&page, 0)
        .map_err(unreadable)?
        .shown_size();
    if width < 1.0 || height < 1.0 {
        return invalid("This image is empty.");
    }
    Ok(page)
}

/// On white, as `PIL.Image.paste` with the alpha channel as the mask.
fn on_white(image: &DynamicImage) -> DynamicImage {
    let mut rgba = image.to_rgba8();
    for pixel in rgba.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            let mixed = (u32::from(*channel) * alpha + 255 * (255 - alpha) + 127) / 255;
            *channel = mixed as u8;
        }
        pixel[3] = 255;
    }
    DynamicImage::ImageRgba8(rgba).to_rgb8().into()
}

/// Diagrams and screenshots, which JPEG would blur at their edges.
fn few_colors(image: &DynamicImage) -> bool {
    let (width, height) = image.dimensions();
    let sample = if width.max(height) > 256 {
        let scale = 256.0 / f64::from(width.max(height));
        image.resize_exact(
            ((f64::from(width) * scale).round() as u32).max(1),
            ((f64::from(height) * scale).round() as u32).max(1),
            FilterType::CatmullRom,
        )
    } else {
        image.clone()
    };
    let mut colors = HashSet::new();
    for (_, _, pixel) in sample.pixels() {
        colors.insert(pixel.0);
        if colors.len() > 512 {
            return false;
        }
    }
    true
}

fn unreadable<E>(_: E) -> TemplateError {
    TemplateError::Invalid(UNREADABLE.into())
}

/// A picture as it is meant to be seen: turned the way its camera noted,
/// and on white where it is transparent.
pub(crate) fn decoded(bytes: &[u8]) -> Result<DynamicImage, TemplateError> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(unreadable)?
        .into_decoder()
        .map_err(unreadable)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return invalid("This image is too large: at most 50 megapixels.");
    }
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }

    Ok(if image.color().has_alpha() {
        on_white(&image)
    } else if matches!(image, DynamicImage::ImageLuma8(_)) {
        image
    } else {
        DynamicImage::ImageRgb8(image.to_rgb8())
    })
}

fn raster(bytes: &[u8]) -> Result<(Vec<u8>, &'static str), TemplateError> {
    let mut image = decoded(bytes)?;
    let (width, height) = image.dimensions();
    if width.max(height) > MAX_IMAGE_SIDE {
        let scale = f64::from(MAX_IMAGE_SIDE) / f64::from(width.max(height));
        image = image.resize_exact(
            ((f64::from(width) * scale).round() as u32).max(1),
            ((f64::from(height) * scale).round() as u32).max(1),
            FilterType::Lanczos3,
        );
    }

    let mut out = Cursor::new(Vec::new());
    let write = if few_colors(&image) {
        image
            .write_with_encoder(image::codecs::png::PngEncoder::new(&mut out))
            .map(|()| "png")
    } else {
        image
            .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut out,
                JPEG_QUALITY,
            ))
            .map(|()| "jpg")
    };
    let extension = write
        .map_err(|e| TemplateError::Internal(format!("The picture could not be saved: {e}")))?;
    Ok((out.into_inner(), extension))
}

/// Keep a printable copy of an uploaded picture as a course asset.
pub fn add_question_image(
    course: &Course,
    bytes: &[u8],
    filename: &str,
) -> Result<UploadedImage, TemplateError> {
    let (printable, extension) = normalize_question_image(bytes, filename)?;
    let src = crate::template::add_asset(course, &printable, extension)?;
    let url = asset_url(Some(&src)).unwrap_or_default();
    Ok(UploadedImage { src, url })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

    fn encode(image: DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn message(result: Result<(Vec<u8>, &'static str), TemplateError>) -> String {
        match result.unwrap_err() {
            TemplateError::Invalid(message) => message,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn a_diagram_stays_a_png() {
        let png = encode(
            DynamicImage::ImageRgb8(RgbImage::from_pixel(400, 200, Rgb([0, 0, 128]))),
            ImageFormat::Png,
        );
        let (bytes, extension) = normalize_question_image(&png, "graph.png").unwrap();
        assert_eq!(extension, "png");
        assert!(bytes.starts_with(b"\x89PNG"));
    }

    #[test]
    fn a_photo_becomes_a_smaller_jpeg() {
        let photo = RgbImage::from_fn(3000, 1000, |x, y| {
            Rgb([
                (x * 7 % 256) as u8,
                (y * 13 % 256) as u8,
                ((x + y) * 3 % 256) as u8,
            ])
        });
        let png = encode(DynamicImage::ImageRgb8(photo), ImageFormat::Png);
        let (bytes, extension) = normalize_question_image(&png, "photo.PNG").unwrap();
        assert_eq!(extension, "jpg");
        let read = image::load_from_memory(&bytes).unwrap();
        assert_eq!(read.dimensions(), (2400, 800));
    }

    #[test]
    fn transparent_pictures_are_put_on_white() {
        let clear = RgbaImage::from_pixel(10, 10, Rgba([255, 0, 0, 0]));
        let png = encode(DynamicImage::ImageRgba8(clear), ImageFormat::Png);
        let (bytes, extension) = normalize_question_image(&png, "a.png").unwrap();
        assert_eq!(extension, "png");
        let read = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(read.get_pixel(5, 5), &Rgb([255, 255, 255]));
    }

    #[test]
    fn what_is_not_a_picture_is_refused() {
        assert_eq!(
            message(normalize_question_image(b"hello", "notes.txt")),
            "Choose a PNG, JPEG, HEIC, PDF or SVG image."
        );
        assert_eq!(
            message(normalize_question_image(b"hello", "a.png")),
            UNREADABLE
        );
        assert_eq!(
            message(normalize_question_image(b"hello", "a.pdf")),
            UNREADABLE
        );
        assert!(message(normalize_question_image(b"<svg/>", "a.svg")).contains("SVG"));
        assert!(message(normalize_question_image(b"x", "a.heic")).contains("HEIC"));
    }

    #[test]
    fn a_pdf_keeps_its_first_page() {
        let one = crate::pdf::generate::generate_template_pdf(
            &[],
            &crate::pdf::generate::TemplateSpec::letter("T"),
        )
        .unwrap()
        .pdf;
        let two = crate::pdf::merge_pdfs(&[&one, &one]).unwrap();
        assert_eq!(crate::pdf::page_count(&two).unwrap(), 2);
        let (bytes, extension) = normalize_question_image(&two, "figure.pdf").unwrap();
        assert_eq!(extension, "pdf");
        assert_eq!(crate::pdf::page_count(&bytes).unwrap(), 1);
    }
}
