//! GraderCraft's core: everything the command line, the server and the
//! desktop app share. Interfaces stay thin; rules live here.
//!
//! Built up one area at a time.

pub mod access;
pub mod accounts;
pub mod activity;
pub mod ai_setup;
pub mod ai_work;
pub mod answer_areas;
pub mod answer_key;
pub mod assignment_folder;
pub mod assignment_pdf;
pub mod assignments;
pub mod assistant;
pub mod blank_pages;
pub mod canvas;
pub mod choice_reading;
pub mod code_stamp;
pub mod computer;
pub mod course;
pub mod course_checks;
pub mod course_copy;
pub mod course_folder;
pub mod course_move;
pub mod course_service;
pub mod courses_folder;
pub mod crop;
pub mod encryption;
pub mod feedback_jobs;
pub mod feedback_pdf;
pub mod folder_intake;
pub mod folder_window;
pub mod formula_sheets;
pub mod health;
pub mod home;
pub mod identity;
pub mod key_file;
pub mod key_store;
pub mod next_term;
pub mod outline;
pub mod outline_edit;
pub mod owner;
pub mod page_match;
pub mod pdf;
pub mod qa;
pub mod question_images;
mod question_moves;
pub mod registry;
pub mod roster;
pub mod scan_setup;
pub mod scans;
pub mod settings;
pub mod staff;
pub mod statistics;
pub mod styles;
pub mod submissions;
pub mod template;
pub mod update_install;
pub mod updates;

/// The version of this build, shown in Help and by `gradercraft --version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
mod tool;
