//! Grading progress and score statistics of an assignment.

use crate::assignments::{AssignmentError, source};
use crate::course::{Course, Submission};
use crate::qa::media::render_code;
use crate::qa::{QaCode, QaDocument, QaQuestion, parse_qa_markdown};
use serde::Serialize;
use std::collections::BTreeMap;

/// One bar of a score histogram.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScoreBucket {
    pub label: String,
    pub count: u32,
}

/// The contract's `QuestionStatistics`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QuestionStatistics {
    pub question_id: String,
    pub possible_points: f64,
    pub total_submissions: usize,
    pub graded_count: usize,
    pub ungraded_count: usize,
    pub average: Option<f64>,
    pub median: Option<f64>,
    pub std_dev: Option<f64>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub q1: Option<f64>,
    pub q3: Option<f64>,
    pub average_percent: Option<f64>,
    pub full_credit_count: usize,
    pub zero_score_count: usize,
    pub buckets: Vec<ScoreBucket>,
}

/// The contract's `AssignmentQuestionStatistics`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AssignmentQuestionStatistics {
    pub prompt: String,
    pub parent_id: Option<String>,
    pub parent_prompt: Option<String>,
    pub submission_id: Option<i64>,
    pub scores: QuestionStatistics,
}

/// The contract's `AssignmentVersionStatistics`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AssignmentVersionStatistics {
    pub version: Option<String>,
    pub scores: QuestionStatistics,
    pub partial_count: usize,
    pub ungraded_count: usize,
    pub questions: Vec<AssignmentQuestionStatistics>,
}

/// The contract's `AssignmentSummary`: an assignment's grading progress.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AssignmentSummary {
    pub id: String,
    pub title: String,
    /// `None` when versions differ in question count or points.
    pub question_count: Option<usize>,
    pub possible_points: Option<f64>,
    pub version_count: usize,
    pub submission_count: usize,
    pub graded_submission_count: usize,
    pub response_count: usize,
    pub graded_response_count: usize,
    pub average_percent: Option<f64>,
}

const PERCENT_BUCKETS: [(&str, f64, Option<f64>); 6] = [
    ("0-20%", 0.0, Some(20.0)),
    ("20-40%", 20.0, Some(40.0)),
    ("40-60%", 40.0, Some(60.0)),
    ("60-80%", 60.0, Some(80.0)),
    ("80-100%", 80.0, Some(100.0)),
    ("100%+", 100.0, None),
];

/// The sum of `values`, with the rounding error of each step carried along
/// (Kahan-style summation, close enough for a mean).
fn exact_sum(values: &[f64]) -> f64 {
    let mut sum = 0.0_f64;
    let mut carry = 0.0_f64;
    for &value in values {
        let next = sum + value;
        if sum.abs() >= value.abs() {
            carry += (sum - next) + value;
        } else {
            carry += (value - next) + sum;
        }
        sum = next;
    }
    sum + carry
}

fn mean(values: &[f64]) -> f64 {
    exact_sum(values) / values.len() as f64
}

/// The median of already sorted, non-empty values.
fn median_sorted(sorted: &[f64]) -> f64 {
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    }
}

fn quartiles(sorted: &[f64]) -> (f64, f64) {
    if sorted.len() == 1 {
        return (sorted[0], sorted[0]);
    }
    let middle = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (
            median_sorted(&sorted[..middle]),
            median_sorted(&sorted[middle..]),
        )
    } else {
        (
            median_sorted(&sorted[..=middle]),
            median_sorted(&sorted[middle..]),
        )
    }
}

fn empty_buckets(possible_points: f64) -> Vec<ScoreBucket> {
    if possible_points > 0.0 {
        PERCENT_BUCKETS
            .iter()
            .map(|(label, _, _)| ScoreBucket {
                label: (*label).to_string(),
                count: 0,
            })
            .collect()
    } else {
        Vec::new()
    }
}

fn score_buckets(scores: &[f64], possible_points: f64) -> Vec<ScoreBucket> {
    if possible_points <= 0.0 {
        let mut counts: Vec<(f64, u32)> = Vec::new();
        for &score in scores {
            match counts.iter_mut().find(|(value, _)| *value == score) {
                Some((_, count)) => *count += 1,
                None => counts.push((score, 1)),
            }
        }
        counts.sort_by(|a, b| a.0.total_cmp(&b.0));
        return counts
            .into_iter()
            .map(|(score, count)| ScoreBucket {
                label: format!("{score:.1}"),
                count,
            })
            .collect();
    }
    let mut buckets = empty_buckets(possible_points);
    for &score in scores {
        let percent = (score / possible_points * 100.0).max(0.0);
        let found = PERCENT_BUCKETS
            .iter()
            .position(|(_, lower, upper)| percent >= *lower && upper.is_none_or(|u| percent < u));
        if let Some(index) = found {
            buckets[index].count += 1;
        }
    }
    buckets
}

/// The statistics of one question's (or a total's) graded `scores`.
pub fn statistics_from_scores(
    question_id: &str,
    scores: &[f64],
    possible_points: f64,
    total_submissions: usize,
) -> QuestionStatistics {
    let graded_count = scores.len();
    let ungraded_count = total_submissions.saturating_sub(graded_count);
    if scores.is_empty() {
        return QuestionStatistics {
            question_id: question_id.to_string(),
            possible_points,
            total_submissions,
            graded_count: 0,
            ungraded_count,
            average: None,
            median: None,
            std_dev: None,
            minimum: None,
            maximum: None,
            q1: None,
            q3: None,
            average_percent: None,
            full_credit_count: 0,
            zero_score_count: 0,
            buckets: empty_buckets(possible_points),
        };
    }
    let average = mean(scores);
    let mut sorted = scores.to_vec();
    sorted.sort_by(f64::total_cmp);
    let (q1, q3) = quartiles(&sorted);
    let std_dev = if scores.len() > 1 {
        let squares: Vec<f64> = scores
            .iter()
            .map(|s| (s - average) * (s - average))
            .collect();
        mean(&squares).sqrt()
    } else {
        0.0
    };
    QuestionStatistics {
        question_id: question_id.to_string(),
        possible_points,
        total_submissions,
        graded_count,
        ungraded_count,
        average: Some(average),
        median: Some(median_sorted(&sorted)),
        std_dev: Some(std_dev),
        minimum: sorted.first().copied(),
        maximum: sorted.last().copied(),
        q1: Some(q1),
        q3: Some(q3),
        average_percent: (possible_points > 0.0).then_some(average / possible_points * 100.0),
        full_credit_count: if possible_points > 0.0 {
            scores.iter().filter(|s| **s >= possible_points).count()
        } else {
            0
        },
        zero_score_count: scores.iter().filter(|s| **s == 0.0).count(),
        buckets: score_buckets(scores, possible_points),
    }
}

/// A graded question or part, as grading sees it.
struct Context<'a> {
    id: &'a str,
    prompt: String,
    points: f64,
    parent: Option<&'a QaQuestion>,
}

/// The prompt a grader reads: its text, then the code it shows as Markdown
/// code blocks (a part's question's code first).
fn prompt_with_code(prompt: &str, inherited: Option<&QaCode>, own: Option<&QaCode>) -> String {
    let blocks: Vec<String> = [inherited, own]
        .into_iter()
        .flatten()
        .map(|code| render_code(code).join("\n"))
        .collect();
    if blocks.is_empty() {
        return prompt.to_string();
    }
    let mut pieces = Vec::new();
    if !prompt.is_empty() {
        pieces.push(prompt.to_string());
    }
    pieces.extend(blocks);
    pieces.join("\n\n")
}

/// Each multipart question's graded parts, as local grading does.
fn contexts(questions: &[QaQuestion]) -> Vec<Context<'_>> {
    let mut found = Vec::new();
    for parent in questions {
        if parent.subquestions.is_empty() {
            found.push(Context {
                id: &parent.id,
                prompt: prompt_with_code(&parent.prompt, None, parent.code.as_ref()),
                points: parent.points.value(),
                parent: None,
            });
        }
        for part in &parent.subquestions {
            found.push(Context {
                id: &part.id,
                prompt: prompt_with_code(&part.prompt, parent.code.as_ref(), part.code.as_ref()),
                points: part.points.value(),
                parent: Some(parent),
            });
        }
    }
    found
}

/// Each version's questions; `None` is the one version of a key without any.
fn version_groups(document: &QaDocument) -> Vec<(Option<&str>, &[QaQuestion])> {
    if document.version_questions.is_empty() {
        vec![(None, document.questions.as_slice())]
    } else {
        document
            .version_questions
            .iter()
            .map(|(name, questions)| (Some(name.as_str()), questions.as_slice()))
            .collect()
    }
}

fn scores_of(submission: &Submission, contexts: &[Context<'_>]) -> Vec<Option<f64>> {
    contexts
        .iter()
        .map(|c| submission.question_scores.get(c.id).copied().flatten())
        .collect()
}

/// Count grading progress with the same completeness rules as the statistics.
pub fn assignment_progress(
    id: &str,
    title: &str,
    document: &QaDocument,
    submissions: &[Submission],
) -> AssignmentSummary {
    let groups: Vec<(Option<&str>, Vec<Context<'_>>)> = version_groups(document)
        .into_iter()
        .map(|(version, questions)| (version, contexts(questions)))
        .collect();
    let mut shapes: Vec<(usize, f64)> = Vec::new();
    for (_, found) in &groups {
        let shape = (found.len(), found.iter().map(|c| c.points).sum::<f64>());
        if !shapes.contains(&shape) {
            shapes.push(shape);
        }
    }
    let (question_count, possible_points) = if shapes.len() == 1 {
        (Some(shapes[0].0), Some(shapes[0].1))
    } else {
        (None, None)
    };
    let (mut responses, mut graded_responses, mut complete) = (0, 0, 0);
    let mut percents = Vec::new();
    for submission in submissions {
        let Some((_, found)) = groups
            .iter()
            .find(|(version, _)| *version == submission.version.as_deref())
        else {
            continue;
        };
        let scores = scores_of(submission, found);
        let graded: Vec<f64> = scores.iter().flatten().copied().collect();
        responses += scores.len();
        graded_responses += graded.len();
        if graded.is_empty() || graded.len() < found.len() {
            continue;
        }
        complete += 1;
        let possible: f64 = found.iter().map(|c| c.points).sum();
        if possible != 0.0 {
            percents.push(graded.iter().sum::<f64>() / possible * 100.0);
        }
    }
    AssignmentSummary {
        id: id.to_string(),
        title: title.to_string(),
        question_count,
        possible_points,
        version_count: document.version_questions.len(),
        submission_count: submissions.len(),
        graded_submission_count: complete,
        response_count: responses,
        graded_response_count: graded_responses,
        average_percent: (!percents.is_empty()).then(|| mean(&percents)),
    }
}

/// Score statistics for each version of an assignment.
pub fn assignment_statistics(
    document: &QaDocument,
    submissions: &[Submission],
) -> Vec<AssignmentVersionStatistics> {
    let mut by_version: BTreeMap<Option<&str>, Vec<&Submission>> = BTreeMap::new();
    for submission in submissions {
        by_version
            .entry(submission.version.as_deref())
            .or_default()
            .push(submission);
    }
    let mut reports = Vec::new();
    for (version, questions) in version_groups(document) {
        let cohort = by_version.get(&version).cloned().unwrap_or_default();
        let found = contexts(questions);
        let mut totals = Vec::new();
        let mut partial_count = 0;
        for submission in &cohort {
            let scores = scores_of(submission, &found);
            let graded: Vec<f64> = scores.iter().flatten().copied().collect();
            if !graded.is_empty() && graded.len() == found.len() {
                totals.push(graded.iter().sum::<f64>());
            } else if !graded.is_empty() {
                partial_count += 1;
            }
        }
        let questions_stats = found
            .iter()
            .map(|context| {
                let scores: Vec<f64> = cohort
                    .iter()
                    .filter_map(|s| s.question_scores.get(context.id).copied().flatten())
                    .collect();
                AssignmentQuestionStatistics {
                    prompt: context.prompt.clone(),
                    parent_id: context.parent.map(|p| p.id.clone()),
                    parent_prompt: context.parent.map(|p| p.prompt.clone()),
                    submission_id: cohort.first().map(|s| s.id),
                    scores: statistics_from_scores(
                        context.id,
                        &scores,
                        context.points,
                        cohort.len(),
                    ),
                }
            })
            .collect();
        reports.push(AssignmentVersionStatistics {
            version: version.map(str::to_string),
            scores: statistics_from_scores(
                "total",
                &totals,
                found.iter().map(|c| c.points).sum(),
                cohort.len(),
            ),
            partial_count,
            ungraded_count: cohort.len() - totals.len() - partial_count,
            questions: questions_stats,
        });
    }
    reports
}

/// Every assignment's grading progress, oldest first.
pub fn assignment_summaries(course: &Course) -> Result<Vec<AssignmentSummary>, AssignmentError> {
    let mut summaries = Vec::new();
    for assignment in course.assignments()? {
        let text = source(course, &assignment.id)?;
        let document = parse_qa_markdown(&text)?;
        let submissions = course.submissions(&assignment.id)?;
        summaries.push(assignment_progress(
            &assignment.id,
            &assignment.title,
            &document,
            &submissions,
        ));
    }
    Ok(summaries)
}

/// Score statistics for each version of one assignment.
pub fn statistics(
    course: &Course,
    assignment_id: &str,
) -> Result<Vec<AssignmentVersionStatistics>, AssignmentError> {
    let document = parse_qa_markdown(&source(course, assignment_id)?)?;
    let submissions = course.submissions(assignment_id)?;
    Ok(assignment_statistics(&document, &submissions))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(id: i64, version: Option<&str>, scores: &[(&str, Option<f64>)]) -> Submission {
        Submission {
            student_name: String::new(),
            student_id: String::new(),
            id,
            version: version.map(str::to_string),
            name_image_url: None,
            id_image_url: None,
            match_percent: None,
            read_from_page: false,
            candidates: Vec::new(),
            question_scores: scores.iter().map(|(q, s)| ((*q).to_string(), *s)).collect(),
            pages_changed: Vec::new(),
            key_changed: Vec::new(),
            regrades_open: Vec::new(),
            own_paper: None,
            late: false,
        }
    }

    const KEY: &str = "---\ntitle: T\n---\n\n- (4 points) One\n  - **Correct**\n    - a\n\n- (6 points) Two\n  - **Correct**\n    - b\n";

    #[test]
    fn statistics_of_no_scores_are_empty_with_empty_buckets() {
        let stats = statistics_from_scores("q1", &[], 4.0, 3);
        assert_eq!(stats.ungraded_count, 3);
        assert_eq!(stats.average, None);
        assert_eq!(stats.buckets.len(), 6);
        assert!(stats.buckets.iter().all(|b| b.count == 0));
        assert!(statistics_from_scores("q1", &[], 0.0, 0).buckets.is_empty());
    }

    #[test]
    fn statistics_describe_the_scores() {
        let stats = statistics_from_scores("q1", &[0.0, 2.0, 4.0, 4.0], 4.0, 5);
        assert_eq!(stats.graded_count, 4);
        assert_eq!(stats.ungraded_count, 1);
        assert_eq!(stats.average, Some(2.5));
        assert_eq!(stats.median, Some(3.0));
        assert_eq!((stats.q1, stats.q3), (Some(1.0), Some(4.0)));
        assert_eq!(stats.minimum, Some(0.0));
        assert_eq!(stats.maximum, Some(4.0));
        assert_eq!(stats.average_percent, Some(62.5));
        assert_eq!((stats.full_credit_count, stats.zero_score_count), (2, 1));
        let counts: Vec<u32> = stats.buckets.iter().map(|b| b.count).collect();
        assert_eq!(counts, [1, 0, 1, 0, 0, 2]);
        let std_dev = stats.std_dev.unwrap();
        assert!((std_dev - 1.658_312_395).abs() < 1e-6, "{std_dev}");
    }

    #[test]
    fn a_question_worth_nothing_is_bucketed_by_score() {
        let stats = statistics_from_scores("q", &[1.0, 0.0, 1.0], 0.0, 3);
        let buckets: Vec<(String, u32)> = stats
            .buckets
            .into_iter()
            .map(|b| (b.label, b.count))
            .collect();
        assert_eq!(buckets, [("0.0".to_string(), 1), ("1.0".to_string(), 2)]);
        assert_eq!(stats.average_percent, None);
    }

    #[test]
    fn a_single_score_has_no_spread() {
        let stats = statistics_from_scores("q", &[3.0], 4.0, 1);
        assert_eq!(stats.std_dev, Some(0.0));
        assert_eq!((stats.q1, stats.q3), (Some(3.0), Some(3.0)));
    }

    #[test]
    fn progress_counts_complete_and_partial_papers() {
        let document = parse_qa_markdown(KEY).unwrap();
        let papers = [
            paper(1, None, &[("q1", Some(4.0)), ("q2", Some(3.0))]),
            paper(2, None, &[("q1", Some(1.0)), ("q2", None)]),
            paper(3, None, &[("q1", None), ("q2", None)]),
        ];
        let summary = assignment_progress("a", "T", &document, &papers);
        assert_eq!(summary.question_count, Some(2));
        assert_eq!(summary.possible_points, Some(10.0));
        assert_eq!(summary.version_count, 0);
        assert_eq!(summary.submission_count, 3);
        assert_eq!(summary.graded_submission_count, 1);
        assert_eq!(summary.response_count, 6);
        assert_eq!(summary.graded_response_count, 3);
        assert_eq!(summary.average_percent, Some(70.0));
    }

    #[test]
    fn progress_of_an_assignment_without_papers_is_empty() {
        let document = parse_qa_markdown(KEY).unwrap();
        let summary = assignment_progress("a", "T", &document, &[]);
        assert_eq!(summary.submission_count, 0);
        assert_eq!(summary.average_percent, None);
    }

    #[test]
    fn statistics_split_papers_into_total_partial_and_ungraded() {
        let document = parse_qa_markdown(KEY).unwrap();
        let papers = [
            paper(1, None, &[("q1", Some(4.0)), ("q2", Some(3.0))]),
            paper(2, None, &[("q1", Some(1.0)), ("q2", None)]),
            paper(3, None, &[("q1", None), ("q2", None)]),
        ];
        let reports = assignment_statistics(&document, &papers);
        assert_eq!(reports.len(), 1);
        let report = &reports[0];
        assert_eq!(report.version, None);
        assert_eq!((report.partial_count, report.ungraded_count), (1, 1));
        assert_eq!(report.scores.question_id, "total");
        assert_eq!(report.scores.graded_count, 1);
        assert_eq!(report.scores.possible_points, 10.0);
        assert_eq!(report.questions.len(), 2);
        assert_eq!(report.questions[0].submission_id, Some(1));
        assert_eq!(report.questions[0].scores.graded_count, 2);
        assert_eq!(report.questions[1].parent_id, None);
    }

    #[test]
    fn statistics_of_an_assignment_without_papers_still_list_the_questions() {
        let document = parse_qa_markdown(KEY).unwrap();
        let reports = assignment_statistics(&document, &[]);
        assert_eq!(reports[0].questions.len(), 2);
        assert_eq!(reports[0].questions[0].submission_id, None);
        assert_eq!(reports[0].scores.total_submissions, 0);
    }
}
