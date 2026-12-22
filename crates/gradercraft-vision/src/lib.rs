//! GraderCraft's pixel work, in plain Rust with no C library: grey images,
//! page features ([`sift`]), matching a scanned page to a printed one
//! ([`align`]), finding what was written on it ([`overlay`]) and which
//! choice was marked ([`marks`]), the lines and boxes printed on it
//! ([`shapes`]), how much ink it has ([`ink`]) and reading its text ([`read`]).
//!
//! It is a crate of its own so debug builds can optimize it: the loops are too slow otherwise.

mod align;
mod gray;
mod ink;
mod marks;
mod mask;
mod overlay;
mod read;
mod shapes;
mod sift;

pub use align::{Alignment, MIN_INLIERS, PageFeatures, align, page_features};
pub use gray::{Gray, Rgb};
pub use ink::{PageInk, page_ink};
pub use marks::{MARKS_DPI, Marked, laid_on, laid_on_rgb, marked_choice};
pub use overlay::{Marks, OVERLAY_WIDTH, overlay, writing};
pub use read::{
    PageText, ReadError, ReadLine, ReadWord, TextBox, page_text, read_both_ways, read_text,
};
pub use shapes::{PixelBox, Shapes, shapes};
