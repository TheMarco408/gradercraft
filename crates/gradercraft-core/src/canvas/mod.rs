//! Canvas, the learning-management system: grades go out and submissions
//! come in.
//!
//! - [`grades`]: what each paper would send, and why a paper is held back.
//! - [`gradebook`]: the way without a connection: one column of the
//!   teacher's own gradebook export, filled in.
//! - [`setup`] and [`client`]: the connection, and asking Canvas.
//! - [`send`] and [`posts`]: sending grades, and what was sent before, so
//!   nothing is sent twice.
//! - [`download`], [`photos`] and [`import`]: a submissions download becomes
//!   one paper per student.

pub mod client;
pub mod download;
pub mod gradebook;
pub mod grades;
pub mod import;
pub mod photos;
pub mod posts;
pub mod send;
pub mod setup;
