//! Numeric answers: `42`, `42 ±0.5`, `200 ±5%`, `[40, 44]`, `1000 mL`.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

use super::text::{format_g, strip};

/// Floating-point roundoff allowance, separate from the declared tolerance.
const MATCH_EPSILON: f64 = 1e-9;

const NUM: &str = r"[+-]?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?";
// Units cannot start with digits; percent belongs to tolerance syntax.
const UNIT: &str = r"(?:\s*(?P<units>[A-Za-z°µΩ/][\w°µΩ/.^·\-]*))?";

static UNITS_EXPLICIT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bunits?\s*[:=]\s*(?P<u>\S+)").expect("units regex"));
static RANGE_BRACKET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^\[\s*(?P<lo>{NUM})\s*,\s*(?P<hi>{NUM})\s*\]{UNIT}$"
    ))
    .expect("bracket regex")
});
static RANGE_KEYWORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^(?P<lo>{NUM})\s*(?:\.\.|to)\s*(?P<hi>{NUM}){UNIT}$"
    ))
    .expect("range regex")
});
static TOLERANCE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?P<val>{NUM})\s*(?:±|\+/-|\+-|~)\s*(?P<tol>{NUM})\s*(?P<pct>%?){UNIT}$"
    ))
    .expect("tolerance regex")
});
static PLAIN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^(?P<val>{NUM}){UNIT}$")).expect("plain regex"));
static LEADING_NUM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^\s*(?P<val>{NUM})")).expect("leading regex"));

/// What a numeric answer accepts.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NumericAnswerSpec {
    pub value: Option<f64>,
    pub tolerance: Option<f64>,
    pub tolerance_is_percent: bool,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
    pub units: Option<String>,
    pub raw: String,
}

impl NumericAnswerSpec {
    pub fn is_range(&self) -> bool {
        self.lower.is_some() || self.upper.is_some()
    }

    pub fn matches(&self, number: f64) -> bool {
        if self.is_range() {
            let low = self.lower.unwrap_or(f64::NEG_INFINITY);
            let high = self.upper.unwrap_or(f64::INFINITY);
            return low - MATCH_EPSILON <= number && number <= high + MATCH_EPSILON;
        }
        let Some(value) = self.value else {
            return false;
        };
        let mut tolerance = self.tolerance.unwrap_or(0.0);
        if self.tolerance_is_percent {
            tolerance = value.abs() * tolerance / 100.0;
        }
        (number - value).abs() <= tolerance + MATCH_EPSILON
    }
}

fn clean_units(units: Option<&str>) -> Option<String> {
    let cleaned = strip(units?);
    (!cleaned.is_empty()).then(|| cleaned.to_string())
}

fn number(captures: &Captures<'_>, name: &str) -> f64 {
    captures[name].parse::<f64>().unwrap_or(f64::NAN)
}

/// One answer as a spec, or `None` when it is not a number.
pub fn parse_numeric_answer(text: &str) -> Option<NumericAnswerSpec> {
    let raw = strip(text);
    if raw.is_empty() {
        return None;
    }

    let mut units: Option<String> = None;
    let mut working = raw.to_string();
    if let Some(explicit) = UNITS_EXPLICIT_RE.captures(&working) {
        units = Some(explicit["u"].to_string());
        let whole = explicit.get(0).expect("whole match");
        working = strip(&format!(
            "{}{}",
            &working[..whole.start()],
            &working[whole.end()..]
        ))
        .to_string();
    }

    if let Some(bracket) = RANGE_BRACKET_RE.captures(&working) {
        return Some(range_spec(&bracket, units.as_deref(), raw));
    }
    if let Some(keyword) = RANGE_KEYWORD_RE.captures(&working) {
        return Some(range_spec(&keyword, units.as_deref(), raw));
    }
    if let Some(tolerance) = TOLERANCE_RE.captures(&working) {
        let own = tolerance.name("units").map(|m| m.as_str());
        return Some(NumericAnswerSpec {
            value: Some(number(&tolerance, "val")),
            tolerance: Some(number(&tolerance, "tol").abs()),
            tolerance_is_percent: !tolerance["pct"].is_empty(),
            units: clean_units(first_nonempty(units.as_deref(), own)),
            raw: raw.to_string(),
            ..NumericAnswerSpec::default()
        });
    }
    if let Some(plain) = PLAIN_RE.captures(&working) {
        let own = plain.name("units").map(|m| m.as_str());
        return Some(NumericAnswerSpec {
            value: Some(number(&plain, "val")),
            units: clean_units(first_nonempty(units.as_deref(), own)),
            raw: raw.to_string(),
            ..NumericAnswerSpec::default()
        });
    }
    None
}

/// `a`, unless it is missing or empty; then `b`.
fn first_nonempty<'a>(a: Option<&'a str>, b: Option<&'a str>) -> Option<&'a str> {
    match a {
        Some(text) if !text.is_empty() => Some(text),
        _ => b,
    }
}

fn range_spec(captures: &Captures<'_>, units: Option<&str>, raw: &str) -> NumericAnswerSpec {
    let mut low = number(captures, "lo");
    let mut high = number(captures, "hi");
    if low > high {
        std::mem::swap(&mut low, &mut high);
    }
    let own = captures.name("units").map(|m| m.as_str());
    NumericAnswerSpec {
        lower: Some(low),
        upper: Some(high),
        units: clean_units(first_nonempty(units, own)),
        raw: raw.to_string(),
        ..NumericAnswerSpec::default()
    }
}

/// Every answer as a spec; `None` when there are none or one is not a number.
pub fn parse_numeric_answers(answers: &[String]) -> Option<Vec<NumericAnswerSpec>> {
    if answers.is_empty() {
        return None;
    }
    answers
        .iter()
        .map(|answer| parse_numeric_answer(answer))
        .collect()
}

/// The number at the start of a student's response, if any.
pub fn response_value(text: &str) -> Option<f64> {
    let cleaned = strip(strip(text).trim_start_matches(['≈', '~', '=']));
    let matched = LEADING_NUM_RE.captures(cleaned)?;
    matched["val"].parse::<f64>().ok()
}

/// `None` when the response has no number to check.
pub fn grade_numeric_response(response_text: &str, specs: &[NumericAnswerSpec]) -> Option<bool> {
    let value = response_value(response_text)?;
    Some(specs.iter().any(|spec| spec.matches(value)))
}

/// The spec as a teacher reads it: `42 ± 0.5`, `[40, 44]`, `1000 mL`.
pub fn format_numeric_spec(spec: &NumericAnswerSpec) -> String {
    let mut body = if spec.is_range() {
        let low = spec.lower.map_or_else(|| "-∞".to_string(), format_g);
        let high = spec.upper.map_or_else(|| "∞".to_string(), format_g);
        format!("[{low}, {high}]")
    } else if let Some(value) = spec.value {
        let mut body = format_g(value);
        if let Some(tolerance) = spec.tolerance
            && tolerance != 0.0
        {
            let suffix = if spec.tolerance_is_percent { "%" } else { "" };
            body.push_str(&format!(" ± {}{suffix}", format_g(tolerance)));
        }
        body
    } else {
        spec.raw.clone()
    };
    if let Some(units) = spec.units.as_deref().filter(|u| !u.is_empty()) {
        body.push(' ');
        body.push_str(units);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(text: &str) -> NumericAnswerSpec {
        parse_numeric_answer(text).unwrap_or_else(|| panic!("{text} should parse"))
    }

    #[test]
    fn plain_integer() {
        assert_eq!(
            spec("42"),
            NumericAnswerSpec {
                value: Some(42.0),
                raw: "42".into(),
                ..Default::default()
            }
        );
    }

    #[test]
    fn plain_float_and_negative() {
        assert_eq!(spec("-3.5").value, Some(-3.5));
        assert_eq!(spec(".25").value, Some(0.25));
        assert_eq!(spec("1e3").value, Some(1000.0));
    }

    #[test]
    fn absolute_tolerance_variants() {
        for text in ["42 ±0.5", "42 +/- 0.5", "42 +-0.5", "42~0.5"] {
            let s = spec(text);
            assert_eq!(
                (s.value, s.tolerance, s.tolerance_is_percent),
                (Some(42.0), Some(0.5), false)
            );
        }
    }

    #[test]
    fn percent_tolerance() {
        let s = spec("200 ±5%");
        assert_eq!(
            (s.value, s.tolerance, s.tolerance_is_percent),
            (Some(200.0), Some(5.0), true)
        );
    }

    #[test]
    fn range_bracket_and_keyword() {
        for text in ["[40, 44]", "40..44", "40 to 44"] {
            let s = spec(text);
            assert_eq!((s.lower, s.upper), (Some(40.0), Some(44.0)), "{text}");
        }
        let swapped = spec("[44, 40]");
        assert_eq!((swapped.lower, swapped.upper), (Some(40.0), Some(44.0)));
    }

    #[test]
    fn units() {
        let tagged = spec("1000 ±10 units:mL");
        assert_eq!(
            (tagged.value, tagged.tolerance, tagged.units.as_deref()),
            (Some(1000.0), Some(10.0), Some("mL"))
        );
        assert_eq!(spec("1000 mL").units.as_deref(), Some("mL"));
        assert_eq!(spec("[40, 44] kg").units.as_deref(), Some("kg"));
    }

    #[test]
    fn non_numeric_returns_none() {
        for text in ["blue", "True", "quicksort", ""] {
            assert!(parse_numeric_answer(text).is_none(), "{text}");
        }
    }

    #[test]
    fn grading() {
        let exact = [spec("42")];
        assert_eq!(grade_numeric_response("42", &exact), Some(true));
        assert_eq!(grade_numeric_response("42.0", &exact), Some(true));
        assert_eq!(grade_numeric_response("43", &exact), Some(false));

        let tolerance = [spec("42 ±0.5")];
        assert_eq!(grade_numeric_response("41.5", &tolerance), Some(true));
        assert_eq!(grade_numeric_response("42.5", &tolerance), Some(true));
        assert_eq!(grade_numeric_response("42.6", &tolerance), Some(false));

        let percent = [spec("200 ±5%")];
        assert_eq!(grade_numeric_response("190", &percent), Some(true));
        assert_eq!(grade_numeric_response("211", &percent), Some(false));

        let range = [spec("[40, 44]")];
        assert_eq!(grade_numeric_response("40", &range), Some(true));
        assert_eq!(grade_numeric_response("44", &range), Some(true));
        assert_eq!(grade_numeric_response("39.9", &range), Some(false));

        let units = [spec("1000 units:mL")];
        assert_eq!(grade_numeric_response("1000 mL", &units), Some(true));
        assert_eq!(grade_numeric_response("1000", &units), Some(true));

        let many =
            parse_numeric_answers(&["3.14".to_string(), "3.14159 ±0.001".to_string()]).unwrap();
        assert_eq!(grade_numeric_response("3.14", &many), Some(true));
        assert_eq!(grade_numeric_response("3.1416", &many), Some(true));
        assert_eq!(grade_numeric_response("2", &many), Some(false));

        assert_eq!(grade_numeric_response("forty two", &exact), None);
        assert_eq!(grade_numeric_response("", &exact), None);
    }

    #[test]
    fn helpers() {
        assert!(parse_numeric_answers(&["42".to_string(), "blue".to_string()]).is_none());
        assert!(parse_numeric_answers(&[]).is_none());
        assert_eq!(response_value("42 mL"), Some(42.0));
        assert_eq!(response_value("≈ 3.5"), Some(3.5));
        assert_eq!(response_value("n/a"), None);
    }

    #[test]
    fn format() {
        for (text, expected) in [
            ("42", "42"),
            ("42 ±0.5", "42 ± 0.5"),
            ("200 ±5%", "200 ± 5%"),
            ("[40, 44]", "[40, 44]"),
            ("1000 units:mL", "1000 mL"),
        ] {
            assert_eq!(format_numeric_spec(&spec(text)), expected, "{text}");
        }
    }
}
