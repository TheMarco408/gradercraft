//! Finding student names and IDs in text, so none reaches an AI service.
//!
//! - The student who wrote an answer is looked for loosely: any part of
//!   their name written as a name, and their ID with a digit misread.
//! - Classmates are looked for strictly: a class has a Grace and a Max, and
//!   "grace period" and `max()` are answers.

use crate::identity::likeness;
use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

const NAME_REMOVED: &str = "[name removed]";
const ID_REMOVED: &str = "[id removed]";
const LEAST_NAME_PART: usize = 3;
const LEAST_ID_DIGITS: usize = 4;
/// Two words this alike are one name as a reader may have misread it: one
/// wrong letter in five.
const SAME_NAME: f64 = 0.8;
/// A classmate's name part counts alone from this length.
const LONG_PART: usize = 6;

/// A student's name ("First Last") and ID; either may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Identity {
    pub name: String,
    pub id: String,
}

impl Identity {
    /// "Doe, Jane" and "Jane  Doe" are both kept as "Jane Doe".
    pub fn new(name: &str, id: &str) -> Self {
        let tidy = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let name = match name.split_once(',') {
            Some((last, first)) => tidy(&format!("{first} {last}")),
            None => tidy(name),
        };
        Self {
            name,
            id: id.trim().to_string(),
        }
    }

    fn parts(&self) -> Vec<String> {
        self.name
            .split(|c: char| !c.is_alphabetic())
            .filter(|part| part.chars().count() >= LEAST_NAME_PART)
            .map(str::to_lowercase)
            .collect()
    }

    fn id_digits(&self) -> Option<String> {
        let digits: String = self.id.chars().filter(char::is_ascii_digit).collect();
        (digits.len() >= LEAST_ID_DIGITS).then_some(digits)
    }
}

// ----- Text a model is given -----

/// `found` replaced where it stands as words of its own.
fn replace_words<'a>(text: &'a str, pattern: &Regex, with: &str) -> Cow<'a, str> {
    let in_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = String::new();
    let (mut kept, mut from) = (0, 0);
    while let Some(found) = pattern.find_at(text, from) {
        let alone = !in_word(text[..found.start()].chars().next_back())
            && !in_word(text[found.end()..].chars().next());
        if alone && !found.is_empty() {
            out.push_str(&text[kept..found.start()]);
            out.push_str(with);
            (kept, from) = (found.end(), found.end());
        } else {
            let step = text[found.start()..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
            from = found.start() + step;
            if from > text.len() {
                break;
            }
        }
    }
    if kept == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[kept..]);
    Cow::Owned(out)
}

/// The whole name in either order, as patterns.
fn whole_names(name: &str) -> Vec<String> {
    let parts: Vec<String> = name.split(' ').map(regex::escape).collect();
    match &parts[..] {
        [first @ .., last] if !first.is_empty() => vec![
            parts.join(r"\s+"),
            format!(r"{last}\s*,\s*{}", first.join(r"\s+")),
        ],
        _ => Vec::new(),
    }
}

fn any_of(mut texts: Vec<String>) -> Option<Regex> {
    // The longest first: "Mary Ann Lee" before "Ann Lee".
    texts.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    texts.dedup();
    if texts.is_empty() {
        return None;
    }
    regex::RegexBuilder::new(&format!("(?i)(?:{})", texts.join("|")))
        .size_limit(64 * 1024 * 1024)
        .build()
        .ok()
}

/// Takes a class's names and IDs out of text.
pub struct Scrubber {
    names: Option<Regex>,
    ids: Option<Regex>,
}

impl Scrubber {
    pub fn new(class: &[Identity]) -> Self {
        Self {
            names: any_of(class.iter().flat_map(|s| whole_names(&s.name)).collect()),
            ids: any_of(
                class
                    .iter()
                    .filter(|s| s.id.len() >= LEAST_ID_DIGITS)
                    .map(|s| regex::escape(&s.id))
                    .collect(),
            ),
        }
    }

    /// `text` as a model may see it, written by any of `own`.
    pub fn scrub(&self, text: &str, own: &[&Identity]) -> String {
        let mut text = text.to_string();
        let mut take_out = |pattern: Option<&Regex>, with: &str| {
            if let Some(pattern) = pattern
                && let Cow::Owned(clean) = replace_words(&text, pattern, with)
            {
                text = clean;
            }
        };
        take_out(self.names.as_ref(), NAME_REMOVED);
        take_out(self.ids.as_ref(), ID_REMOVED);
        for student in own {
            let mut whole = whole_names(&student.name);
            if whole.is_empty() && !student.name.is_empty() {
                whole.push(regex::escape(&student.name));
            }
            take_out(any_of(whole).as_ref(), NAME_REMOVED);
            // As written: "Will" the name, not "will" the word.
            let parts: Vec<String> = student
                .name
                .split(' ')
                .filter(|part| part.chars().count() >= LEAST_NAME_PART)
                .map(regex::escape)
                .collect();
            if !parts.is_empty() {
                take_out(Regex::new(&parts.join("|")).ok().as_ref(), NAME_REMOVED);
            }
            if student.id.len() >= LEAST_ID_DIGITS {
                take_out(
                    any_of(vec![regex::escape(&student.id)]).as_ref(),
                    ID_REMOVED,
                );
            }
        }
        text
    }
}

// ----- Words read from a picture -----

/// The pieces of a word a name could be.
fn pieces(word: &str) -> Vec<&str> {
    word.split(|c: char| !c.is_alphabetic())
        .filter(|piece| piece.chars().count() >= LEAST_NAME_PART)
        .collect()
}

fn same_name(part: &str, piece: &str) -> bool {
    let piece = piece.to_lowercase();
    if part.chars().count() <= LEAST_NAME_PART {
        return piece == part;
    }
    likeness(part, &piece) >= SAME_NAME
}

fn capital(piece: &str) -> bool {
    piece.chars().next().is_some_and(char::is_uppercase)
}

/// Which of a student's name parts a word holds.
fn parts_in(parts: &[String], word: &str) -> Vec<usize> {
    let pieces = pieces(word);
    (0..parts.len())
        .filter(|&at| pieces.iter().any(|piece| same_name(&parts[at], piece)))
        .collect()
}

/// The words of `lines` that are the writer's own name, as (line, word).
fn own_name(lines: &[Vec<&str>], own: &Identity) -> Vec<(usize, usize)> {
    let parts = own.parts();
    if parts.is_empty() {
        return Vec::new();
    }
    let joined = parts.concat();
    let mut seen = std::collections::BTreeSet::new();
    let mut hits = Vec::new();
    for (line, words) in lines.iter().enumerate() {
        for (at, word) in words.iter().enumerate() {
            // Read without the space between: "JaneDoe".
            let run_together = parts.len() > 1
                && pieces(word)
                    .iter()
                    .any(|piece| likeness(&joined, &piece.to_lowercase()) >= SAME_NAME);
            let found = parts_in(&parts, word);
            if found.is_empty() && !run_together {
                continue;
            }
            let written_as_name = pieces(word).iter().any(|piece| {
                capital(piece)
                    && found
                        .iter()
                        .any(|&p| parts[p].chars().count() >= 4 && same_name(&parts[p], piece))
            });
            seen.extend(found);
            hits.push((line, at, run_together || written_as_name));
        }
    }
    // Two different parts anywhere make a name, however they are written.
    let whole = seen.len() >= 2;
    hits.into_iter()
        .filter(|(_, _, alone)| *alone || whole)
        .map(|(line, at, _)| (line, at))
        .collect()
}

/// Words that are a classmate's name: two of its parts side by side, or one
/// long part exactly and with a capital.
fn classmate_names(lines: &[Vec<&str>], class: &[Vec<String>]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (line, words) in lines.iter().enumerate() {
        for (at, word) in words.iter().enumerate() {
            let here = pieces(word);
            if here.is_empty() {
                continue;
            }
            for parts in class {
                let matched = parts_in(parts, word);
                if matched.is_empty() {
                    continue;
                }
                if let Some(next) = words.get(at + 1)
                    && parts_in(parts, next).iter().any(|p| !matched.contains(p))
                {
                    found.extend([(line, at), (line, at + 1)]);
                } else if here.iter().any(|piece| {
                    capital(piece)
                        && piece.chars().count() >= LONG_PART
                        && parts.contains(&piece.to_lowercase())
                }) {
                    found.push((line, at));
                }
            }
        }
    }
    found
}

/// A word's digits when it is mostly digits, with the letters a reader takes
/// for digits put back.
fn number_in(word: &str) -> Option<String> {
    let word = word.trim_matches(['-', '–']);
    let real = word.chars().filter(char::is_ascii_digit).count();
    let plain = word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '|' | '-' | '–'));
    (real > 0 && plain && real * 2 >= word.chars().count()).then(|| {
        word.chars()
            .filter_map(|c| match c {
                'O' | 'o' | 'D' => Some('0'),
                'l' | 'I' | '|' | 'i' => Some('1'),
                'S' | 's' => Some('5'),
                'B' => Some('8'),
                'Z' | 'z' => Some('2'),
                'g' => Some('9'),
                c => c.is_ascii_digit().then_some(c),
            })
            .collect()
    })
}

/// Whether the digits hold an ID, a long one with at most one misread digit.
fn holds_id(digits: &str, id: &str) -> bool {
    if digits.contains(id) {
        return true;
    }
    id.len() >= 6
        && digits.as_bytes().windows(id.len()).any(|window| {
            window
                .iter()
                .zip(id.as_bytes())
                .filter(|(a, b)| a != b)
                .count()
                <= 1
        })
}

/// Words that are an ID, which may be written in groups ("1234 5678").
fn written_ids(lines: &[Vec<&str>], ids: &[String]) -> Vec<(usize, usize)> {
    const MOST_GROUPS: usize = 4;
    let mut found = Vec::new();
    for (line, words) in lines.iter().enumerate() {
        // Stuck to its label ("ID:12345678") a number is still an ID.
        let numbers: Vec<Option<String>> = words
            .iter()
            .map(|word| {
                number_in(word).or_else(|| {
                    word.split(|c: char| !c.is_ascii_digit())
                        .max_by_key(|run| run.len())
                        .filter(|run| run.len() >= LEAST_ID_DIGITS)
                        .map(str::to_string)
                })
            })
            .collect();
        for start in 0..words.len() {
            let mut digits = String::new();
            for (at, number) in numbers.iter().enumerate().skip(start).take(MOST_GROUPS) {
                let Some(number) = number else { break };
                digits.push_str(number);
                if ids.iter().any(|id| holds_id(&digits, id)) {
                    found.extend((start..=at).map(|word| (line, word)));
                    break;
                }
            }
        }
    }
    found
}

/// Who may be named in an answer: who wrote it, and the class.
pub struct Wanted {
    own: Identity,
    class: Vec<Vec<String>>,
    ids: Vec<String>,
}

impl Wanted {
    pub fn new(own: &Identity, class: &[Identity]) -> Self {
        let mut ids: Vec<String> = std::iter::once(own)
            .chain(class)
            .filter_map(Identity::id_digits)
            .collect();
        ids.sort();
        ids.dedup();
        Self {
            own: own.clone(),
            class: class
                .iter()
                .map(Identity::parts)
                .filter(|parts| !parts.is_empty())
                .collect(),
            ids,
        }
    }

    /// The words of these lines that name a student or give an ID, as
    /// (line, word).
    pub fn find(&self, lines: &[Vec<&str>]) -> Vec<(usize, usize)> {
        let mut found = own_name(lines, &self.own);
        found.extend(classmate_names(lines, &self.class));
        found.extend(written_ids(lines, &self.ids));
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// Where a Name or ID field to fill in starts in a line: what follows it is
/// who the student is. "Name three properties" is not one.
pub fn field_start(line: &str) -> Option<usize> {
    static FIELD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?:^|\s)((?:(?i:(?:(?:full|first|last|printed|given|family|student)\s+)?name|student\s*(?:id|number|no\.?|\#)|signature|e-?mail)|S?ID(?:\s*(?i:number|no\.?|\#))?)\s*(?:[:_]|\.{3}|$))",
        )
        .expect("a pattern")
    });
    FIELD.captures(line)?.get(1).map(|found| found.start())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class() -> Vec<Identity> {
        vec![
            Identity::new("Cortes, Andy", "20451133"),
            Identity::new("Will Grace", "20451177"),
            Identity::new("Mary Ann Lee", "20459999"),
        ]
    }

    #[test]
    fn names_and_ids_leave_the_text_and_words_stay() {
        let class = class();
        let scrubber = Scrubber::new(&class);
        let clean = |text: &str| scrubber.scrub(text, &[&class[1]]);
        assert_eq!(
            clean("Will Grace: it will end, says andy  cortes (20451133)"),
            "[name removed]: it will end, says [name removed] ([id removed])"
        );
        assert_eq!(clean("Grace said so"), "[name removed] said so");
        assert_eq!(
            clean("the grace period, 120451133"),
            "the grace period, 120451133"
        );
        assert_eq!(clean("Lee, Mary Ann"), "[name removed]");
        assert_eq!(clean("é Mary Anné"), "é Mary Anné");
        assert_eq!(Scrubber::new(&[]).scrub("x = 5", &[]), "x = 5");
    }

    #[test]
    fn read_words_are_matched_loosely_for_the_writer_and_strictly_for_others() {
        let class = class();
        let wanted = Wanted::new(&class[0], &class);
        let find = |line: &str| {
            wanted
                .find(&[line.split(' ').collect()])
                .into_iter()
                .map(|(_, word)| word)
                .collect::<Vec<_>>()
        };
        assert_eq!(find("by Cortez today"), [1]);
        assert_eq!(find("AndyCortes"), [0]);
        assert_eq!(find("a grace period will end"), Vec::<usize>::new());
        assert_eq!(find("ask Will Grace"), [1, 2]);
        // One digit misread, and written in groups.
        assert_eq!(find("2O451138"), [0]);
        assert_eq!(find("x 2045 9999 y"), [1, 2]);
        assert_eq!(find("ID:20451177"), [0]);
        assert_eq!(find("1024 + 2048 = 3072"), Vec::<usize>::new());
    }

    #[test]
    fn a_field_is_told_from_an_answer() {
        for field in [
            "Name: Jo",
            "Name",
            "Student ID ____",
            "SID: 3",
            "First name: x",
        ] {
            assert_eq!(field_start(field), Some(0), "{field}");
        }
        assert_eq!(field_start("Date 5 Name: Jo"), Some(7));
        for answer in [
            "Name three uses",
            "the file name is x",
            "id = 5",
            "rename: x",
        ] {
            assert_eq!(field_start(answer), None, "{answer}");
        }
    }
}
