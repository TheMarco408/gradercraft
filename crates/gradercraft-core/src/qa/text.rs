//! The text rules reading an answer key depends on: which characters are
//! spaces, what ends a line, how wide a tab is, and how text and numbers are
//! shown in a message.
//!
//! They differ from Rust's own methods in places (Rust's `lines()` knows fewer
//! line breaks, for example), and they decide line numbers and messages the
//! teacher sees, so every part of the reader uses these.

/// Whether `c` counts as a space: every Unicode space, and the control
/// characters U+001C to U+001F that separate records.
pub(crate) fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{0b}'
            | '\u{0c}'
            | '\r'
            | '\u{1c}'..='\u{1f}'
            | ' '
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// `s` without spaces at either end.
pub(crate) fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `s` without spaces at the start.
pub(crate) fn lstrip(s: &str) -> &str {
    s.trim_start_matches(is_space)
}

/// `s` without spaces at the end.
pub(crate) fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// The lines of `s`, without what ends them. Besides `\n`, `\r` and `\r\n`,
/// Unicode's other line breaks end a line too.
pub(crate) fn splitlines(s: &str) -> Vec<&str> {
    split_lines(s, false)
}

/// The lines of `s`, each with what ends it, so joining them gives `s` back.
pub(crate) fn splitlines_keepends(s: &str) -> Vec<&str> {
    split_lines(s, true)
}

fn split_lines(s: &str, keepends: bool) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let is_break = matches!(
            c,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        let mut end = i;
        let mut next = i + c.len_utf8();
        if c == '\r'
            && let Some(&(j, '\n')) = chars.peek()
        {
            chars.next();
            next = j + 1;
        }
        if keepends {
            end = next;
        }
        lines.push(&s[start..end]);
        start = next;
    }
    if start < s.len() {
        lines.push(&s[start..]);
    }
    lines
}

/// `s` with each tab replaced by spaces up to the next multiple of 4 columns.
pub(crate) fn expandtabs(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut column = 0usize;
    for c in s.chars() {
        match c {
            '\t' => {
                let pad = 4 - column % 4;
                out.extend(std::iter::repeat_n(' ', pad));
                column += pad;
            }
            '\n' | '\r' => {
                out.push(c);
                column = 0;
            }
            _ => {
                out.push(c);
                column += 1;
            }
        }
    }
    out
}

/// How many columns `prefix` takes, with tabs as [`expandtabs`] counts them.
pub(crate) fn indent_width(prefix: &str) -> usize {
    expandtabs(prefix).chars().count()
}

fn is_printable(c: char) -> bool {
    if c == ' ' {
        return true;
    }
    !(c.is_control()
        || c.is_whitespace()
        || is_space(c)
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}'))
}

/// `s` in quotes, as messages show it: single quotes, or double ones when it
/// holds a single quote. Line breaks and invisible characters are written as
/// escapes such as `\n`, so the teacher can see them.
pub(crate) fn quoted(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if is_printable(c) => out.push(c),
            c if (c as u32) <= 0xff => out.push_str(&format!("\\x{:02x}", c as u32)),
            c if (c as u32) <= 0xffff => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    out.push(quote);
    out
}

/// A list of texts as messages show it: `['a', 'b']`.
pub(crate) fn quoted_list(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|item| quoted(item)).collect();
    format!("[{}]", inner.join(", "))
}

/// `value` with six significant digits and no trailing zeros: `2.5`, `10`,
/// `1e+06`.
pub fn format_g(value: f64) -> String {
    format_g_digits(value, 6)
}

/// `value` with `digits` significant digits and no trailing zeros. Very large
/// and very small values are written with an exponent.
pub(crate) fn format_g_digits(value: f64, digits: usize) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    let sci = format!("{:.*e}", digits - 1, value);
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    if exp < -4 || exp >= digits as i32 {
        let mantissa = trim_zeros(mantissa);
        let sign = if exp < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exp.abs());
    }
    let decimals = (digits as i32 - 1 - exp).max(0) as usize;
    trim_zeros(&format!("{value:.decimals$}")).to_string()
}

/// Like [`format_g`], with a plus sign unless the value is negative: `+5`.
pub(crate) fn format_g_signed(value: f64) -> String {
    let text = format_g(value);
    if text.starts_with('-') {
        text
    } else {
        format!("+{text}")
    }
}

fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_six_digits_and_no_trailing_zeros() {
        assert_eq!(format_g(10.0), "10");
        assert_eq!(format_g(2.5), "2.5");
        assert_eq!(format_g(2.3), "2.3");
        assert_eq!(format_g(1_000_000.0), "1e+06");
        assert_eq!(format_g(123_456.0), "123456");
        assert_eq!(format_g(0.0001), "0.0001");
        assert_eq!(format_g(0.00001), "1e-05");
        assert_eq!(format_g(-4.0), "-4");
        assert_eq!(format_g(7.123_456_789), "7.12346");
        assert_eq!(format_g_signed(-4.0), "-4");
        assert_eq!(format_g_signed(0.0), "+0");
        assert_eq!(format_g_signed(5.0), "+5");
    }

    #[test]
    fn lines_end_at_any_line_break() {
        assert_eq!(splitlines("a\r\nb\rc\n"), vec!["a", "b", "c"]);
        assert_eq!(splitlines("a\n\nb"), vec!["a", "", "b"]);
        assert!(splitlines("").is_empty());
    }

    #[test]
    fn lines_can_keep_their_line_breaks() {
        assert_eq!(
            splitlines_keepends("a\r\nb\rc\n"),
            vec!["a\r\n", "b\r", "c\n"]
        );
        assert_eq!(splitlines_keepends("a\n\nb"), vec!["a\n", "\n", "b"]);
    }

    #[test]
    fn quoted_text_shows_quotes_and_line_breaks() {
        assert_eq!(quoted("abc"), "'abc'");
        assert_eq!(quoted("it's"), "\"it's\"");
        assert_eq!(quoted("a\nb"), "'a\\nb'");
        assert_eq!(quoted("'\""), "'\\'\"'");
    }

    #[test]
    fn expandtabs_is_column_aware() {
        assert_eq!(expandtabs("\t- x"), "    - x");
        assert_eq!(expandtabs(" \t"), "    ");
    }
}
