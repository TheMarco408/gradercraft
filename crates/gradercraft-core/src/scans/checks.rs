//! The scan check: what is wrong with a scan's pages, for the teacher to see
//! before submissions are made.
//!
//! It has two halves. [`check_page`] looks at one page's picture, which is
//! slow, so the background job does it once per page and keeps the answer in
//! the scan's record. [`report`] turns those answers and the current page
//! groups into findings, which is quick, so it runs again after every change:
//! a page that was turned or moved to its place is no longer listed.

use super::{ScanBatch, ScanFinding, ScanGroup, ScanMode};
use crate::page_match::{MATCH_DPI, TemplateFeatures, check_group, printed_page, score_page};
use crate::pdf::generate::extra_pages::is_extra_page_label;
use crate::pdf::{PdfDocument, PdfError};
use crate::scan_setup::not_whole_number;
use gradercraft_vision::{Rgb, page_features, page_ink, page_text};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// A page with less ink than this is blank: 0.3% of it.
const BLANK_INK: f64 = 0.003;
/// Below this many dots per inch, handwriting is hard to read.
const COARSE_DPI: u32 = 150;
/// Below this many, small writing may be hard to read.
const FINE_DPI: u32 = 200;

/// What looking at one scanned page found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageCheck {
    /// How far to turn the page as scanned clockwise, in degrees, to read it;
    /// `None` when nothing on it says.
    #[serde(default)]
    pub turn: Option<u16>,
    #[serde(default)]
    pub blank: bool,
    #[serde(default)]
    pub cut_off: bool,
    /// The dots per inch it was scanned at; `None` for a page that is no scan.
    #[serde(default)]
    pub dpi: Option<u32>,
    /// The page number printed on it, as in "Page 2 of 4".
    #[serde(default)]
    pub number: Option<u32>,
    /// `number` comes from the PDF's own text, not from reading a picture,
    /// which can be wrong.
    #[serde(default)]
    pub number_certain: bool,
}

/// What a page scored against each version's template pages.
type Scores = BTreeMap<String, Vec<i64>>;

/// Look at one scanned page (from 1): score it against the templates, and
/// check it unless `known` already holds its check.
pub(super) fn check_page(
    scan: &PdfDocument,
    number: u32,
    references: &TemplateFeatures,
    known: Option<&PageCheck>,
) -> Result<(Scores, PageCheck), PdfError> {
    if let Some(known) = known.filter(|_| references.is_empty()) {
        return Ok((Scores::new(), known.clone()));
    }
    let index = number as usize - 1;
    let page = scan.render_page(index, MATCH_DPI)?;
    let page = Rgb {
        width: page.width as usize,
        height: page.height as usize,
        data: page.rgb,
    };
    let gray = page.to_gray();
    let (scores, matched_turn) = if references.is_empty() {
        (Scores::new(), None)
    } else {
        score_page(&page_features(&gray), references)
    };
    if let Some(known) = known {
        let mut check = known.clone();
        // A template added since then says more surely how the page lies.
        if matched_turn.is_some() {
            check.turn = matched_turn;
            check.blank = false;
        }
        return Ok((scores, check));
    }
    let ink = page_ink(&gray);
    let mut check = PageCheck {
        turn: matched_turn,
        // A printed page with little on it is still a page of the assignment.
        blank: matched_turn.is_none() && ink.share < BLANK_INK,
        cut_off: ink.cut_off,
        dpi: scan.scan_resolution(index)?,
        ..PageCheck::default()
    };
    if check.turn.is_none() && !check.blank {
        let own = own_lines(scan, index)?;
        if own.is_empty() {
            // Reading is best effort: a page that cannot be read stays unknown.
            if let Ok(text) = page_text(&page) {
                check.turn = text.turn;
                check.number = text.margins.iter().find_map(|line| page_number(line));
            }
        } else {
            // Text typed on a computer already lies the right way.
            check.turn = Some(0);
            check.number = own.iter().find_map(|line| page_number(line));
            check.number_certain = check.number.is_some();
        }
    }
    Ok((scores, check))
}

/// The lines of the PDF's own text on a page; none for a scan.
fn own_lines(scan: &PdfDocument, index: usize) -> Result<Vec<String>, PdfError> {
    let mut lines: BTreeMap<usize, String> = BTreeMap::new();
    for word in scan.page_words(index)? {
        let line = lines.entry(word.line).or_default();
        line.push_str(&word.text);
        line.push(' ');
    }
    Ok(lines.into_values().collect())
}

/// The page number in a line such as "Quiz 3, Page 2 of 4". An extra page's
/// "EXTRA PAGE 1 of 2" counts the extra pages, not the pages of the paper.
fn page_number(line: &str) -> Option<u32> {
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    let number = NUMBER.get_or_init(|| {
        // Only with the word "page": a bare number may be a score or an answer.
        Regex::new(r"(?i)\bpage\s*(\d{1,3})\b").expect("page number")
    });
    if is_extra_page_label(line) {
        return None;
    }
    number.captures(line)?[1].parse().ok().filter(|&n| n > 0)
}

/// Everything the checks found that is still true of the current page groups,
/// the most serious first and then by page.
pub(super) fn report(batch: &ScanBatch) -> Vec<ScanFinding> {
    let mut findings = turned_pages(batch);
    findings.extend(
        batch
            .groups
            .iter()
            .filter_map(|group| page_order(batch, group)),
    );
    findings.extend(coarse_pages(batch));
    let kept: BTreeSet<u32> = batch.groups.iter().flat_map(ScanGroup::numbers).collect();
    let having = |is: fn(&PageCheck) -> bool| -> Vec<u32> {
        kept.iter()
            .copied()
            .filter(|page| batch.page_checks.get(page).is_some_and(is))
            .collect()
    };
    findings.extend(finding(
        "cut_off",
        "medium",
        "Writing runs off the edge of the page. Check it against the paper.",
        having(|check| check.cut_off),
    ));
    // Pages left out change the total, and each paper of the wrong length has
    // its own warning.
    let split_by_count = matches!(batch.mode, ScanMode::Fixed | ScanMode::Printed);
    if let Some(count) = batch
        .pages_per_submission
        .filter(|_| split_by_count && batch.excluded_pages.is_empty())
        && let Some(detail) = not_whole_number(batch.page_count as i64, i64::from(count))
    {
        findings.push(ScanFinding::new("page_count", "medium", detail, Vec::new()));
    }
    findings.extend(finding(
        "blank",
        "low",
        "Nothing is written on it. Leave it out if it is only the back of a sheet.",
        having(|check| check.blank),
    ));
    let rank = |finding: &ScanFinding| match finding.severity.as_str() {
        "high" => 0,
        "medium" => 1,
        _ => 2,
    };
    findings.sort_by_key(|finding| (rank(finding), finding.pages.first().copied()));
    findings
}

/// A finding about these pages, or none when there are no pages.
fn finding(kind: &str, severity: &str, detail: &str, pages: Vec<u32>) -> Option<ScanFinding> {
    (!pages.is_empty()).then(|| ScanFinding::new(kind, severity, detail.into(), pages))
}

/// Pages that do not lie the way they are read, one finding per direction.
fn turned_pages(batch: &ScanBatch) -> Vec<ScanFinding> {
    let checks = &batch.page_checks;
    let turns: Vec<u16> = checks.values().filter_map(|check| check.turn).collect();
    // A stack fed in the wrong way round is turned as a whole: when at least
    // two pages can be read and three quarters of them share a turn, the pages
    // that cannot be read follow.
    let shared = [90, 180, 270].into_iter().find(|turn| {
        let same = turns.iter().filter(|&other| other == turn).count();
        turns.len() >= 2 && same * 4 >= turns.len() * 3
    });
    let mut by_turn: BTreeMap<(u16, u16), Vec<u32>> = BTreeMap::new();
    for page in batch.groups.iter().flat_map(|group| &group.pages) {
        let Some(check) = checks.get(&page.number).filter(|check| !check.blank) else {
            continue;
        };
        let Some(wanted) = check.turn.or(shared) else {
            continue;
        };
        if wanted != page.rotation {
            let still = (wanted + 360 - page.rotation) % 360;
            by_turn
                .entry((wanted, still))
                .or_default()
                .push(page.number);
        }
    }
    by_turn
        .into_iter()
        .map(|((wanted, still), mut pages)| {
            pages.sort_unstable();
            let detail = if still == 180 {
                "Upside down."
            } else {
                "Lying on its side."
            };
            ScanFinding {
                turn: Some(wanted),
                ..ScanFinding::new("turned", "high", detail.into(), pages)
            }
        })
        .collect()
}

/// Pages scanned too coarsely, in two grades.
fn coarse_pages(batch: &ScanBatch) -> Vec<ScanFinding> {
    let kept = batch.groups.iter().flat_map(ScanGroup::numbers);
    let (mut poor, mut fair) = (Vec::new(), Vec::new());
    for page in kept.collect::<BTreeSet<u32>>() {
        match batch.page_checks.get(&page).and_then(|check| check.dpi) {
            Some(dpi) if dpi < COARSE_DPI => poor.push(page),
            Some(dpi) if dpi < FINE_DPI => fair.push(page),
            _ => {}
        }
    }
    [
        finding(
            "coarse",
            "high",
            "Scanned under 150 dots per inch, so handwriting may be hard to read. Scan again at 200 or more if you can.",
            poor,
        ),
        finding(
            "coarse",
            "medium",
            "Scanned under 200 dots per inch, so small writing may be hard to read.",
            fair,
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A paper whose page numbers go down. The right order is given only when
/// every number is certain: matched to the blank assignment or taken from the
/// PDF's own text. A number read from a picture can be wrong, so then the
/// teacher is only told.
fn page_order(batch: &ScanBatch, group: &ScanGroup) -> Option<ScanFinding> {
    let numbers = group.numbers();
    let matched = check_group(
        &numbers,
        &batch.template_scores,
        batch.pages_per_submission.map(|pages| pages as usize),
        false,
    );
    let (printed, certain): (Vec<Option<u32>>, bool) = if matched.out_of_order {
        let version = matched.version?;
        let printed = |&page: &u32| printed_page(page, &version, &batch.template_scores);
        (numbers.iter().map(printed).collect(), true)
    } else {
        // The printed assignment judges the pages it recognised; otherwise the
        // numbers on the pages count only when the papers are of known length
        // and none is short.
        let per_paper = batch.pages_per_submission? as usize;
        let kept: usize = batch.groups.iter().map(|group| group.pages.len()).sum();
        let recognised = numbers.iter().any(|page| {
            let matched = matched.version.as_deref();
            matched.is_some_and(|version| {
                printed_page(*page, version, &batch.template_scores).is_some()
            })
        });
        if recognised || per_paper == 0 || !kept.is_multiple_of(per_paper) {
            return None;
        }
        let check = |page: &u32| batch.page_checks.get(page);
        let printed: Vec<Option<u32>> = numbers
            .iter()
            .map(|page| check(page).and_then(|check| check.number))
            .collect();
        if printed.iter().flatten().is_sorted() {
            return None;
        }
        let certain = numbers
            .iter()
            .all(|page| check(page).is_some_and(|check| check.number_certain));
        (printed, certain)
    };
    let distinct: BTreeSet<u32> = printed.iter().copied().flatten().collect();
    let order = if certain && distinct.len() == numbers.len() {
        let mut order: Vec<(Option<u32>, u32)> =
            printed.into_iter().zip(numbers.iter().copied()).collect();
        order.sort_unstable();
        order.into_iter().map(|(_, page)| page).collect()
    } else {
        Vec::new()
    };
    Some(ScanFinding {
        order,
        ..ScanFinding::new(
            "page_order",
            "high",
            "These pages of one paper are out of order.".into(),
            numbers,
        )
    })
}

impl ScanFinding {
    fn new(kind: &str, severity: &str, detail: String, pages: Vec<u32>) -> Self {
        Self {
            kind: kind.into(),
            severity: severity.into(),
            detail,
            pages,
            turn: None,
            order: Vec::new(),
            // A blank back or a slightly coarse scan is worth saying, but the
            // teacher need not confirm it: many scanners make both every time.
            must_check: kind != "blank" && (kind, severity) != ("coarse", "medium"),
        }
    }
}

impl ScanBatch {
    /// Whether the teacher has to look at this scan before submissions are
    /// made from it.
    pub(super) fn flagged(&self) -> bool {
        self.findings.iter().any(|finding| finding.must_check)
            || self
                .groups
                .iter()
                .any(|group| !group.scan_warnings.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::super::PageSelection;
    use super::*;

    /// A scan of papers of `per_paper` pages, each page with its check.
    fn scan(per_paper: u32, checks: Vec<PageCheck>) -> ScanBatch {
        let count = checks.len() as u32;
        let groups: Vec<ScanGroup> = (0..count.div_ceil(per_paper))
            .map(|paper| {
                let first = paper * per_paper + 1;
                ScanGroup::of(
                    (first..=(first + per_paper - 1).min(count)).map(PageSelection::plain),
                )
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "id": "b", "filename": "s.pdf", "sha256": "x", "page_count": count,
            "created_at": "2026-01-01T00:00:00+00:00", "status": "review", "mode": "fixed",
            "pages_per_submission": per_paper, "groups": groups,
            "page_checks": (1..=count).zip(checks).collect::<BTreeMap<u32, PageCheck>>(),
        }))
        .unwrap()
    }

    /// A clean page: upright and finely scanned.
    fn page() -> PageCheck {
        PageCheck {
            turn: Some(0),
            dpi: Some(300),
            ..PageCheck::default()
        }
    }

    fn turned(turn: Option<u16>) -> PageCheck {
        PageCheck { turn, ..page() }
    }

    fn numbered(number: u32, number_certain: bool) -> PageCheck {
        PageCheck {
            number: Some(number),
            number_certain,
            ..page()
        }
    }

    fn found(batch: &ScanBatch) -> Vec<(String, String, Vec<u32>)> {
        report(batch)
            .into_iter()
            .map(|f| (f.kind, f.severity, f.pages))
            .collect()
    }

    fn one(kind: &str, severity: &str, pages: &[u32]) -> Vec<(String, String, Vec<u32>)> {
        vec![(kind.into(), severity.into(), pages.to_vec())]
    }

    #[test]
    fn a_clean_scan_shows_nothing() {
        assert!(report(&scan(2, vec![page(), page(), page(), page()])).is_empty());
        // Never checked: nothing is claimed.
        let mut unchecked = scan(1, vec![page()]);
        unchecked.page_checks.clear();
        assert!(report(&unchecked).is_empty());
    }

    #[test]
    fn an_upside_down_page_is_listed_until_it_is_turned() {
        let mut batch = scan(2, vec![page(), turned(Some(180)), page(), page()]);
        assert_eq!(found(&batch), one("turned", "high", &[2]));
        assert_eq!(report(&batch)[0].turn, Some(180));
        batch.groups[0].pages[1].rotation = 180;
        assert!(report(&batch).is_empty());
        // A page turned by hand to the wrong side is still listed.
        batch.groups[0].pages[1].rotation = 90;
        assert_eq!(report(&batch)[0].detail, "Lying on its side.");
    }

    #[test]
    fn unread_pages_follow_a_turn_most_pages_share() {
        let most = vec![
            turned(Some(180)),
            turned(Some(180)),
            turned(Some(180)),
            turned(None),
        ];
        assert_eq!(found(&scan(1, most)), one("turned", "high", &[1, 2, 3, 4]));
        let few = vec![turned(Some(180)), page(), turned(None)];
        assert_eq!(found(&scan(1, few)), one("turned", "high", &[1]));
        // One page says nothing about the others.
        let alone = vec![turned(Some(180)), turned(None)];
        assert_eq!(found(&scan(1, alone)), one("turned", "high", &[1]));
    }

    #[test]
    fn page_numbers_that_go_down_are_put_right_only_when_certain() {
        let sure = vec![numbered(1, true), numbered(3, true), numbered(2, true)];
        let batch = scan(3, sure);
        assert_eq!(found(&batch), one("page_order", "high", &[1, 2, 3]));
        assert_eq!(report(&batch)[0].order, [1, 3, 2]);
        let read = vec![numbered(1, true), numbered(3, false), numbered(2, true)];
        assert!(report(&scan(3, read))[0].order.is_empty());
        // Papers of unknown length are not judged.
        let mut unknown = scan(3, vec![numbered(2, true), numbered(1, true), page()]);
        unknown.pages_per_submission = None;
        assert!(report(&unknown).is_empty());
    }

    #[test]
    fn pages_matched_to_the_assignment_are_ordered_by_it() {
        let mut batch = scan(2, vec![page(), page()]);
        for (scanned, row) in [(1, vec![0, 200]), (2, vec![200, 0])] {
            let scores = BTreeMap::from([(String::new(), row)]);
            batch.template_scores.insert(scanned, scores);
        }
        assert_eq!(found(&batch), one("page_order", "high", &[1, 2]));
        assert_eq!(report(&batch)[0].order, [2, 1]);
        batch.groups[0].pages.reverse();
        assert!(report(&batch).is_empty());
    }

    #[test]
    fn coarse_scans_have_two_grades() {
        let at = |dpi| PageCheck { dpi, ..page() };
        let batch = scan(
            1,
            vec![at(Some(100)), at(Some(150)), at(Some(200)), at(None)],
        );
        let both = [one("coarse", "high", &[1]), one("coarse", "medium", &[2])].concat();
        assert_eq!(found(&batch), both);
    }

    #[test]
    fn a_blank_page_is_said_without_stopping_and_goes_when_left_out() {
        let blank = PageCheck {
            blank: true,
            turn: None,
            ..page()
        };
        let mut batch = scan(1, vec![page(), blank]);
        assert_eq!(found(&batch), one("blank", "low", &[2]));
        batch.findings = report(&batch);
        assert!(!batch.flagged());
        batch.groups.pop();
        batch.excluded_pages = vec![2];
        assert!(report(&batch).is_empty());
    }

    #[test]
    fn cut_off_writing_and_an_odd_page_count_are_flagged() {
        let cut = PageCheck {
            cut_off: true,
            ..page()
        };
        let mut batch = scan(2, vec![page(), cut, page()]);
        // A finding about the whole scan has no page, so it comes first.
        let both = [
            one("page_count", "medium", &[]),
            one("cut_off", "medium", &[2]),
        ]
        .concat();
        assert_eq!(found(&batch), both);
        batch.findings = report(&batch);
        assert!(batch.flagged());
    }

    #[test]
    fn the_most_serious_comes_first_then_the_earliest_page() {
        let cut = PageCheck {
            cut_off: true,
            ..page()
        };
        let batch = scan(1, vec![cut, page(), turned(Some(90)), turned(Some(180))]);
        let kinds: Vec<Vec<u32>> = found(&batch).into_iter().map(|f| f.2).collect();
        assert_eq!(kinds, [vec![3], vec![4], vec![1]]);
    }

    #[test]
    fn a_page_number_needs_the_word_page() {
        assert_eq!(page_number("Quiz 3 - Page 2 of 4"), Some(2));
        assert_eq!(page_number("page 12"), Some(12));
        assert_eq!(page_number("2 / 4"), None);
        assert_eq!(page_number("Page 0"), None);
        assert_eq!(page_number("homepage 3"), None);
        assert_eq!(page_number("EXTRA PAGE 1 of 2"), None);
    }
}
