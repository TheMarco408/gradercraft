//! Where in an answer key a parse error is.
//!
//! The web app shows the location, so the field names are part of the API
//! contract.

use serde::{Deserialize, Serialize};

/// Where a problem is: the one-based line, the version, and the paths of the
/// question (and rubric item) in the document.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct QaErrorLocation {
    pub line: Option<usize>,
    pub version: String,
    pub question_path: Vec<usize>,
    pub rubric_path: Option<Vec<usize>>,
}

/// An answer key that cannot be read. `message` is for the teacher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct QaParseError {
    pub message: String,
    pub location: QaErrorLocation,
}

impl QaParseError {
    /// An error without a location yet.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            location: QaErrorLocation::default(),
        }
    }

    /// An error at a line.
    pub fn at_line(message: impl Into<String>, line: usize) -> Self {
        Self {
            message: message.into(),
            location: QaErrorLocation {
                line: Some(line),
                ..QaErrorLocation::default()
            },
        }
    }
}

/// A lookup in a parsed answer key that found nothing (unknown version or
/// question id). The message is for the teacher.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct QaLookupError(pub String);

/// A failure inside the parser: a plain message (`Value`), or an error that
/// already has a location (`Parse`). The kind decides what is filled in later:
/// a version label is only added to a `Parse`. [`Fail::into_error`] makes the
/// public error.
#[derive(Debug, Clone)]
pub(crate) enum Fail {
    Value(String),
    Parse(QaParseError),
}

impl Fail {
    pub(crate) fn value(message: impl Into<String>) -> Self {
        Fail::Value(message.into())
    }

    pub(crate) fn into_error(self) -> QaParseError {
        match self {
            Fail::Value(message) => QaParseError::new(message),
            Fail::Parse(error) => error,
        }
    }
}

impl From<QaParseError> for Fail {
    fn from(error: QaParseError) -> Self {
        Fail::Parse(error)
    }
}

/// A plain `ValueError` message (media, points, numeric helpers).
impl From<String> for Fail {
    fn from(message: String) -> Self {
        Fail::Value(message)
    }
}

/// Why an answer key could not be edited or have its rubric replaced. The
/// message is for the teacher.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum QaEditError {
    #[error("{0}")]
    Value(String),
    #[error(transparent)]
    Parse(#[from] QaParseError),
    #[error(transparent)]
    Lookup(#[from] QaLookupError),
}

impl From<Fail> for QaEditError {
    fn from(fail: Fail) -> Self {
        match fail {
            Fail::Value(message) => QaEditError::Value(message),
            Fail::Parse(error) => QaEditError::Parse(error),
        }
    }
}

impl QaEditError {
    pub(crate) fn value(message: impl Into<String>) -> Self {
        QaEditError::Value(message.into())
    }
}
