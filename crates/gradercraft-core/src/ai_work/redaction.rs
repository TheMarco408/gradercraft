//! An answer picture as a cloud service may see it: names, IDs and the
//! Name/ID fields painted out. One that cannot be cleared is not sent.
//!
//! 1. What the outline says is a Name or ID box is painted where the picture
//!    reaches into it.
//! 2. On the other pages, the same areas and their mirror image may show
//!    the cover's writing through the paper: faint marks there turn white,
//!    unless the student writes so lightly that answers are as faint.
//! 3. The picture is read on this computer, upright and upside down. Names,
//!    IDs and fields to fill in are painted.
//! 4. The painted picture is read again. Anything still found withholds it.
//!
//! The reader can miss a scrawled name; the first two steps do not depend
//! on it. The course's own picture is never changed.

use super::identities::{Wanted, field_start};
use crate::outline::RegionBox;
use crate::submissions::SourceSegment;
use gradercraft_vision::{ReadLine, Rgb, read_both_ways};

/// Not black or white: a model must not take it for ink or for a blank.
const PAINT: [u8; 3] = [170; 3];
/// The reader finds text best on a page at least this large.
const SMALLEST_PICTURE: usize = 736;
/// Extra paint around a word, as a part of its height.
const WORD_PAD: f64 = 0.25;
/// How far the Name/ID areas are grown on other pages, as a part of the
/// page's height: sheets sit a little shifted.
const SHIFT: f64 = 0.02;
/// Marks less than this darker than the paper are faint.
const FAINT: u8 = 50;
/// The cover's writing must be this much darker than its paper to show
/// through.
const DARK_WRITING: u8 = 60;

/// Left, top, right, bottom in pixels.
type Area = [f64; 4];

/// The Name and ID boxes of a paper.
#[derive(Debug, Clone, Default)]
pub struct IdentityAreas {
    /// By the page they are printed on, as the segments given with them.
    pub boxes: Vec<RegionBox>,
    /// The student wrote them darkly enough to show through the sheet.
    pub dark: bool,
}

/// Where the paper's areas fall in a picture cut from it: what to paint, and
/// where faint marks go. Pieces of a picture lie one under the other, each
/// from the left edge, all at one scale.
fn areas_in(
    picture: &Rgb,
    segments: &[SourceSegment],
    identity: &IdentityAreas,
) -> (Vec<Area>, Vec<Area>) {
    let total: f64 = segments.iter().map(|s| s.bbox_norm[3]).sum();
    let widest = segments.iter().map(|s| s.bbox_norm[2]).fold(0.0, f64::max);
    if total <= 0.0 || widest <= 0.0 {
        return (Vec::new(), Vec::new());
    }
    let (across, down) = (picture.width as f64 / widest, picture.height as f64 / total);
    let (mut paint, mut faint) = (Vec::new(), Vec::new());
    let mut top = 0.0;
    for segment in segments {
        let [x, y, width, height] = segment.bbox_norm;
        let add = |into: &mut Vec<Area>, [left, upper, right, lower]: Area| {
            let (left, right) = (left.max(x), right.min(x + width));
            let (upper, lower) = (upper.max(y), lower.min(y + height));
            if left < right && upper < lower {
                into.push([
                    (left - x) * across,
                    (top + upper - y) * down,
                    (right - x) * across,
                    (top + lower - y) * down,
                ]);
            }
        };
        for field in &identity.boxes {
            let [left, upper, w, h] = field.bbox;
            if field.page == segment.page_number {
                add(&mut paint, [left, upper, left + w, upper + h]);
            } else if identity.dark {
                let (upper, lower) = (upper - SHIFT, upper + h + SHIFT);
                add(&mut faint, [left, upper, left + w, lower]);
                add(&mut faint, [1.0 - left - w, upper, 1.0 - left, lower]);
            }
        }
        top += height;
    }
    (paint, faint)
}

fn pixels(picture: &Rgb, [left, top, right, bottom]: Area) -> [usize; 4] {
    let within = |value: f64, size: usize| value.clamp(0.0, size as f64) as usize;
    [
        within(left.floor(), picture.width),
        within(top.floor(), picture.height),
        within(right.ceil(), picture.width),
        within(bottom.ceil(), picture.height),
    ]
}

/// Change every pixel of an area.
fn each_pixel(picture: &mut Rgb, area: Area, change: impl Fn([u8; 3]) -> [u8; 3]) {
    let [left, top, right, bottom] = pixels(picture, area);
    for y in top..bottom {
        for x in left..right {
            let at = (y * picture.width + x) * 3;
            let pixel = [picture.data[at], picture.data[at + 1], picture.data[at + 2]];
            picture.data[at..at + 3].copy_from_slice(&change(pixel));
        }
    }
}

/// The shade most of a picture has: its paper.
fn paper(gray: &[u8]) -> u8 {
    let mut counts = [0usize; 256];
    for &value in gray {
        counts[value as usize] += 1;
    }
    let mut seen = 0;
    for (shade, count) in counts.iter().enumerate() {
        seen += count;
        if seen * 4 >= gray.len() * 3 {
            return shade as u8;
        }
    }
    255
}

/// Whether the writing in a picture of a Name or ID box is dark enough to
/// show through the sheet. Printed rules do not count.
pub fn written_darkly(picture: &Rgb) -> bool {
    let gray = picture.to_gray();
    let paper = paper(&gray.data);
    let rule = (gray.width / 20).max(20);
    let mut written = Vec::new();
    for row in gray.data.chunks(gray.width.max(1)) {
        for run in row.split(|&v| v >= paper.saturating_sub(15)) {
            if run.len() < rule {
                written.extend_from_slice(run);
            }
        }
    }
    if written.len() < 50 {
        return false;
    }
    written.sort_unstable();
    written[written.len() / 2] <= paper.saturating_sub(DARK_WRITING)
}

/// What in these lines says who a student is, as areas. Fields are only
/// looked for upright: print read upside down makes false ones.
fn identifying(lines: &[ReadLine], wanted: &Wanted, width: f64, fields: bool) -> Vec<Area> {
    let words: Vec<Vec<(&str, Area)>> = lines
        .iter()
        .map(|line| {
            if line.words.is_empty() {
                vec![(line.text.as_str(), line.bounds)]
            } else {
                line.words
                    .iter()
                    .map(|word| (word.text.as_str(), word.bounds))
                    .collect()
            }
        })
        .collect();
    let texts: Vec<Vec<&str>> = words
        .iter()
        .map(|line| line.iter().map(|(text, _)| *text).collect())
        .collect();
    let mut areas: Vec<Area> = wanted
        .find(&texts)
        .into_iter()
        .map(|(line, word)| {
            let [left, top, right, bottom] = words[line][word].1;
            let pad = ((bottom - top) * WORD_PAD).max(2.0);
            [left - pad, top - pad, right + pad, bottom + pad]
        })
        .collect();
    if fields {
        for line in lines {
            let Some(start) = field_start(&line.text) else {
                continue;
            };
            let characters = line.text[..start].chars().count() as f64;
            let all = line.text.chars().count().max(1) as f64;
            let [left, top, right, bottom] = line.bounds;
            let height = bottom - top;
            areas.push([
                left + (right - left) * characters / all - height * WORD_PAD,
                // Students write on the rule above a label too.
                top - height,
                width,
                bottom + height,
            ]);
        }
    }
    areas
}

/// Everything identifying in a picture, read both ways up.
fn find_identifying(picture: &Rgb, wanted: &Wanted) -> Result<Vec<Area>, String> {
    let width = picture.width as f64;
    let mut page = Rgb::filled(
        picture.width.max(SMALLEST_PICTURE),
        picture.height.max(SMALLEST_PICTURE),
        [255; 3],
    );
    page.paste(picture, 0, 0);
    let [upright, turned] = read_both_ways(&page).map_err(|e| e.to_string())?;
    let mut areas = identifying(&upright, wanted, width, true);
    let (right_end, bottom_end) = (page.width as f64, page.height as f64);
    areas.extend(identifying(&turned, wanted, width, false).into_iter().map(
        |[left, top, right, bottom]| {
            [
                right_end - right,
                bottom_end - bottom,
                right_end - left,
                bottom_end - top,
            ]
        },
    ));
    Ok(areas)
}

/// The picture to send, and whether anything was painted or whitened;
/// `None` when it may still show who the student is.
pub fn cleared(
    picture: &Rgb,
    segments: &[SourceSegment],
    identity: &IdentityAreas,
    wanted: &Wanted,
) -> Option<(Rgb, bool)> {
    let mut clear = picture.clone();
    let (paint, faint) = areas_in(picture, segments, identity);
    if !faint.is_empty() {
        let level = paper(&picture.to_gray().data).saturating_sub(FAINT);
        for area in &faint {
            each_pixel(&mut clear, *area, |pixel| {
                if pixel.iter().all(|&v| v >= level) {
                    [255; 3]
                } else {
                    pixel
                }
            });
        }
    }
    for area in &paint {
        each_pixel(&mut clear, *area, |_| PAINT);
    }
    let found = find_identifying(&clear, wanted).ok()?;
    let changed = !(paint.is_empty() && faint.is_empty() && found.is_empty());
    if !found.is_empty() {
        for area in found {
            each_pixel(&mut clear, area, |_| PAINT);
        }
        if !find_identifying(&clear, wanted).ok()?.is_empty() {
            return None;
        }
    }
    Some((clear, changed))
}

#[cfg(test)]
mod tests {
    use super::super::identities::Identity;
    use super::*;

    fn segment(page_number: i64, bbox_norm: [f64; 4]) -> SourceSegment {
        SourceSegment {
            page_number,
            bbox_norm,
        }
    }

    fn name_box(dark: bool) -> IdentityAreas {
        IdentityAreas {
            boxes: vec![RegionBox {
                page: 1,
                bbox: [0.1, 0.0, 0.3, 0.1],
            }],
            dark,
        }
    }

    fn nobody() -> Wanted {
        Wanted::new(&Identity::default(), &[])
    }

    #[test]
    fn the_name_box_is_painted_in_every_piece_it_reaches() {
        // Half the page from 0.05 down, then a piece of page 2.
        let picture = Rgb::filled(1000, 400, [255; 3]);
        let segments = [
            segment(1, [0.0, 0.05, 1.0, 0.1]),
            segment(2, [0.0, 0.0, 1.0, 0.1]),
        ];
        let (paint, faint) = areas_in(&picture, &segments, &name_box(false));
        assert!(faint.is_empty());
        assert_eq!(paint.len(), 1);
        for (got, expected) in paint[0].iter().zip([100.0, 0.0, 400.0, 100.0]) {
            assert!((got - expected).abs() < 0.01, "{paint:?}");
        }
        let (clear, changed) = cleared(&picture, &segments, &name_box(false), &nobody()).unwrap();
        assert!(changed);
        assert_eq!(&clear.data[200 * 3..200 * 3 + 3], &PAINT);
        assert_eq!(&clear.data[600 * 3..600 * 3 + 3], &[255; 3]);
    }

    #[test]
    fn show_through_is_whitened_and_ink_kept_for_dark_writers_only() {
        let mut picture = Rgb::filled(800, 200, [255; 3]);
        picture.paste(&Rgb::filled(20, 20, [225; 3]), 200, 20);
        picture.paste(&Rgb::filled(20, 20, [40; 3]), 260, 20);
        let segments = [segment(2, [0.0, 0.0, 1.0, 0.2])];
        let pixel = |picture: &Rgb, x: usize| picture.data[(30 * 800 + x) * 3];
        let (clear, changed) = cleared(&picture, &segments, &name_box(true), &nobody()).unwrap();
        assert_eq!((pixel(&clear, 210), pixel(&clear, 270)), (255, 40));
        assert!(changed);
        let (kept, changed) = cleared(&picture, &segments, &name_box(false), &nobody()).unwrap();
        assert_eq!(pixel(&kept, 210), 225);
        assert!(!changed);
    }

    #[test]
    fn light_writing_is_told_from_dark() {
        let written = |shade: u8| {
            let mut field = Rgb::filled(400, 60, [255; 3]);
            field.paste(&Rgb::filled(400, 3, [0; 3]), 0, 50);
            for x in [20, 60, 100] {
                field.paste(&Rgb::filled(6, 30, [shade; 3]), x, 10);
            }
            written_darkly(&field)
        };
        assert!(written(60));
        assert!(!written(220));
        assert!(!written_darkly(&Rgb::filled(400, 60, [255; 3])));
    }
}
