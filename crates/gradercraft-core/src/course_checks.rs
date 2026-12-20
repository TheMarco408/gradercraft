//! Course-wide settings: the checks a course remembers about answer areas
//! and splits, and its point defaults for new questions.
//!
//! Both live in the course database's `settings` table, one row per field:
//! a choice as bare text, a number as JSON. A missing or unusable stored
//! value is the field's default; unusable point defaults reset all three.

use crate::course::{Course, CourseError};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

pub const ANSWER_AREAS: &[&str] = &["ask", "find", "draw"];
pub const CHECK_ANSWER_AREAS: &[&str] = &["ask", "always", "skip_when_clean"];
pub const CHECK_SPLITS: &[&str] = &["always", "skip_when_clean"];

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// A value that cannot be saved; the message is for the teacher (422).
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Course(#[from] CourseError),
}

impl From<rusqlite::Error> for SettingsError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(CourseError::Database(e))
    }
}

/// The course's remembered choices about finding and checking answer areas
/// and splits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CourseChecks {
    pub answer_areas: String,
    pub check_answer_areas: String,
    pub check_splits: String,
}

impl Default for CourseChecks {
    fn default() -> Self {
        Self {
            answer_areas: "ask".into(),
            check_answer_areas: "ask".into(),
            check_splits: "always".into(),
        }
    }
}

/// The fields to change; `None` leaves a field as it is.
#[derive(Debug, Clone, Default)]
pub struct ChecksUpdate {
    pub answer_areas: Option<String>,
    pub check_answer_areas: Option<String>,
    pub check_splits: Option<String>,
}

/// The course's point defaults for new questions, and its usual total.
///
/// New questions start at `default_points` with the standard rubric, whose
/// partial credit takes `partial_fraction` of the points off. `target_total`,
/// when set, is what the assignment editor offers to balance the points to.
#[derive(Debug, Clone, PartialEq)]
pub struct CoursePoints {
    pub default_points: f64,
    pub partial_fraction: f64,
    pub target_total: Option<f64>,
}

impl Default for CoursePoints {
    fn default() -> Self {
        Self {
            default_points: 10.0,
            partial_fraction: 0.5,
            target_total: None,
        }
    }
}

/// Points as JSON: `10`, not `10.0`; `2.5` kept.
fn points_json(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

impl Serialize for CoursePoints {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut out = serializer.serialize_struct("CoursePoints", 3)?;
        out.serialize_field("default_points", &points_json(self.default_points))?;
        out.serialize_field("partial_fraction", &self.partial_fraction)?;
        out.serialize_field("target_total", &self.target_total.map(points_json))?;
        out.end()
    }
}

/// The fields to change. The outer `None` leaves a field as it is; the inner
/// `None` is `null`, which only `target_total` accepts (it goes back to
/// "no usual total").
#[derive(Debug, Clone, Default)]
pub struct PointsUpdate {
    pub default_points: Option<Option<f64>>,
    pub partial_fraction: Option<Option<f64>>,
    pub target_total: Option<Option<f64>>,
}

/// Points are whole or half points.
fn is_whole_or_half(value: f64) -> bool {
    if !value.is_finite() || value < 0.0 {
        return false;
    }
    let halves = value / 0.5;
    (halves - halves.round()).abs() <= 1e-9
}

fn check_default_points(value: f64) -> Result<(), SettingsError> {
    if value <= 0.0 || !is_whole_or_half(value) {
        return Err(SettingsError::Invalid(
            "Default points must be more than zero, in whole or half points.".into(),
        ));
    }
    Ok(())
}

fn check_partial_fraction(value: f64) -> Result<(), SettingsError> {
    if !(0.0 < value && value < 1.0) {
        return Err(SettingsError::Invalid(
            "Partial credit must take off more than none and less than all of the points.".into(),
        ));
    }
    Ok(())
}

fn check_target_total(value: f64) -> Result<(), SettingsError> {
    if value <= 0.0 || !is_whole_or_half(value) {
        return Err(SettingsError::Invalid(
            "The usual total must be more than zero, in whole or half points.".into(),
        ));
    }
    Ok(())
}

impl CoursePoints {
    /// The first thing wrong with these values, in field order.
    pub fn check(&self) -> Result<(), SettingsError> {
        check_default_points(self.default_points)?;
        check_partial_fraction(self.partial_fraction)?;
        if let Some(total) = self.target_total {
            check_target_total(total)?;
        }
        Ok(())
    }
}

fn stored(db: &Connection) -> Result<HashMap<String, String>, rusqlite::Error> {
    db.prepare("SELECT key, value FROM settings")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// A stored choice: bare text, or (as the first version of this table
/// stored it) a JSON string. Anything not offered is unusable.
fn stored_choice(rows: &HashMap<String, String>, key: &str, allowed: &[&str]) -> Option<String> {
    let text = rows.get(key)?;
    if let Ok(Value::String(inner)) = serde_json::from_str::<Value>(text)
        && allowed.contains(&inner.as_str())
    {
        return Some(inner);
    }
    allowed.contains(&text.as_str()).then(|| text.clone())
}

/// A stored number: JSON, or text that reads as one.
fn stored_number(rows: &HashMap<String, String>, key: &str) -> Option<f64> {
    let text = rows.get(key)?;
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Number(n)) => n.as_f64(),
        _ => text.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
    }
}

fn read_checks(db: &Connection) -> Result<CourseChecks, rusqlite::Error> {
    let rows = stored(db)?;
    let mut checks = CourseChecks::default();
    if let Some(v) = stored_choice(&rows, "answer_areas", ANSWER_AREAS) {
        checks.answer_areas = v;
    }
    if let Some(v) = stored_choice(&rows, "check_answer_areas", CHECK_ANSWER_AREAS) {
        checks.check_answer_areas = v;
    }
    if let Some(v) = stored_choice(&rows, "check_splits", CHECK_SPLITS) {
        checks.check_splits = v;
    }
    Ok(checks)
}

fn read_points(db: &Connection) -> Result<CoursePoints, rusqlite::Error> {
    let rows = stored(db)?;
    let defaults = CoursePoints::default();
    let points = CoursePoints {
        default_points: stored_number(&rows, "default_points").unwrap_or(defaults.default_points),
        partial_fraction: stored_number(&rows, "partial_fraction")
            .unwrap_or(defaults.partial_fraction),
        target_total: stored_number(&rows, "target_total"),
    };
    // One unusable value resets all three: they only make sense together.
    Ok(if points.check().is_ok() {
        points
    } else {
        defaults
    })
}

fn put(db: &Connection, key: &str, value: &str) -> Result<(), rusqlite::Error> {
    db.execute(
        "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value=excluded.value",
        [key, value],
    )?;
    Ok(())
}

/// The choices as a validation message lists them: `'a', 'b' or 'c'`.
pub fn choices_text(allowed: &[&str]) -> String {
    let quoted: Vec<String> = allowed.iter().map(|a| format!("'{a}'")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// The course's remembered choices; a missing or unknown value is the default.
pub fn checks(course: &Course) -> Result<CourseChecks, SettingsError> {
    Ok(course.read(|db| Ok(read_checks(db)?))?)
}

/// Change the named choices; a value that is not offered is refused and
/// nothing changes.
pub fn set_checks(course: &Course, update: &ChecksUpdate) -> Result<CourseChecks, SettingsError> {
    let fields: [(&str, &Option<String>, &[&str]); 3] = [
        ("answer_areas", &update.answer_areas, ANSWER_AREAS),
        (
            "check_answer_areas",
            &update.check_answer_areas,
            CHECK_ANSWER_AREAS,
        ),
        ("check_splits", &update.check_splits, CHECK_SPLITS),
    ];
    for (_, value, allowed) in fields {
        if let Some(value) = value
            && !allowed.contains(&value.as_str())
        {
            return Err(SettingsError::Invalid(format!(
                "Input should be {}",
                choices_text(allowed)
            )));
        }
    }
    Ok(course.write(|db| {
        for (name, value, _) in fields {
            if let Some(value) = value {
                put(db, name, value)?;
            }
        }
        Ok(read_checks(db)?)
    })?)
}

/// The course's point defaults.
pub fn points(course: &Course) -> Result<CoursePoints, SettingsError> {
    Ok(course.read(|db| Ok(read_points(db)?))?)
}

/// Change the named point defaults; `target_total: Some(None)` clears the
/// usual total. A value that cannot be saved is refused with a message for
/// the teacher, and nothing changes.
pub fn set_points(course: &Course, update: &PointsUpdate) -> Result<CoursePoints, SettingsError> {
    if matches!(update.default_points, Some(None)) || matches!(update.partial_fraction, Some(None))
    {
        return Err(SettingsError::Invalid(
            "Default points and partial credit cannot be cleared.".into(),
        ));
    }
    course.write(|db| {
        let mut points = read_points(db)?;
        if let Some(Some(v)) = update.default_points {
            points.default_points = v;
        }
        if let Some(Some(v)) = update.partial_fraction {
            points.partial_fraction = v;
        }
        if let Some(total) = update.target_total {
            points.target_total = total;
        }
        if let Err(e) = points.check() {
            return Ok(Err(e));
        }
        if update.default_points.is_some() {
            put(
                db,
                "default_points",
                &points_json(points.default_points).to_string(),
            )?;
        }
        if update.partial_fraction.is_some() {
            put(db, "partial_fraction", &points.partial_fraction.to_string())?;
        }
        if update.target_total.is_some() {
            match points.target_total {
                Some(total) => put(db, "target_total", &points_json(total).to_string())?,
                None => {
                    db.execute("DELETE FROM settings WHERE key = 'target_total'", [])?;
                }
            }
        }
        Ok(Ok(points))
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course() -> (tempfile::TempDir, Course) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(dir.path(), None).unwrap();
        (dir, course)
    }

    #[test]
    fn checks_default_then_change_only_what_is_given() {
        let (dir, course) = course();
        assert_eq!(checks(&course).unwrap(), CourseChecks::default());
        let update = ChecksUpdate {
            check_splits: Some("skip_when_clean".into()),
            ..Default::default()
        };
        let changed = set_checks(&course, &update).unwrap();
        assert_eq!(changed.check_splits, "skip_when_clean");
        let update = ChecksUpdate {
            answer_areas: Some("find".into()),
            ..Default::default()
        };
        let changed = set_checks(&course, &update).unwrap();
        assert_eq!(
            (changed.answer_areas.as_str(), changed.check_splits.as_str()),
            ("find", "skip_when_clean")
        );
        assert_eq!(checks(&Course::open(dir.path()).unwrap()).unwrap(), changed);
        let bad = ChecksUpdate {
            answer_areas: Some("sometimes".into()),
            ..Default::default()
        };
        assert!(matches!(
            set_checks(&course, &bad),
            Err(SettingsError::Invalid(_))
        ));
        assert_eq!(checks(&course).unwrap(), changed);
    }

    #[test]
    fn an_unknown_stored_value_falls_back_to_its_default() {
        let (_dir, course) = course();
        let update = ChecksUpdate {
            answer_areas: Some("find".into()),
            check_splits: Some("skip_when_clean".into()),
            ..Default::default()
        };
        set_checks(&course, &update).unwrap();
        course
            .write(|db| {
                db.execute(
                    "UPDATE settings SET value='bogus' WHERE key='answer_areas'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let found = checks(&course).unwrap();
        assert_eq!(
            (found.answer_areas.as_str(), found.check_splits.as_str()),
            ("ask", "skip_when_clean")
        );
    }

    #[test]
    fn a_choice_stored_as_a_json_string_is_still_read() {
        let (_dir, course) = course();
        course
            .write(|db| {
                put(db, "answer_areas", "\"draw\"")?;
                Ok(())
            })
            .unwrap();
        assert_eq!(checks(&course).unwrap().answer_areas, "draw");
    }

    #[test]
    fn point_defaults_default_change_and_clear() {
        let (dir, course) = course();
        assert_eq!(points(&course).unwrap(), CoursePoints::default());
        let changed = set_points(
            &course,
            &PointsUpdate {
                default_points: Some(Some(2.5)),
                target_total: Some(Some(100.0)),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (changed.default_points, changed.target_total),
            (2.5, Some(100.0))
        );
        // A whole total is stored, and shown, as a whole number.
        let stored: String = course
            .read(|db| {
                Ok(db.query_row(
                    "SELECT value FROM settings WHERE key='target_total'",
                    [],
                    |r| r.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(stored, "100");
        assert_eq!(
            serde_json::to_value(&changed).unwrap(),
            serde_json::json!({"default_points": 2.5, "partial_fraction": 0.5, "target_total": 100})
        );
        assert_eq!(points(&Course::open(dir.path()).unwrap()).unwrap(), changed);
        let cleared = set_points(
            &course,
            &PointsUpdate {
                target_total: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cleared.target_total, None);
        assert_eq!(points(&course).unwrap().target_total, None);
        for bad in [
            PointsUpdate {
                default_points: Some(Some(0.0)),
                ..Default::default()
            },
            PointsUpdate {
                default_points: Some(Some(2.25)),
                ..Default::default()
            },
            PointsUpdate {
                partial_fraction: Some(Some(1.0)),
                ..Default::default()
            },
            PointsUpdate {
                target_total: Some(Some(-5.0)),
                ..Default::default()
            },
        ] {
            assert!(matches!(
                set_points(&course, &bad),
                Err(SettingsError::Invalid(_))
            ));
        }
        assert_eq!(points(&course).unwrap().default_points, 2.5);
        // Checks and points share the table without touching each other.
        set_checks(
            &course,
            &ChecksUpdate {
                answer_areas: Some("find".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(points(&course).unwrap().default_points, 2.5);
        assert_eq!(checks(&course).unwrap().answer_areas, "find");
    }

    #[test]
    fn default_points_and_partial_credit_cannot_be_cleared() {
        let (_dir, course) = course();
        for update in [
            PointsUpdate {
                default_points: Some(None),
                ..Default::default()
            },
            PointsUpdate {
                partial_fraction: Some(None),
                ..Default::default()
            },
        ] {
            match set_points(&course, &update) {
                Err(SettingsError::Invalid(m)) => {
                    assert_eq!(m, "Default points and partial credit cannot be cleared.");
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn a_bad_stored_point_default_falls_back() {
        let (_dir, course) = course();
        set_points(
            &course,
            &PointsUpdate {
                default_points: Some(Some(5.0)),
                ..Default::default()
            },
        )
        .unwrap();
        course
            .write(|db| {
                db.execute(
                    "UPDATE settings SET value='-3' WHERE key='default_points'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        assert_eq!(points(&course).unwrap().default_points, 10.0);
    }
}
