//! Words from Tesseract, when the teacher has it installed. It is only run,
//! never linked or shipped; without it the built-in reader is used.

use super::layout::Word;
use crate::pdf::RenderedPage;
use gradercraft_vision::Rgb;
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};

/// The page's words; `None` when Tesseract is not installed or failed.
pub(super) fn words(image: &Rgb) -> Option<Vec<Word>> {
    let png = RenderedPage {
        width: image.width as u32,
        height: image.height as u32,
        rgb: image.data.clone(),
    }
    .to_png()
    .ok()?;
    let mut command = Command::new("tesseract");
    command
        .args(["stdin", "stdout", "-l", "eng", "--psm", "6", "tsv"])
        // Pages are read side by side already.
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut running = command.spawn().ok()?;
    let mut input = running.stdin.take()?;
    // Tesseract reads everything before it writes, so this cannot wait on
    // a full pipe.
    let sent = input.write_all(&png);
    drop(input);
    let done = running.wait_with_output().ok()?;
    (sent.is_ok() && done.status.success()).then(|| parsed(&String::from_utf8_lossy(&done.stdout)))
}

/// Words from Tesseract's table: level, page, block, paragraph, line, word,
/// left, top, width, height, confidence, text.
fn parsed(table: &str) -> Vec<Word> {
    let mut lines: HashMap<[i64; 3], usize> = HashMap::new();
    table
        .lines()
        .skip(1)
        .filter_map(|row| {
            let cells: Vec<&str> = row.splitn(12, '\t').collect();
            let text = cells.get(11)?.trim();
            let confidence: f64 = cells[10].parse().ok()?;
            if text.is_empty() || confidence <= 0.0 {
                return None;
            }
            let number = |cell: usize| cells[cell].parse::<i64>().ok();
            let (left, top) = (number(6)?, number(7)?);
            let next = lines.len();
            Some(Word {
                text: text.into(),
                confidence,
                at: [left, top, left + number(8)?, top + number(9)?],
                line: *lines
                    .entry([number(2)?, number(3)?, number(4)?])
                    .or_insert(next),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_gives_words_by_line() {
        let table = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                     4\t1\t1\t1\t1\t0\t10\t10\t90\t12\t-1\t\n\
                     5\t1\t1\t1\t1\t1\t10\t10\t20\t12\t96.5\t1.\n\
                     5\t1\t1\t1\t1\t2\t40\t10\t60\t12\t91\tWhy?\n\
                     5\t1\t1\t1\t2\t1\t10\t40\t20\t12\t80\tb\n";
        let words = parsed(table);
        assert_eq!(words.len(), 3);
        assert_eq!(
            (words[0].text.as_str(), words[0].at),
            ("1.", [10, 10, 30, 22])
        );
        assert_eq!(words[0].line, words[1].line);
        assert_ne!(words[1].line, words[2].line);
    }
}
