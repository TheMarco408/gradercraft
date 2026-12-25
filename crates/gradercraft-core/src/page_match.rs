//! What each scanned page is, from how well it matches the printed
//! assignment's pages: its version, its printed page, where each paper
//! starts, and what is wrong with a group of pages.
//!
//! The scores are counts of matching features
//! ([`gradercraft_vision::align`]), kept in the scan's record.

use crate::pdf::{PdfDocument, PdfError};
use gradercraft_vision::{Alignment, PageFeatures, Rgb, align, page_features};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// The resolution pages are drawn at to find their features.
pub(crate) const MATCH_DPI: u32 = 100;
const MIN_SCORE: i64 = 25;
const MIN_LEAD: f64 = 1.4;

/// Per scanned page, the score of each version's template pages.
pub type TemplateScores = BTreeMap<u32, BTreeMap<String, Vec<i64>>>;

/// Each version's template pages, as features.
pub type TemplateFeatures = BTreeMap<String, Vec<PageFeatures>>;

pub(crate) fn features_of(document: &PdfDocument, index: usize) -> Result<PageFeatures, PdfError> {
    let page = document.render_page(index, MATCH_DPI)?;
    let page = Rgb {
        width: page.width as usize,
        height: page.height as usize,
        data: page.rgb,
    };
    Ok(page_features(&page.to_gray()))
}

/// How many threads page work uses: half the computer's, so grading stays
/// quick while a scan is read.
pub(crate) fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8))
}

thread_local! {
    /// Whether this thread is one of [`in_parallel`]'s.
    static WORKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `work` on every item, several at a time, keeping the order. Inside
/// another such run, or for one item, it runs on this thread: the number of
/// threads stays the same, and one item may go parallel inside.
pub(crate) fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if items.len() < 2 || WORKING.get() {
        return items.iter().map(work).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut found: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads().min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    WORKING.set(true);
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            return done;
                        };
                        done.push((index, work(item)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(done) => done,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    found.sort_by_key(|(index, _)| *index);
    found.into_iter().map(|(_, result)| result).collect()
}

/// The features of every page of each version's template PDF.
pub fn template_features(
    templates: &BTreeMap<String, Vec<u8>>,
) -> Result<TemplateFeatures, PdfError> {
    templates
        .iter()
        .map(|(version, bytes)| {
            let document = PdfDocument::open(bytes.clone())?;
            let pages: Vec<usize> = (0..document.page_count()).collect();
            let features = in_parallel(&pages, |&index| features_of(&document, index))
                .into_iter()
                .collect::<Result<_, _>>()?;
            Ok((version.clone(), features))
        })
        .collect()
}

/// Score one scanned page's features against every template page. Also says
/// how far to turn the page clockwise (0, 90, 180 or 270) so that it lies as
/// the page it matches best; `None` when it matches none.
pub fn score_page(
    page: &PageFeatures,
    references: &TemplateFeatures,
) -> (BTreeMap<String, Vec<i64>>, Option<u16>) {
    let mut best: Option<Alignment> = None;
    let scores = references
        .iter()
        .map(|(version, templates)| {
            let scores = templates
                .iter()
                .map(|template| {
                    let Some(found) = align(page, template) else {
                        return 0;
                    };
                    let score = found.inliers;
                    if best.as_ref().is_none_or(|best| score > best.inliers) {
                        best = Some(found);
                    }
                    score as i64
                })
                .collect();
            (version.clone(), scores)
        })
        .collect();
    (scores, best.map(|alignment| turn_of(&alignment)))
}

/// Which quarter turn brings a page onto its reference: where a step to the
/// right on the page goes on the reference.
fn turn_of(alignment: &Alignment) -> u16 {
    let from = alignment.to_reference([0.4, 0.5]);
    let to = alignment.to_reference([0.6, 0.5]);
    let (right, down) = (to[0] - from[0], to[1] - from[1]);
    match (right.abs() >= down.abs(), right > 0.0, down > 0.0) {
        (true, true, _) => 0,
        (true, false, _) => 180,
        (false, _, true) => 90,
        (false, _, false) => 270,
    }
}

/// The one that clearly leads, if any.
fn leader<K>(totals: impl IntoIterator<Item = (K, i64)>) -> Option<K> {
    let mut best: Option<(K, i64)> = None;
    let mut second = 0;
    for (key, score) in totals {
        match &best {
            Some((_, most)) if score <= *most => second = second.max(score),
            _ => {
                second = best.map_or(0, |(_, most)| most);
                best = Some((key, score));
            }
        }
    }
    best.filter(|(_, score)| *score >= MIN_SCORE && *score as f64 >= MIN_LEAD * second as f64)
        .map(|(key, _)| key)
}

fn highest(scores: &[i64]) -> i64 {
    scores.iter().copied().max().unwrap_or(0)
}

/// The version a group of pages clearly is.
pub fn group_version(pages: &[u32], scores: &TemplateScores) -> Option<String> {
    let mut totals: BTreeMap<&String, i64> = BTreeMap::new();
    for by_version in pages.iter().filter_map(|page| scores.get(page)) {
        for (version, by_page) in by_version {
            *totals.entry(version).or_default() += highest(by_page);
        }
    }
    leader(totals).cloned()
}

/// The version one page clearly is.
pub fn page_version(page: u32, scores: &TemplateScores) -> Option<String> {
    leader(
        scores
            .get(&page)?
            .iter()
            .map(|(version, by_page)| (version, highest(by_page))),
    )
    .cloned()
}

/// The template page (from 1) a scanned page clearly matches.
pub fn printed_page(page: u32, version: &str, scores: &TemplateScores) -> Option<u32> {
    leader((1..).zip(scores.get(&page)?.get(version)?.iter().copied()))
}

/// Whether none of these pages looks like any page of the printed assignment,
/// in any version. A page that was not compared proves nothing.
///
/// Handwriting on lined or blank paper scores 0 to a few; a page of the
/// assignment about 100 or more, even when it is mostly filled in.
pub fn nothing_recognised(pages: &[u32], scores: &TemplateScores) -> bool {
    !pages.is_empty()
        && pages.iter().all(|page| {
            scores.get(page).is_some_and(|by_version| {
                !by_version.is_empty()
                    && by_version
                        .values()
                        .all(|by_page| highest(by_page) < MIN_SCORE)
            })
        })
}

/// The contract's `PageMatch`: what a scanned page was recognised as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageMatch {
    pub version: Option<String>,
    pub printed_page: Option<u32>,
}

/// What each page was recognised as, by the same rules the crop uses.
pub fn page_matches(scores: &TemplateScores) -> BTreeMap<u32, PageMatch> {
    scores
        .iter()
        .map(|(&page, by_version)| {
            let version = page_version(page, scores).or_else(|| {
                let mut all = by_version.keys();
                all.next().filter(|_| all.next().is_none()).cloned()
            });
            let printed_page = version
                .as_deref()
                .and_then(|version| printed_page(page, version, scores));
            (
                page,
                PageMatch {
                    version,
                    printed_page,
                },
            )
        })
        .collect()
}

/// What checking a group of pages against the templates found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupCheck {
    pub pages: Vec<u32>,
    pub version: Option<String>,
    pub warnings: Vec<String>,
    /// The pages are there but not in their printed order, and were left so.
    /// The scan check says so, with the right order when it is known.
    pub out_of_order: bool,
}

pub(crate) fn listed(numbers: &[u32]) -> String {
    let texts: Vec<String> = numbers.iter().map(u32::to_string).collect();
    match texts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => texts.join(""),
    }
}

/// Which version a group is, and whether its pages are all there, once, in
/// order. With `reorder`, pages that are only out of order are put right.
///
/// `expected` is how many pages each student hands in, when known. Printed
/// pages after those, such as a formula sheet students keep, are not missed.
pub fn check_group(
    pages: &[u32],
    scores: &TemplateScores,
    expected: Option<usize>,
    reorder: bool,
) -> GroupCheck {
    let mut check = GroupCheck {
        pages: pages.to_vec(),
        version: group_version(pages, scores),
        warnings: Vec::new(),
        out_of_order: false,
    };
    let Some(version) = check.version.clone() else {
        let versions: Vec<(u32, String)> = pages
            .iter()
            .filter_map(|&page| Some((page, page_version(page, scores)?)))
            .collect();
        let different: BTreeSet<&String> = versions.iter().map(|(_, version)| version).collect();
        if different.len() > 1 {
            let described: Vec<String> = versions
                .iter()
                .map(|(page, version)| format!("scan page {page} is Version {version}"))
                .collect();
            check.warnings.push(format!(
                "Pages come from different versions: {}.",
                described.join(", ")
            ));
        }
        return check;
    };
    // An assignment with one version keeps it under "".
    let label = if version.is_empty() {
        "the assignment".to_string()
    } else {
        format!("Version {version}")
    };
    let mut printed: BTreeMap<u32, u32> = BTreeMap::new();
    for &page in pages {
        match page_version(page, scores) {
            Some(other) if other != version => check.warnings.push(format!(
                "Scan page {page} looks like Version {other}, not {label}."
            )),
            _ => {
                if let Some(number) = printed_page(page, &version, scores) {
                    printed.insert(page, number);
                }
            }
        }
    }
    let only_version = pages
        .iter()
        .filter_map(|page| scores.get(page))
        .flat_map(BTreeMap::keys)
        .all(|other| *other == version);
    if printed.len() < pages.len() && only_version {
        // One version, so its match proves nothing on its own: judge the
        // pages only when each was recognised, as the crop does (a sparse
        // template matches no page clearly and would flag every paper).
        return check;
    }
    let template_pages = pages
        .iter()
        .filter_map(|page| scores.get(page)?.get(&version))
        .map(Vec::len)
        .max()
        .unwrap_or(0) as u32;
    for number in 1..=template_pages {
        let copies: Vec<u32> = pages
            .iter()
            .copied()
            .filter(|page| printed.get(page) == Some(&number))
            .collect();
        if copies.len() > 1 {
            let both = if copies.len() == 2 { "both" } else { "all" };
            check.warnings.push(format!(
                "Scan pages {} {both} look like page {number} of {label}.",
                listed(&copies)
            ));
        } else if copies.is_empty() && expected.is_none_or(|most| number as usize <= most) {
            check
                .warnings
                .push(format!("No scan page looks like page {number} of {label}."));
        }
    }
    let in_order = pages
        .iter()
        .filter_map(|page| printed.get(page))
        .is_sorted();
    if !in_order {
        if reorder && check.warnings.is_empty() {
            check
                .pages
                .sort_by_key(|page| printed.get(page).copied().unwrap_or(template_pages + 1));
            check
                .warnings
                .push(format!("Pages were reordered to match {label}."));
        } else {
            check.out_of_order = true;
        }
    }
    check
}

/// What a submission of the wrong length is flagged with.
pub fn submission_warnings(page_count: usize, expected: Option<usize>) -> Vec<String> {
    match expected {
        Some(expected) if page_count < expected => vec![format!(
            "Submission: incomplete scan, {page_count} of {expected} expected pages; {} page(s) missing. Check the original scan.",
            expected - page_count
        )],
        Some(expected) if page_count > expected => vec![format!(
            "Submission: unusual length, {page_count} pages for {expected} expected; check for extra work, duplicate pages, or a missed boundary."
        )],
        _ => Vec::new(),
    }
}

// ----- Where papers start -----

const LEADING_PRINTED: f64 = 0.5;
const LEADING_UNMATCHED: f64 = 0.1;

/// What the cut knows of one scanned page.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CutPage {
    /// Matched a printed page (blank backs and scratch sheets did not).
    printed: bool,
    number: Option<u32>,
    version: Option<String>,
}

fn cut_pages(page_count: usize, scores: &TemplateScores) -> Vec<CutPage> {
    (1..=page_count as u32)
        .map(|page| {
            if let Some(version) = page_version(page, scores) {
                return CutPage {
                    printed: true,
                    number: printed_page(page, &version, scores),
                    version: Some(version),
                };
            }
            // Versions that print alike can't be told apart, but when each
            // says the same printed page, that is still where a paper starts
            // or goes on.
            let agreed: BTreeSet<Option<u32>> = scores
                .get(&page)
                .into_iter()
                .flat_map(BTreeMap::keys)
                .map(|version| printed_page(page, version, scores))
                .collect();
            let number = agreed
                .first()
                .copied()
                .flatten()
                .filter(|_| agreed.len() == 1);
            CutPage {
                printed: number.is_some(),
                number,
                version: None,
            }
        })
        .collect()
}

/// What it costs to call these scanned pages one paper: 1 for the paper, and
/// more for each missing, extra or misplaced page. Two copies of a printed
/// page, or two versions, are never one paper.
fn paper_cost(pages: &[CutPage], length: usize) -> f64 {
    let known: Vec<u32> = pages.iter().filter_map(|page| page.number).collect();
    let distinct: BTreeSet<u32> = known.iter().copied().collect();
    let versions: BTreeSet<&String> = pages.iter().filter_map(|p| p.version.as_ref()).collect();
    if distinct.len() != known.len() || versions.len() > 1 {
        return f64::INFINITY;
    }
    let unread = pages
        .iter()
        .filter(|page| page.printed && page.number.is_none())
        .count();
    let leading: f64 = pages
        .iter()
        .take_while(|page| page.number.is_none())
        .map(|page| {
            if page.printed {
                LEADING_PRINTED
            } else {
                LEADING_UNMATCHED
            }
        })
        .sum();
    if known.is_empty() {
        // Nothing read says where this paper starts; only its length can.
        return 1.0 + unread.abs_diff(length) as f64 + leading;
    }
    let excess = (known.len() + unread).saturating_sub(length);
    let missing = (1..=length as u32)
        .filter(|number| !distinct.contains(number))
        .count()
        .saturating_sub(unread);
    let inversions: usize = known
        .iter()
        .enumerate()
        .map(|(i, a)| known[i + 1..].iter().filter(|b| a > b).count())
        .sum();
    1.0 + missing as f64 + excess as f64 + 0.25 * inversions as f64 + leading
}

/// Cut pages into papers at the lowest total cost: each paper's start (from
/// 0). A paper missing a page is still one paper, and one whose first page
/// was scanned last is not cut in two.
fn cut_papers(pages: &[CutPage], length: usize) -> Vec<usize> {
    let longest = 2 * length.max(1) + 2;
    let mut best = vec![f64::INFINITY; pages.len() + 1];
    best[0] = 0.0;
    let mut cut = vec![0; pages.len() + 1];
    for end in 1..=pages.len() {
        for start in end.saturating_sub(longest)..end {
            let cost = best[start] + paper_cost(&pages[start..end], length);
            if cost < best[end] {
                (best[end], cut[end]) = (cost, start);
            }
        }
    }
    let mut starts = Vec::new();
    let mut end = pages.len();
    while end > 0 {
        end = cut[end];
        starts.push(end);
    }
    starts.reverse();
    starts
}

/// The scanned page (from 1) each paper starts on, or `None` when too few
/// pages were recognised to say: a guess from a handful of matches is worse
/// than a plain count.
pub fn starts_by_printed_page(
    page_count: usize,
    scores: &TemplateScores,
    pages_per_student: usize,
) -> Option<Vec<usize>> {
    let pages = cut_pages(page_count, scores);
    let printed = pages.iter().filter(|page| page.printed).count();
    let numbered = pages.iter().filter(|page| page.number.is_some()).count();
    let first = pages.iter().any(|page| page.number == Some(1));
    if printed == 0 || !first || numbered * 2 < printed {
        return None;
    }
    Some(
        cut_papers(&pages, pages_per_student)
            .into_iter()
            .map(|start| start + 1)
            .collect(),
    )
}

// ----- Which page of a paper's PDF each printed page is -----

/// `{printed page: PDF page}` (both from 1), from the printed page of each
/// PDF page in order. `None`, meaning go by position, when one is unknown,
/// outside the template or there twice, or when they are already in place.
pub fn pdf_pages_by_printed(
    numbers: &[Option<u32>],
    template_pages: usize,
) -> Option<BTreeMap<u32, usize>> {
    let numbers: Vec<u32> = numbers.iter().copied().collect::<Option<_>>()?;
    if numbers
        .iter()
        .any(|&number| number < 1 || number as usize > template_pages)
        || numbers.iter().copied().eq(1..=numbers.len() as u32)
    {
        return None;
    }
    let map: BTreeMap<u32, usize> = numbers.iter().copied().zip(1..).collect();
    (map.len() == numbers.len()).then_some(map)
}

/// Which page of a paper's PDF a printed page is cut from: one rule for the
/// crop and for working out what a page move changes.
#[derive(Debug, Clone)]
pub struct PageLookup {
    by_printed: Option<BTreeMap<u32, usize>>,
    page_count: usize,
}

impl PageLookup {
    pub fn new(numbers: &[Option<u32>], page_count: usize, template_pages: usize) -> Self {
        Self {
            by_printed: (numbers.len() == page_count)
                .then(|| pdf_pages_by_printed(numbers, template_pages))
                .flatten(),
            page_count,
        }
    }

    pub fn pdf_page(&self, printed: i64) -> Option<usize> {
        let printed = u32::try_from(printed).ok().filter(|&page| page >= 1)?;
        match &self.by_printed {
            Some(map) => map.get(&printed).copied(),
            None => (printed as usize <= self.page_count).then_some(printed as usize),
        }
    }

    /// The printed page of each PDF page in order, when pages are not simply
    /// in place: what the submission keeps as `printed_pages`.
    pub fn printed_pages(&self) -> Vec<u32> {
        let mut pages: Vec<(usize, u32)> = self
            .by_printed
            .iter()
            .flatten()
            .map(|(&printed, &pdf)| (pdf, printed))
            .collect();
        pages.sort_unstable();
        pages.into_iter().map(|(_, printed)| printed).collect()
    }

    /// PDF pages past the template, offered to every question as scratch
    /// work; none when the printed pages are known.
    pub fn extra_pages(&self, template_pages: usize) -> Vec<usize> {
        match self.by_printed {
            Some(_) => Vec::new(),
            None => (template_pages + 1..=self.page_count).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One version ("") of `length` pages; each scanned page matches the
    /// printed page given, or nothing.
    fn scores(pages: &[Option<u32>], length: usize) -> TemplateScores {
        (1..)
            .zip(pages)
            .map(|(number, printed)| {
                let mut row = vec![0; length];
                if let Some(printed) = printed {
                    row[*printed as usize - 1] = 200;
                }
                (number, BTreeMap::from([(String::new(), row)]))
            })
            .collect()
    }

    fn in_version(entries: &[(u32, &str, &[i64])]) -> TemplateScores {
        let mut scores = TemplateScores::new();
        for (page, version, row) in entries {
            scores
                .entry(*page)
                .or_default()
                .insert((*version).to_string(), row.to_vec());
        }
        scores
    }

    #[test]
    fn a_leader_needs_a_score_and_a_lead() {
        assert_eq!(leader([(1, 24), (2, 0)]), None);
        assert_eq!(leader([(1, 25), (2, 0)]), Some(1));
        assert_eq!(leader([(1, 100), (2, 72)]), None);
        assert_eq!(leader([(1, 70), (2, 100), (3, 60)]), Some(2));
        assert_eq!(leader(Vec::<(u32, i64)>::new()), None);
    }

    #[test]
    fn papers_start_where_page_one_is_even_with_a_page_missing() {
        // Three students, two pages each; the second lost page 2.
        let found = scores(&[Some(1), Some(2), Some(1), Some(1), Some(2)], 2);
        assert_eq!(starts_by_printed_page(5, &found, 2), Some(vec![1, 3, 4]));
        // Page 1 scanned last stays in its paper.
        let found = scores(&[Some(1), Some(2), Some(2), Some(1), Some(1), Some(2)], 2);
        assert_eq!(starts_by_printed_page(6, &found, 2), Some(vec![1, 3, 5]));
        // A blank back belongs to the paper before it.
        let found = scores(&[Some(1), Some(2), None, Some(1), Some(2)], 2);
        assert_eq!(starts_by_printed_page(5, &found, 2), Some(vec![1, 4]));
    }

    #[test]
    fn too_little_recognised_says_nothing_about_starts() {
        assert_eq!(starts_by_printed_page(4, &TemplateScores::new(), 2), None);
        let no_first = scores(&[Some(2), Some(2)], 2);
        assert_eq!(starts_by_printed_page(2, &no_first, 2), None);
    }

    #[test]
    fn a_group_is_checked_against_its_version() {
        let good = scores(&[Some(1), Some(2)], 2);
        let check = check_group(&[1, 2], &good, None, true);
        assert_eq!(check.version.as_deref(), Some(""));
        assert!(check.warnings.is_empty());

        let swapped = scores(&[Some(2), Some(1)], 2);
        let check = check_group(&[1, 2], &swapped, None, true);
        assert_eq!(check.pages, vec![2, 1]);
        assert_eq!(
            check.warnings,
            vec!["Pages were reordered to match the assignment."]
        );
        let check = check_group(&[1, 2], &swapped, None, false);
        assert_eq!(check.pages, vec![1, 2]);
        assert!(check.out_of_order && check.warnings.is_empty());

        let twice = scores(&[Some(1), Some(1)], 2);
        assert_eq!(
            check_group(&[1, 2], &twice, None, true).warnings,
            vec![
                "Scan pages 1 and 2 both look like page 1 of the assignment.",
                "No scan page looks like page 2 of the assignment.",
            ]
        );
        // Pages students keep are not missed.
        let kept = scores(&[Some(1), Some(2)], 3);
        assert_eq!(
            check_group(&[1, 2], &kept, None, true).warnings,
            vec!["No scan page looks like page 3 of the assignment."]
        );
        assert!(
            check_group(&[1, 2], &kept, Some(2), true)
                .warnings
                .is_empty()
        );
        // One version and a page not recognised: nothing is judged.
        let unsure = scores(&[Some(1), None], 2);
        assert!(
            check_group(&[1, 2], &unsure, None, true)
                .warnings
                .is_empty()
        );
    }

    #[test]
    fn mixed_versions_are_named() {
        let mixed = in_version(&[
            (1, "A", &[200, 0]),
            (1, "B", &[10, 0]),
            (2, "A", &[0, 10]),
            (2, "B", &[0, 200]),
        ]);
        let check = check_group(&[1, 2], &mixed, None, true);
        assert_eq!(check.version, None);
        assert_eq!(
            check.warnings,
            vec![
                "Pages come from different versions: scan page 1 is Version A, scan page 2 is Version B."
            ]
        );
        let mostly = in_version(&[
            (1, "A", &[400, 0]),
            (1, "B", &[10, 0]),
            (2, "A", &[0, 10]),
            (2, "B", &[0, 100]),
        ]);
        assert_eq!(
            check_group(&[1, 2], &mostly, None, true).warnings,
            vec![
                "Scan page 2 looks like Version B, not Version A.",
                "No scan page looks like page 2 of Version A.",
            ]
        );
    }

    #[test]
    fn own_paper_is_a_paper_where_no_page_is_recognised() {
        assert!(nothing_recognised(&[1, 2], &scores(&[None, None], 3)));
        assert!(!nothing_recognised(&[1, 2], &scores(&[None, Some(2)], 3)));
        // Never compared, for example because the assignment has no template.
        assert!(!nothing_recognised(&[1], &TemplateScores::new()));
        assert!(!nothing_recognised(&[], &TemplateScores::new()));
    }

    #[test]
    fn pages_are_shown_with_what_they_match() {
        let found = page_matches(&scores(&[Some(2), None], 2));
        assert_eq!(found[&1].version.as_deref(), Some(""));
        assert_eq!(found[&1].printed_page, Some(2));
        assert_eq!(found[&2].version.as_deref(), Some(""));
        assert_eq!(found[&2].printed_page, None);
    }

    #[test]
    fn a_paper_missing_a_page_is_read_by_its_printed_pages() {
        let lookup = PageLookup::new(&[Some(1), Some(3)], 2, 3);
        assert_eq!(lookup.pdf_page(3), Some(2));
        assert_eq!(lookup.pdf_page(2), None);
        assert_eq!(lookup.printed_pages(), vec![1, 3]);
        assert!(lookup.extra_pages(3).is_empty());
        // Not all known: by position, and what is past the template is extra.
        let lookup = PageLookup::new(&[Some(1), None, None], 3, 2);
        assert_eq!(lookup.pdf_page(2), Some(2));
        assert_eq!(lookup.pdf_page(4), None);
        assert!(lookup.printed_pages().is_empty());
        assert_eq!(lookup.extra_pages(2), vec![3]);
    }

    #[test]
    fn a_wrong_length_is_flagged() {
        assert!(submission_warnings(3, None).is_empty());
        assert!(submission_warnings(3, Some(3)).is_empty());
        assert!(submission_warnings(1, Some(3))[0].contains("1 of 3 expected pages; 2 page(s)"));
        assert!(submission_warnings(4, Some(3))[0].contains("4 pages for 3 expected"));
    }
}
