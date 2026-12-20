//! Balance an assignment's points to a target total.
//!
//! The teacher picks a total such as 100. Each question that is not pinned
//! gets new points, either in proportion to what it was worth
//! ([`BalanceMode::Proportional`]) or an equal share ([`BalanceMode::Even`]).
//! A question with parts gets its share split over its parts in proportion
//! to their points.
//!
//! Points are rounded to a step (half a point), and the largest-remainder
//! method makes the rounded points add up to the target exactly. The
//! arithmetic uses exact fractions, so a step of a third
//! works the same way later. Fractions are kept in `i128`; points
//! so large or so finely split that they do not fit are refused with a
//! message instead of being balanced wrongly.

use std::cmp::Ordering;

use serde::Deserialize;

use super::text::format_g;

/// How the free points are shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BalanceMode {
    /// In proportion to what each question was worth.
    #[default]
    Proportional,
    /// An equal share each.
    Even,
}

/// A question's points, its parts' points (empty without parts), and whether
/// the teacher pinned it so it keeps its points.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuestionPoints {
    pub points: f64,
    pub parts: Vec<f64>,
    pub pinned: bool,
}

impl QuestionPoints {
    /// What the question is worth: its parts' sum, or its own points.
    pub fn total(&self) -> f64 {
        if self.parts.is_empty() {
            self.points
        } else {
            self.parts.iter().sum()
        }
    }
}

/// The target cannot be reached; the message says why, for the teacher.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PointsBalanceError(pub String);

const TOO_LARGE: &str = "These points are too large or too finely split to balance. \
     Use whole or half points.";

fn too_large() -> PointsBalanceError {
    PointsBalanceError(TOO_LARGE.into())
}

/// An exact fraction in lowest terms with a positive denominator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Frac {
    n: i128,
    d: i128,
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Frac {
    const ZERO: Frac = Frac { n: 0, d: 1 };

    fn new(n: i128, d: i128) -> Option<Frac> {
        if d == 0 {
            return None;
        }
        let g = gcd(n, d).max(1);
        let (n, d) = (n / g, d / g);
        if d < 0 {
            Some(Frac {
                n: n.checked_neg()?,
                d: d.checked_neg()?,
            })
        } else {
            Some(Frac { n, d })
        }
    }

    fn int(n: i128) -> Frac {
        Frac { n, d: 1 }
    }

    fn add(self, o: Frac) -> Option<Frac> {
        let g = gcd(self.d, o.d);
        let left = self.n.checked_mul(o.d / g)?;
        let right = o.n.checked_mul(self.d / g)?;
        Frac::new(left.checked_add(right)?, (self.d / g).checked_mul(o.d)?)
    }

    fn sub(self, o: Frac) -> Option<Frac> {
        self.add(Frac { n: -o.n, d: o.d })
    }

    fn mul(self, o: Frac) -> Option<Frac> {
        let g1 = gcd(self.n, o.d).max(1);
        let g2 = gcd(o.n, self.d).max(1);
        Frac::new(
            (self.n / g1).checked_mul(o.n / g2)?,
            (self.d / g2).checked_mul(o.d / g1)?,
        )
    }

    fn div(self, o: Frac) -> Option<Frac> {
        if o.n == 0 {
            return None;
        }
        self.mul(Frac { n: o.d, d: o.n })
    }

    /// The fraction rounded down, also when it is negative.
    fn floor(self) -> i128 {
        self.n.div_euclid(self.d)
    }

    /// Whether this is a whole multiple of `step`.
    fn is_multiple_of(self, step: Frac) -> Option<bool> {
        let quotient = self.div(step)?;
        Some(quotient.d == 1)
    }

    fn cmp_exact(self, o: Frac) -> Option<Ordering> {
        let left = self.n.checked_mul(o.d)?;
        let right = o.n.checked_mul(self.d)?;
        Some(left.cmp(&right))
    }

    fn to_f64(self) -> f64 {
        self.n as f64 / self.d as f64
    }

    /// The closest fraction with a denominator of at most 10,000: turns float
    /// noise such as `0.1` back into the intended value. `None` for values
    /// that do not fit (not finite, or at least 2^100).
    pub(crate) fn from_f64(value: f64) -> Option<Frac> {
        exact(value).map(|f| f.limit_denominator(10_000))
    }

    /// The closest fraction whose denominator is at most `max`, found with
    /// continued fractions.
    fn limit_denominator(self, max: i128) -> Frac {
        if self.d <= max {
            return self;
        }
        let (mut p0, mut q0, mut p1, mut q1) = (0i128, 1i128, 1i128, 0i128);
        let (mut n, mut d) = (self.n, self.d);
        loop {
            let a = n.div_euclid(d);
            let q2 = q0 + a * q1;
            if q2 > max {
                break;
            }
            (p0, q0, p1, q1) = (p1, q1, p0 + a * p1, q2);
            (n, d) = (d, n - a * d);
        }
        let k = (max - q0).div_euclid(q1);
        // A product too large for i128 is certainly above `self.d`.
        let bound = d.checked_mul(2).and_then(|x| x.checked_mul(q0 + k * q1));
        if bound.is_some_and(|bound| bound <= self.d) {
            Frac { n: p1, d: q1 }
        } else {
            Frac {
                n: p0 + k * p1,
                d: q0 + k * q1,
            }
        }
    }
}

/// The exact value of a finite float as a fraction, or `None` if it is not
/// finite or too large. Values below 2^-74 (whose nearest fraction with a
/// denominator up to 10,000 is 0) become 0.
fn exact(value: f64) -> Option<Frac> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some(Frac::ZERO);
    }
    let bits = value.to_bits();
    let negative = bits >> 63 == 1;
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    let (mut mantissa, mut exponent) = if biased == 0 {
        (fraction, -1074)
    } else {
        (fraction | (1u64 << 52), biased - 1075)
    };
    let zeros = mantissa.trailing_zeros().min(63) as i32;
    mantissa >>= zeros;
    exponent += zeros;
    let mantissa = mantissa as i128;
    let magnitude = if exponent >= 0 {
        if exponent > 46 {
            return None;
        }
        Frac::int(mantissa.checked_shl(exponent as u32)?)
    } else if -exponent > 126 {
        Frac::ZERO
    } else {
        Frac::new(mantissa, 1i128 << (-exponent) as u32)?
    };
    Some(if negative {
        Frac {
            n: -magnitude.n,
            d: magnitude.d,
        }
    } else {
        magnitude
    })
}

fn format_frac(value: Frac) -> String {
    format_g(value.to_f64())
}

/// `total_steps` whole steps shared by `weights`, largest remainder first.
///
/// Equal weights when every weight is zero. Ties go to the earlier item, so
/// the result depends on nothing but the order given.
fn split(total_steps: i128, weights: &[Frac]) -> Option<Vec<i128>> {
    if weights.is_empty() {
        return Some(Vec::new());
    }
    let mut weight_sum = Frac::ZERO;
    for weight in weights {
        weight_sum = weight_sum.add(*weight)?;
    }
    let equal;
    let weights = if weight_sum.n <= 0 {
        equal = vec![Frac::int(1); weights.len()];
        weight_sum = Frac::int(weights.len() as i128);
        &equal
    } else {
        weights
    };
    let total = Frac::int(total_steps);
    let mut quotas = Vec::with_capacity(weights.len());
    for weight in weights {
        quotas.push(total.mul(*weight)?.div(weight_sum)?);
    }
    let mut shares: Vec<i128> = quotas.iter().map(|quota| quota.floor()).collect();
    let mut remainders = Vec::with_capacity(quotas.len());
    for (quota, share) in quotas.iter().zip(&shares) {
        remainders.push(quota.sub(Frac::int(*share))?);
    }
    // Every remainder is below one with a denominator dividing weight_sum's
    // numerator times the weights' denominators; compare them exactly.
    let mut order: Vec<usize> = (0..quotas.len()).collect();
    let mut failed = false;
    order.sort_by(|&a, &b| match remainders[b].cmp_exact(remainders[a]) {
        Some(Ordering::Equal) => a.cmp(&b),
        Some(ordering) => ordering,
        None => {
            failed = true;
            a.cmp(&b)
        }
    });
    if failed {
        return None;
    }
    let leftover = total_steps - shares.iter().sum::<i128>();
    for index in order.into_iter().take(leftover.max(0) as usize) {
        shares[index] += 1;
    }
    Some(shares)
}

/// Like [`split`], but each share is at least its floor.
///
/// Shares are split by weight first, so proportions that round cleanly stay
/// exact. A share below its floor is raised, taking steps one by one from
/// the share with the most to spare (the earlier one on a tie). The floors
/// must add up to at most `total_steps`.
fn split_with_floor(total_steps: i128, weights: &[Frac], floors: &[i128]) -> Option<Vec<i128>> {
    let mut shares = split(total_steps, weights)?;
    for index in 0..floors.len() {
        while shares[index] < floors[index] {
            let donor = (0..shares.len())
                .filter(|&i| shares[i] > floors[i])
                // `max_by_key` keeps the last of equals; reverse the index so
                // the earliest wins.
                .max_by_key(|&i| (shares[i] - floors[i], std::cmp::Reverse(i)))?;
            shares[donor] -= 1;
            shares[index] += 1;
        }
    }
    Some(shares)
}

/// The questions with points that add up to `target`, in steps of half a
/// point.
///
/// Pinned questions are returned unchanged. Every question and part that
/// changes gets at least one step, so nothing ends up worth zero.
pub fn balance_points(
    questions: &[QuestionPoints],
    target: f64,
    mode: BalanceMode,
) -> Result<Vec<QuestionPoints>, PointsBalanceError> {
    balance_points_by(questions, target, mode, Frac { n: 1, d: 2 })
}

pub(crate) fn balance_points_by(
    questions: &[QuestionPoints],
    target: f64,
    mode: BalanceMode,
    step: Frac,
) -> Result<Vec<QuestionPoints>, PointsBalanceError> {
    let fail = |message: String| Err(PointsBalanceError(message));
    let target = Frac::from_f64(target).ok_or_else(too_large)?;
    if target.n <= 0 {
        return fail("Choose a total above zero.".into());
    }
    if !target.is_multiple_of(step).ok_or_else(too_large)? {
        return fail(format!(
            "The total must be a multiple of {} points.",
            format_frac(step)
        ));
    }
    if questions.is_empty() {
        return fail("There are no questions to give points to.".into());
    }

    let free: Vec<usize> = (0..questions.len())
        .filter(|&i| !questions[i].pinned)
        .collect();
    let mut pinned_total = Frac::ZERO;
    for question in questions.iter().filter(|q| q.pinned) {
        let total = Frac::from_f64(question.total()).ok_or_else(too_large)?;
        pinned_total = pinned_total.add(total).ok_or_else(too_large)?;
    }
    let remaining = target.sub(pinned_total).ok_or_else(too_large)?;
    if free.is_empty() {
        if remaining.n == 0 {
            return Ok(questions.to_vec());
        }
        return fail("Every question is pinned. Unpin a question so its points can change.".into());
    }
    if remaining.n <= 0 {
        return fail(format!(
            "The pinned questions are already worth {} points. \
             Choose a larger total or unpin a question.",
            format_frac(pinned_total)
        ));
    }
    if !remaining.is_multiple_of(step).ok_or_else(too_large)? {
        return fail(format!(
            "After the pinned questions, {} points are left, which is not a multiple of {}. \
             Change the total or a pinned question.",
            format_frac(remaining),
            format_frac(step)
        ));
    }

    // Each free question needs a step for itself, or one per part.
    let least: Vec<i128> = free
        .iter()
        .map(|&i| questions[i].parts.len().max(1) as i128)
        .collect();
    let needed: i128 = least.iter().sum();
    let remaining_steps = remaining.div(step).ok_or_else(too_large)?.floor();
    if remaining_steps < needed {
        return fail(format!(
            "{} points is too few for {needed} questions and parts: \
             each needs at least {}. Choose a larger total.",
            format_frac(remaining),
            format_frac(step)
        ));
    }

    let weights: Vec<Frac> = match mode {
        BalanceMode::Even => vec![Frac::int(1); free.len()],
        BalanceMode::Proportional => free
            .iter()
            .map(|&i| Frac::from_f64(questions[i].total()).ok_or_else(too_large))
            .collect::<Result<_, _>>()?,
    };
    let shares = split_with_floor(remaining_steps, &weights, &least).ok_or_else(too_large)?;

    let mut result = questions.to_vec();
    for (slot, &index) in free.iter().enumerate() {
        let question = &questions[index];
        let steps = shares[slot];
        if question.parts.is_empty() {
            let points = Frac::int(steps).mul(step).ok_or_else(too_large)?;
            result[index].points = points.to_f64();
            continue;
        }
        let part_weights: Vec<Frac> = question
            .parts
            .iter()
            .map(|part| Frac::from_f64(*part).ok_or_else(too_large))
            .collect::<Result<_, _>>()?;
        let part_steps = split_with_floor(steps, &part_weights, &vec![1; question.parts.len()])
            .ok_or_else(too_large)?;
        let parts: Vec<f64> = part_steps
            .iter()
            .map(|count| Frac::int(*count).mul(step).map(Frac::to_f64))
            .collect::<Option<_>>()
            .ok_or_else(too_large)?;
        result[index].points = parts.iter().sum();
        result[index].parts = parts;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(points: f64) -> QuestionPoints {
        QuestionPoints {
            points,
            ..Default::default()
        }
    }

    fn balanced(questions: &[QuestionPoints], target: f64) -> Vec<f64> {
        balance_points(questions, target, BalanceMode::Proportional)
            .unwrap()
            .iter()
            .map(|q| q.points)
            .collect()
    }

    #[test]
    fn proportions_that_round_cleanly_stay_exact() {
        assert_eq!(
            balanced(&[q(10.0), q(20.0), q(70.0)], 200.0),
            [20.0, 40.0, 140.0]
        );
    }

    #[test]
    fn rounds_to_half_points_and_sums_exactly() {
        let points = balanced(&vec![q(5.0); 7], 100.0);
        assert_eq!(points.iter().sum::<f64>(), 100.0);
        assert!(points.iter().all(|p| (p * 2.0).fract() == 0.0));
        let mut distinct = points.clone();
        distinct.sort_by(|a, b| a.partial_cmp(b).unwrap());
        distinct.dedup();
        assert_eq!(distinct, [14.0, 14.5]);
    }

    #[test]
    fn ties_go_to_earlier_questions() {
        assert_eq!(balanced(&vec![q(1.0); 3], 10.0), [3.5, 3.5, 3.0]);
    }

    #[test]
    fn even_mode_ignores_current_points() {
        let result = balance_points(&[q(2.0), q(8.0), q(10.0)], 30.0, BalanceMode::Even).unwrap();
        let points: Vec<f64> = result.iter().map(|q| q.points).collect();
        assert_eq!(points, [10.0, 10.0, 10.0]);
    }

    #[test]
    fn pinned_questions_keep_their_points() {
        let pinned = QuestionPoints {
            points: 25.0,
            pinned: true,
            ..Default::default()
        };
        let result = balance_points(
            &[pinned.clone(), q(5.0), q(15.0)],
            100.0,
            BalanceMode::Proportional,
        )
        .unwrap();
        // 75 left: exactly 18.75 and 56.25; the tie on rounding goes to the earlier one.
        let points: Vec<f64> = result.iter().map(|q| q.points).collect();
        assert_eq!(points, [25.0, 19.0, 56.0]);
        assert_eq!(result[0], pinned);
    }

    #[test]
    fn parts_are_scaled_within_their_question() {
        let parts = QuestionPoints {
            points: 10.0,
            parts: vec![4.0, 6.0],
            pinned: false,
        };
        let result = balance_points(&[parts, q(10.0)], 40.0, BalanceMode::Proportional).unwrap();
        assert_eq!(result[0].parts, [8.0, 12.0]);
        assert_eq!(result[0].points, 20.0);
        assert_eq!(result[1].points, 20.0);
    }

    #[test]
    fn nothing_rounds_to_zero() {
        let parts = QuestionPoints {
            points: 1.0,
            parts: vec![0.0, 1.0],
            pinned: false,
        };
        let result =
            balance_points(&[q(1.0), q(1000.0), parts], 10.0, BalanceMode::Proportional).unwrap();
        assert!(result.iter().all(|q| q.points > 0.0));
        assert!(result[2].parts.iter().all(|p| *p > 0.0));
        assert_eq!(result.iter().map(|q| q.points).sum::<f64>(), 10.0);
    }

    #[test]
    fn all_zero_points_are_shared_evenly() {
        assert_eq!(balanced(&[q(0.0), q(0.0)], 9.0), [4.5, 4.5]);
    }

    #[test]
    fn a_step_of_a_third_works_later() {
        let result = balance_points_by(
            &vec![q(1.0); 3],
            100.0,
            BalanceMode::Proportional,
            Frac { n: 1, d: 3 },
        )
        .unwrap();
        for question in result {
            let back = exact(question.points).unwrap().limit_denominator(3);
            assert_eq!(back, Frac { n: 100, d: 3 });
        }
    }

    #[test]
    fn all_pinned_matching_target_is_unchanged() {
        let pinned = QuestionPoints {
            points: 50.0,
            pinned: true,
            ..Default::default()
        };
        let questions = vec![pinned.clone(), pinned];
        assert_eq!(
            balance_points(&questions, 100.0, BalanceMode::Proportional).unwrap(),
            questions
        );
    }

    #[test]
    fn refusals_explain_why() {
        let pinned60 = QuestionPoints {
            points: 60.0,
            pinned: true,
            ..Default::default()
        };
        let three_parts = QuestionPoints {
            points: 5.0,
            parts: vec![1.0, 1.0, 1.0],
            pinned: false,
        };
        let cases: Vec<(Vec<QuestionPoints>, f64, &str)> = vec![
            (vec![q(5.0)], 0.0, "above zero"),
            (vec![q(5.0)], 10.25, "multiple of 0.5"),
            (vec![], 100.0, "no questions"),
            (vec![pinned60.clone(), q(5.0)], 50.0, "already worth 60"),
            (vec![pinned60], 100.0, "Every question is pinned"),
            (vec![q(5.0); 3], 1.0, "too few"),
            (vec![three_parts], 1.0, "too few"),
        ];
        for (questions, target, message) in cases {
            let error = balance_points(&questions, target, BalanceMode::Proportional).unwrap_err();
            assert!(
                error.0.contains(message),
                "{target}: {:?} lacks {message:?}",
                error.0
            );
        }
    }

    #[test]
    fn float_noise_is_read_as_the_intended_fraction() {
        assert_eq!(Frac::from_f64(0.1), Some(Frac { n: 1, d: 10 }));
        assert_eq!(Frac::from_f64(2.5), Some(Frac { n: 5, d: 2 }));
        assert_eq!(Frac::from_f64(1.0 / 3.0), Some(Frac { n: 1, d: 3 }));
        assert_eq!(Frac::from_f64(1e-300), Some(Frac::ZERO));
        assert_eq!(Frac::from_f64(f64::INFINITY), None);
        assert_eq!(Frac::from_f64(1e40), None);
    }

    #[test]
    fn huge_points_are_refused_not_balanced_wrongly() {
        let error = balance_points(&[q(1e300), q(1.0)], 10.0, BalanceMode::Proportional);
        assert_eq!(error.unwrap_err().0, TOO_LARGE);
    }
}
