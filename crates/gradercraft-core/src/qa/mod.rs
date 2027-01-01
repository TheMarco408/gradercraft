//! The answer key (`qa.md`): reading it, and asking questions of what was read.
//!
//! | Module | What it does |
//! |--------|--------------|
//! | `model` | the answer key as data |
//! | `bullets` | front matter, version sections and the tree of bullets |
//! | `parse` | Markdown to data, with the line of every problem |
//! | `rubric` | reading, checking and replacing rubrics |
//! | `render` | data back to Markdown |
//! | `editing` | changing parts of a key without touching the rest of the text |
//! | `check` | problems and probable mistakes in a key |
//! | `queries` | finding questions, types, outcomes and points |
//! | `answers` | the answers as a form to fill in |
//! | `media` | code and images of a question |
//! | `numeric` | numeric answers and their tolerance |
//! | `points`, `points_balance` | allowed points, and reaching a target total |
//! | `scoring` | points from chosen rubric items |
//! | `question_types` | question types and the True/False words |
//! | `text_questions`, `answer_list`, `answer_import` | importing typed questions and answers |
//! | `text` | the exact text rules the modules above share |
//! | `error` | where a problem is |
//!
//! Files are loaded and saved elsewhere; this module only works on text.

pub mod answer_import;
mod answer_list;
pub mod answers;
mod bullets;
pub mod check;
pub mod editing;
pub mod error;
pub mod media;
pub mod model;
pub mod numeric;
mod parse;
pub mod points;
pub mod points_balance;
pub mod queries;
pub mod question_types;
pub mod render;
mod rubric;
pub mod scoring;
mod text;
mod text_questions;
pub use text::format_g;
pub(crate) use text::{format_g_digits, quoted, splitlines_keepends};

#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod tests;

pub use answers::{AnswerField, answer_fields};
pub use check::{KeyCheck, check_answer_key};
pub use editing::{
    DocumentEdit, QuestionEdit, QuestionEdits, QuestionOrder, SpaceEdit, VersionEdit,
    edit_qa_markdown,
};
pub use error::{QaEditError, QaErrorLocation, QaLookupError, QaParseError};
pub use media::{Place, QaCode, QaImage, QaPlacedImage};
pub use model::{
    MAX_KEY_FOOTER, NamePosition, OrderedMap, PageNumbers, QaChoice, QaDocument, QaItem,
    QaLineNote, QaLineNoteKind, QaQuestion, QaRubricFlatOption, QaRubricItem, QaSubquestion,
    SourceLine, Space,
};
pub use parse::{default_subquestion_label, parse_qa_markdown, qa_line_notes};
pub use points::{Points, format_points, normalize_points};
pub use queries::{
    find_qa_question, outcomes_by_question, possible_points_by_question, qa_question_type,
    qa_rubric_options_for_question, questions_for_version,
};
pub use render::{render_qa_markdown, render_space};
pub(crate) use rubric::validate_rubric_points;
pub use rubric::{flatten_rubric_options, replace_qa_rubric_options};
