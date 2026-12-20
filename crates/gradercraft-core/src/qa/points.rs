//! What a question's points may be: a whole number or a half.
//!
//! [`normalize_points`] is the one place that decides. Whole points serialize as JSON integers and only halves as
//! decimals, so answer keys, JSON and change-detection hashes of whole-point
//! questions never change their look.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::text::format_g;

const POINT_STEP: f64 = 0.5;

/// Points: a non-negative whole or half number.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Points(f64);

impl Points {
    pub const ZERO: Points = Points(0.0);

    /// The points as a number.
    pub fn value(self) -> f64 {
        self.0
    }
}

impl Serialize for Points {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.fract() == 0.0 && self.0.abs() < 9.0e15 {
            serializer.serialize_i64(self.0 as i64)
        } else {
            serializer.serialize_f64(self.0)
        }
    }
}

impl<'de> Deserialize<'de> for Points {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f64::deserialize(deserializer)?;
        normalize_points(value, "points").map_err(serde::de::Error::custom)
    }
}

/// `value` as points: `10` stays `10`, `2.5` stays `2.5`.
///
/// Refuses negatives, infinities, NaN and anything that is not a multiple of
/// half a point. The error text is for the teacher and starts with `context`.
pub fn normalize_points(value: f64, context: &str) -> Result<Points, String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!(
            "{context}: points must be zero or more, got {}",
            refused_number(value)
        ));
    }
    let halves = value / POINT_STEP;
    if (halves - halves.round_ties_even()).abs() > 1e-9 {
        return Err(format!(
            "{context}: points must be whole or half points (like 2 or 2.5), got {}",
            format_g(value)
        ));
    }
    Ok(Points(halves.round_ties_even() * POINT_STEP))
}

/// Whether `value` is allowed as points (see [`normalize_points`]).
pub fn is_whole_or_half(value: f64) -> bool {
    normalize_points(value, "points").is_ok()
}

/// Points as an answer key or a label writes them: `10`, not `10.0`; `2.5` kept.
pub fn format_points(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format_g(value)
    }
}

/// A refused number as the message shows it: `-1.0`, `-2.5`, `inf`, `nan`.
fn refused_number(value: f64) -> String {
    if value.is_nan() {
        "nan".into()
    } else if value.is_infinite() {
        if value < 0.0 { "-inf" } else { "inf" }.into()
    } else if value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_keeps_whole_and_half_points() {
        for (value, expected) in [
            (10.0, 10.0),
            (2.5, 2.5),
            (0.0, 0.0),
            (0.5, 0.5),
            (2.500_000_000_1, 2.5),
        ] {
            assert_eq!(normalize_points(value, "points").unwrap().value(), expected);
        }
    }

    #[test]
    fn normalize_refuses_other_values() {
        for value in [2.25, 0.1, -1.0, f64::INFINITY, f64::NAN] {
            assert!(normalize_points(value, "points").is_err(), "{value}");
            assert!(!is_whole_or_half(value));
        }
        assert_eq!(
            normalize_points(2.25, "line 5").unwrap_err(),
            "line 5: points must be whole or half points (like 2 or 2.5), got 2.25"
        );
        assert_eq!(
            normalize_points(-1.0, "points").unwrap_err(),
            "points: points must be zero or more, got -1.0"
        );
    }

    #[test]
    fn whole_points_serialize_as_integers() {
        let whole = normalize_points(10.0, "p").unwrap();
        let half = normalize_points(2.5, "p").unwrap();
        assert_eq!(serde_json::to_string(&whole).unwrap(), "10");
        assert_eq!(serde_json::to_string(&half).unwrap(), "2.5");
    }

    #[test]
    fn format_points_matches_labels() {
        let texts: Vec<String> = [10.0, 2.5, 0.5].iter().map(|v| format_points(*v)).collect();
        assert_eq!(texts, ["10", "2.5", "0.5"]);
    }
}
