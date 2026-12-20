//! A note of everything sent to an AI service, kept with the course so a
//! teacher can say what left the computer: when, where to, what kind and how
//! much. Never the content, a name or an ID.

use crate::ai_setup::{ReadyAi, Told};
use crate::course::{Course, DATABASE, make_private_file};
use crate::registry::utc_now_iso;
use serde_json::json;
use std::io::Write;
use std::sync::Mutex;

pub const FILE: &str = "ai-sent.jsonl";

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// An answer's picture, and whether anything was painted out first.
    Picture {
        painted: bool,
    },
    /// A picture that may show who the student is: not sent.
    KeptPicture,
    Answer,
    AnswersForRubric,
}

/// Add a line. Work already done is not failed over its note.
pub fn note(course: &Course, ai: &ReadyAi<'_>, kind: Kind, told: Option<&Told>) {
    static WRITING: Mutex<()> = Mutex::new(());
    if !ai.cloud() {
        return;
    }
    let (kind, painted) = match kind {
        Kind::Picture { painted } => ("answer-picture", Some(painted)),
        Kind::KeptPicture => ("answer-picture-not-sent", None),
        Kind::Answer => ("answer-text", None),
        Kind::AnswersForRubric => ("answer-texts-for-rubric", None),
    };
    let line = json!({
        "at": utc_now_iso(),
        "service": ai.name(),
        "host": ai.hostname(),
        "model": ai.model(),
        "kind": kind,
        "painted": painted,
        "input_tokens": told.and_then(|told| told.input_tokens),
        "output_tokens": told.and_then(|told| told.output_tokens),
    });
    let path = course.root().join(DATABASE).with_file_name(FILE);
    let _one_at_a_time = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let new = !path.exists();
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| writeln!(file, "{line}"));
    if written.is_ok() && new {
        let _ = make_private_file(&path);
    }
}
