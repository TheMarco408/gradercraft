//! Rubric scoring primitives.

use serde::{Deserialize, Serialize};

pub const EPSILON: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoringMode {
    PositiveAwards,
    NegativeDeductions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RubricOptionKind {
    Correct,
    Partial,
    Incorrect,
    Bonus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RubricSelectionMode {
    Exclusive,
    Checklist,
}

pub fn clamp_points(points: f64, max_points: f64) -> f64 {
    0.0_f64.max(points.min(max_points))
}

pub fn rubric_scoring_mode(points_values: &[f64]) -> ScoringMode {
    let has_positive = points_values.iter().any(|v| *v > EPSILON);
    let has_negative = points_values.iter().any(|v| *v < -EPSILON);
    if has_negative {
        ScoringMode::NegativeDeductions
    } else if has_positive {
        ScoringMode::PositiveAwards
    } else {
        ScoringMode::NegativeDeductions
    }
}

pub fn rubric_uses_positive_awards(points_values: &[f64]) -> bool {
    rubric_scoring_mode(points_values) == ScoringMode::PositiveAwards
}

pub fn awarded_points_for_rubric_selection(
    possible_points: f64,
    selected_points_values: &[f64],
    rubric_points_values: &[f64],
    bonus_points_values: &[f64],
) -> f64 {
    let selected_total: f64 = selected_points_values.iter().sum();
    let base_score = if rubric_uses_positive_awards(rubric_points_values) {
        clamp_points(selected_total, possible_points)
    } else {
        clamp_points(possible_points + selected_total, possible_points)
    };
    base_score + bonus_points_values.iter().sum::<f64>()
}

pub fn score_adjustment_for_rubric_selection(
    possible_points: f64,
    selected_points_values: &[f64],
    rubric_points_values: &[f64],
    bonus_points_values: &[f64],
) -> f64 {
    awarded_points_for_rubric_selection(
        possible_points,
        selected_points_values,
        rubric_points_values,
        bonus_points_values,
    ) - possible_points
}

pub fn ungraded_score_adjustment(possible_points: f64, rubric_points_values: &[f64]) -> f64 {
    if rubric_uses_positive_awards(rubric_points_values) {
        -possible_points
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_deduction_rubric_starts_from_full_credit() {
        let values = [0.0, -3.0, -7.0, -10.0];
        assert_eq!(
            rubric_scoring_mode(&values),
            ScoringMode::NegativeDeductions
        );
        assert_eq!(
            awarded_points_for_rubric_selection(10.0, &[-3.0, -4.0], &values, &[]),
            3.0
        );
        assert_eq!(
            score_adjustment_for_rubric_selection(10.0, &[-3.0], &values, &[]),
            -3.0
        );
        assert_eq!(ungraded_score_adjustment(10.0, &values), 0.0);
    }

    #[test]
    fn positive_award_rubric_starts_from_zero_credit() {
        let values = [10.0, 7.0, 3.0, 0.0];
        assert_eq!(rubric_scoring_mode(&values), ScoringMode::PositiveAwards);
        assert_eq!(
            awarded_points_for_rubric_selection(10.0, &[7.0, 3.0], &values, &[]),
            10.0
        );
        assert_eq!(
            score_adjustment_for_rubric_selection(10.0, &[7.0], &values, &[]),
            -3.0
        );
        assert_eq!(ungraded_score_adjustment(10.0, &values), -10.0);
    }

    #[test]
    fn mixed_values_resolve_to_negative_deductions() {
        assert_eq!(
            rubric_scoring_mode(&[10.0, -3.0, 0.0]),
            ScoringMode::NegativeDeductions
        );
    }

    #[test]
    fn bonus_points_are_added_after_clamping() {
        let values = [0.0, -3.0, -10.0];
        assert_eq!(
            awarded_points_for_rubric_selection(10.0, &[-3.0], &values, &[2.0]),
            9.0
        );
        assert_eq!(
            awarded_points_for_rubric_selection(10.0, &[], &values, &[2.0]),
            12.0
        );
    }

    #[test]
    fn criteria_past_the_points_stop_at_zero_and_at_full_credit() {
        let deduct = [0.0, -3.0, -3.0, -3.0, -5.0];
        let award = [5.0, 3.0, 3.0, 3.0, 0.0];
        assert_eq!(
            awarded_points_for_rubric_selection(5.0, &[-3.0, -3.0, -3.0], &deduct, &[]),
            0.0
        );
        assert_eq!(
            awarded_points_for_rubric_selection(5.0, &[3.0, 3.0, 3.0], &award, &[]),
            5.0
        );
        assert_eq!(
            awarded_points_for_rubric_selection(5.0, &[3.0, 3.0, 3.0], &award, &[1.0]),
            6.0
        );
    }
}
