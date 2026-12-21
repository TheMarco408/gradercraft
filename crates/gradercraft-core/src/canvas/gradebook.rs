//! Filling one assignment column of the teacher's own Canvas gradebook
//! export, for Canvas's Grades → Import. Every other cell is kept as it was:
//! Canvas wants its own columns and its "Points Possible" row back.

use super::grades::{CanvasGrade, grade_text, id_key};
use crate::roster::delimited_records;
use regex::Regex;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Canvas's own columns: never an assignment.
const RESERVED: [&str; 7] = [
    "student",
    "id",
    "sis user id",
    "sis login id",
    "section",
    "integration id",
    "root account",
];

/// The file is not a gradebook export that can be filled in: why, for the
/// teacher.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct GradebookError(pub String);

/// An assignment's column (the contract's `GradebookColumnInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GradebookColumn {
    pub heading: String,
    pub title: String,
    pub canvas_id: String,
}

/// A filled gradebook (the contract's `GradebookResult`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilledGradebook {
    pub csv: String,
    pub filename: String,
    pub column: String,
    /// The column is new: Canvas asks on import to create the assignment.
    pub created: bool,
    pub filled: usize,
    /// Gradebook students with no ready grade: their cell is as it was.
    pub without_grade: usize,
    /// Students with a ready grade who are not in the gradebook.
    pub not_in_gradebook: Vec<String>,
    /// Matched only without leading zeros, which spreadsheets drop.
    pub zero_matched: Vec<String>,
}

fn key(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn read(text: &str) -> Result<(Vec<String>, Vec<Vec<String>>), GradebookError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records = delimited_records(text, ',', true)
        .map_err(|read| {
            GradebookError(format!(
                "This file is not a readable CSV: check row {}.",
                read + 1
            ))
        })?
        .into_iter()
        .filter(|record| !record.is_empty());
    let headings = records
        .next()
        .ok_or_else(|| GradebookError("This file is empty.".into()))?;
    let keys: Vec<String> = headings.iter().map(|heading| key(heading)).collect();
    if !["student", "sis user id"]
        .iter()
        .all(|needed| keys.iter().any(|key| key == needed))
    {
        return Err(GradebookError(
            "This is not a Canvas gradebook export: it needs the Student and \
             SIS User ID columns. In Canvas, open Grades → Export → Export \
             Entire Gradebook, and upload that file."
                .into(),
        ));
    }
    Ok((headings, records.collect()))
}

/// The assignment columns a gradebook export already has.
pub fn columns(text: &str) -> Result<Vec<GradebookColumn>, GradebookError> {
    /// Canvas heads an assignment's column "Title (assignment id)".
    static ASSIGNMENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(.*\S)\s*\((\d+)\)$").expect("gradebook heading regex"));
    let (headings, _) = read(text)?;
    Ok(headings
        .into_iter()
        .filter(|heading| !RESERVED.contains(&key(heading).as_str()))
        .filter_map(|heading| {
            let found = ASSIGNMENT.captures(heading.trim())?;
            Some(GradebookColumn {
                title: found[1].to_string(),
                canvas_id: found[2].to_string(),
                heading,
            })
        })
        .collect())
}

fn without_zeros(key: &str) -> &str {
    match key.trim_start_matches('0') {
        "" => key,
        rest => rest,
    }
}

fn write(rows: &[Vec<String>]) -> String {
    let mut text = String::new();
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                text.push(',');
            }
            if cell.contains(['"', ',', '\r', '\n']) {
                text.push('"');
                text.push_str(&cell.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(cell);
            }
        }
        text.push_str("\r\n");
    }
    text
}

/// Write the ready grades into `column`: a heading the file has, or the
/// title of a new assignment, added as the last column.
pub fn fill(
    text: &str,
    grades: &[CanvasGrade],
    column: &str,
) -> Result<FilledGradebook, GradebookError> {
    let title = column.trim();
    if title.is_empty() {
        return Err(GradebookError(
            "Choose a Canvas column, or type a name for a new one.".into(),
        ));
    }
    if RESERVED.contains(&key(title).as_str()) {
        return Err(GradebookError(format!(
            "\"{title}\" is one of Canvas's own columns."
        )));
    }
    let (mut headings, mut rows) = read(text)?;
    let place = |name: &str| headings.iter().position(|heading| key(heading) == name);
    let sid_at = place("sis user id").unwrap_or_default();
    let student_at = place("student").unwrap_or_default();
    let existing = headings.iter().position(|heading| heading.trim() == title);
    // A row longer than the headings keeps its cells, past the new column.
    let target = existing.unwrap_or(headings.len());
    if existing.is_none() {
        headings.push(title.to_string());
    }
    for row in &mut rows {
        if existing.is_none() && row.len() > target {
            row.insert(target, String::new());
        }
        if row.len() < headings.len() {
            row.resize(headings.len(), String::new());
        }
    }

    let ready: Vec<&CanvasGrade> = grades.iter().filter(|grade| grade.ready()).collect();
    let possible = ready.iter().map(|grade| grade.possible).fold(0.0, f64::max);
    let mut students: Vec<usize> = Vec::new();
    for (index, row) in rows.iter_mut().enumerate() {
        if key(&row[student_at]) == "points possible" {
            if existing.is_none() && possible > 0.0 {
                row[target] = grade_text(possible);
            }
        } else if !row[sid_at].trim().is_empty() {
            // Without an ID it is Canvas's test student or a note of its own.
            students.push(index);
        }
    }

    // The ID as written first; a grade fills one row only.
    let mut unused: HashMap<String, &CanvasGrade> = ready
        .iter()
        .map(|grade| (id_key(&grade.student_id), *grade))
        .collect();
    let mut unmatched: Vec<(usize, String)> = Vec::new();
    for &index in &students {
        let sid = id_key(&rows[index][sid_at]);
        match unused.remove(&sid) {
            Some(grade) => rows[index][target] = grade_text(grade.total),
            None => unmatched.push((index, sid)),
        }
    }
    // Then without leading zeros, when that fits one paper and one row.
    let mut zero_matched = Vec::new();
    let mut without_grade = 0;
    for (index, sid) in &unmatched {
        let short = without_zeros(sid);
        let same_rows = unmatched
            .iter()
            .filter(|(_, other)| without_zeros(other) == short)
            .count();
        let papers: Vec<&CanvasGrade> = ready
            .iter()
            .filter(|grade| {
                let id = id_key(&grade.student_id);
                unused.contains_key(&id) && without_zeros(&id) == short
            })
            .copied()
            .collect();
        match papers[..] {
            [grade] if same_rows == 1 => {
                unused.remove(&id_key(&grade.student_id));
                rows[*index][target] = grade_text(grade.total);
                zero_matched.push(format!(
                    "paper {}, gradebook {}",
                    grade.student_id,
                    rows[*index][sid_at].trim()
                ));
            }
            _ => without_grade += 1,
        }
    }
    let not_in_gradebook = ready
        .iter()
        .filter(|grade| unused.contains_key(&id_key(&grade.student_id)))
        .map(|grade| grade.who().to_string())
        .collect();
    rows.insert(0, headings);
    Ok(FilledGradebook {
        csv: write(&rows),
        filename: format!("Canvas gradebook - {title}.csv"),
        column: title.to_string(),
        created: existing.is_none(),
        filled: students.len() - without_grade,
        without_grade,
        not_in_gradebook,
        zero_matched,
    })
}

#[cfg(test)]
mod tests {
    use super::super::grades::tests::{paper, planned};
    use super::*;

    const EXPORT: &str = "\u{feff}Student,ID,SIS User ID,SIS Login ID,Section,Quiz 1 (70),Notes\r\n\
        \"    Points Possible\",,,,,10,\r\n\
        \"Lovelace, Ada\",1,001,ada,\"A, \"\"B\"\"\",3,keep\r\n\
        \"Hopper, Grace\",2,1002,grace,A,4,\r\n\
        \"Student, Test\",3,,,A,,\r\n";

    #[test]
    fn assignment_columns_are_found() {
        let found = columns(EXPORT).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].title.as_str(), found[0].canvas_id.as_str()),
            ("Quiz 1", "70")
        );
        for (text, why) in [
            ("", "empty"),
            ("Name,SID\nAda,1\n", "not a Canvas gradebook"),
            ("Student,SIS User ID\n\"Ada\"x,1\n", "check row 2"),
        ] {
            let error = columns(text).unwrap_err().0;
            assert!(error.contains(why), "{error}");
        }
    }

    #[test]
    fn only_the_chosen_column_changes() {
        let grades = planned(
            vec![
                paper("1002", &[Some(4.5)]),
                paper("77", &[Some(5.0)]),
                paper("8", &[None]),
            ],
            false,
        );
        let filled = fill(EXPORT, &grades, "Quiz 1 (70)").unwrap();
        assert_eq!(
            filled.csv,
            EXPORT
                .trim_start_matches('\u{feff}')
                .replace("\"    Points Possible\"", "    Points Possible")
                .replace("grace,A,4,", "grace,A,4.5,")
        );
        assert!(!filled.created);
        assert_eq!((filled.filled, filled.without_grade), (1, 1));
        assert_eq!(filled.not_in_gradebook, ["Student 77"]);
        assert!(fill(EXPORT, &grades, " ").is_err());
        assert!(fill(EXPORT, &grades, "SIS  user ID").is_err());
    }

    #[test]
    fn an_ai_score_nobody_confirmed_stays_out_of_the_file() {
        let mut drafted = paper("1002", &[Some(5.0)]);
        drafted.questions[0].analysis = "[AI · 99% · some-model] Full marks.".into();
        let grades = planned(vec![drafted], true);
        let filled = fill(EXPORT, &grades, "Quiz 1 (70)").unwrap();
        // Grace's cell keeps the 4 Canvas had.
        assert!(filled.csv.contains("grace,A,4,"), "{}", filled.csv);
        assert_eq!(filled.filled, 0);
    }

    #[test]
    fn a_new_column_gets_its_points_and_leading_zeros_are_a_second_try() {
        let grades = planned(vec![paper("1", &[Some(4.0)])], false);
        let filled = fill(EXPORT, &grades, "Quiz 2").unwrap();
        let lines: Vec<&str> = filled.csv.lines().collect();
        assert!(filled.created);
        assert!(lines[0].ends_with(",Notes,Quiz 2"));
        assert!(lines[1].ends_with(",10,,5"));
        assert!(lines[2].ends_with(",3,keep,4"));
        assert_eq!(filled.zero_matched, ["paper 1, gradebook 001"]);

        // Two rows it could be: neither is filled.
        let twice = format!("{EXPORT}\"Other, One\",4,01,o,A,,\r\n");
        let filled = fill(&twice, &grades, "Quiz 1 (70)").unwrap();
        assert_eq!((filled.filled, filled.without_grade), (0, 3));
        assert_eq!(filled.not_in_gradebook, ["Student 1"]);
    }
}
