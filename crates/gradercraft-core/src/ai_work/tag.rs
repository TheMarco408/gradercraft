//! The tag an AI's grade starts with: `[AI · 92% · model (service)] why`.
//!
//! It stays until a person reviews the grade, which adds `confirmed` or, when
//! they change it, `overridden`. A student never sees it.

use crate::submissions::{Answer, GradeEdit, ScoreMode};
use regex::Regex;
use std::sync::LazyLock;

const CONFIRMED: &str = "confirmed";
const OVERRIDDEN: &str = "overridden";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AiTag {
    /// How sure the model was, in percent.
    pub confidence: Option<u32>,
    /// With the service in brackets.
    pub model: String,
    pub confirmed: bool,
    pub overridden: bool,
}

impl AiTag {
    /// The tag in a comment, and the text after it.
    pub fn find(analysis: &str) -> Option<(Self, &str)> {
        static TAG: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)\[\s*AI\b([^\]]*)\]").expect("a pattern"));
        let found = TAG.captures(analysis)?;
        let mut tag = Self::default();
        for field in found[1].split('·').map(str::trim) {
            let percent = field
                .strip_suffix('%')
                .and_then(|number| number.trim().parse().ok());
            match field.to_lowercase().as_str() {
                "" => {}
                CONFIRMED => tag.confirmed = true,
                OVERRIDDEN => tag.overridden = true,
                _ if percent.is_some() => tag.confidence = percent,
                _ if tag.model.is_empty() => tag.model = field.to_string(),
                _ => {}
            }
        }
        let end = found.get(0).map_or(0, |whole| whole.end());
        Some((tag, analysis[end..].trim()))
    }

    pub fn reviewed(&self) -> bool {
        self.confirmed || self.overridden
    }

    /// The comment: this tag, then `why`.
    pub fn with(&self, why: &str) -> String {
        let mut fields = vec!["AI".to_string()];
        fields.extend(self.confidence.map(|percent| format!("{percent}%")));
        // What would end the tag or split a field.
        let model = self.model.replace(['[', ']', '·', '\r', '\n'], " ");
        let model = model.split_whitespace().collect::<Vec<_>>().join(" ");
        if !model.is_empty() {
            fields.push(model);
        }
        if self.overridden {
            fields.push(OVERRIDDEN.into());
        } else if self.confirmed {
            fields.push(CONFIRMED.into());
        }
        format!("[{}] {}", fields.join(" · "), why.trim())
            .trim_end()
            .to_string()
    }
}

/// Whether a comment carries an AI tag that no person has reviewed yet. The
/// grade next to such a comment came from an AI or an assistant and still
/// waits for a person, however sure the AI was.
pub fn unreviewed(analysis: &str) -> bool {
    AiTag::find(analysis).is_some_and(|(tag, _)| !tag.reviewed())
}

/// A comment from an assistant as the course keeps it: always with an AI
/// tag that no person has reviewed. An assistant cannot confirm its own
/// grade, so a tag that claims a review is reset, and a comment without a
/// tag gets one naming `model`. For example "Good work." becomes
/// "[AI · assistant (x)] Good work.".
pub fn awaiting_review(analysis: &str, model: &str) -> String {
    match AiTag::find(analysis) {
        Some((tag, _)) if !tag.reviewed() => analysis.to_string(),
        Some((tag, why)) => AiTag {
            confirmed: false,
            overridden: false,
            ..tag
        }
        .with(why),
        None => AiTag {
            model: model.to_string(),
            ..AiTag::default()
        }
        .with(analysis),
    }
}

/// A comment with its AI tag marked as reviewed by a person; `None` when
/// there is nothing to review.
pub fn confirmed(analysis: &str) -> Option<String> {
    let (tag, why) = AiTag::find(analysis)?;
    (!tag.reviewed()).then(|| {
        AiTag {
            confirmed: true,
            ..tag
        }
        .with(why)
    })
}

/// A comment with its AI tag marked as changed by a person: they saved a
/// different score or other rubric items than the AI chose, so the grade
/// is now theirs. `None` when there is no tag waiting for a person. For
/// example "[AI · 92% · m] Fine." becomes "[AI · 92% · m · overridden] Fine.".
pub fn overridden(analysis: &str) -> Option<String> {
    let (tag, why) = AiTag::find(analysis)?;
    (!tag.reviewed()).then(|| {
        AiTag {
            overridden: true,
            ..tag
        }
        .with(why)
    })
}

/// The edit that approves an AI's grade as it stands, made against the
/// revisions the reviewer saw; `None` when there is nothing to approve.
pub fn approval(answer: &Answer, revision: String, context_revision: String) -> Option<GradeEdit> {
    Some(GradeEdit {
        request_id: uuid::Uuid::new_v4(),
        expected_context_revision: context_revision,
        expected_revision: revision,
        rubric_labels: answer.rubric_labels.clone(),
        analysis: confirmed(&answer.analysis)?,
        score_mode: answer.score_mode,
        points_awarded: answer
            .points_awarded
            .filter(|_| answer.score_mode == ScoreMode::Manual),
        confirm_assigned: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_written_found_and_confirmed_once() {
        let tag = AiTag {
            confidence: Some(92),
            model: "m-1 (anthropic)".into(),
            ..AiTag::default()
        };
        let text = tag.with(" Forgot the units. ");
        assert_eq!(text, "[AI · 92% · m-1 (anthropic)] Forgot the units.");
        assert_eq!(AiTag::find(&text), Some((tag, "Forgot the units.")));
        let reviewed = confirmed(&text).unwrap();
        assert_eq!(
            reviewed,
            "[AI · 92% · m-1 (anthropic) · confirmed] Forgot the units."
        );
        assert_eq!(confirmed(&reviewed), None);
        assert_eq!(confirmed("Said [airily]."), None);
    }

    #[test]
    fn a_tag_is_marked_overridden_once() {
        let waiting = "[AI · 92% · m-1 (anthropic)] Forgot the units.";
        let changed = overridden(waiting).unwrap();
        assert_eq!(
            changed,
            "[AI · 92% · m-1 (anthropic) · overridden] Forgot the units."
        );
        assert!(!unreviewed(&changed));
        // Already reviewed, or never from an AI: nothing to mark.
        assert_eq!(overridden(&changed), None);
        assert_eq!(overridden(&confirmed(waiting).unwrap()), None);
        assert_eq!(overridden("Written by a person."), None);
    }

    #[test]
    fn an_assistants_comment_always_waits_for_a_person() {
        let waiting = "[AI · 80% · m] Fine.";
        assert!(unreviewed(waiting));
        assert_eq!(awaiting_review(waiting, "x"), waiting);
        let claimed = awaiting_review("[AI · 80% · m · confirmed] Fine.", "x");
        assert_eq!(claimed, waiting);
        let plain = awaiting_review(" Good work. ", "assistant (x)");
        assert_eq!(plain, "[AI · assistant (x)] Good work.");
        assert!(unreviewed(&plain) && unreviewed(&awaiting_review("", "x")));
        assert!(!unreviewed(&confirmed(waiting).unwrap()));
        assert!(!unreviewed("Written by a person."));
    }
}
