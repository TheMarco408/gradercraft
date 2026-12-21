//! The hand-back check on small classes: a ready one, then one example of each
//! blocking problem and each warning.

use super::*;
use crate::submissions::needs_look::tests::{Class, KEY, paper, read_as};
use crate::submissions::record_regrade_request;

/// The class of two complete, graded papers as the check sees it.
fn check(class: &Class) -> HandBackCheck {
    ready_to_hand_back(&class.course, "a").unwrap()
}

/// The reasons of a class where Ann's paper was changed by `change`.
fn with(change: impl FnOnce(&mut super::super::SubmissionDocument)) -> HandBackCheck {
    let class = Class::new(KEY);
    class.add(paper("Bo Diaz", "10002"));
    let mut changed = paper("Ann Li", "10001");
    change(&mut changed);
    class.add(changed);
    check(&class)
}

/// The problem of `reason`, which must be there.
fn problem(check: &HandBackCheck, reason: HandBackReason) -> &HandBackProblem {
    check
        .problems
        .iter()
        .find(|problem| problem.reason == reason)
        .unwrap_or_else(|| panic!("no {reason:?} in {:?}", check.problems))
}

#[test]
fn a_fully_graded_assignment_is_ready() {
    let (class, ..) = Class::graded();
    let found = check(&class);
    assert!(found.ready);
    assert_eq!(
        (found.papers, found.graded_answers, found.total_answers),
        (2, 6, 6)
    );
    assert!(found.problems.is_empty());
}

#[test]
fn an_assignment_without_papers_or_that_does_not_exist_is_not_ready() {
    let found = check(&Class::new(KEY));
    assert!(!found.ready);
    assert_eq!(found.total_answers, 0);
    assert!(matches!(
        ready_to_hand_back(&Class::new(KEY).course, "other"),
        Err(SubmissionError::NotFound(_))
    ));
}

#[test]
fn an_ungraded_answer_blocks_and_counts_its_students() {
    let found = with(|paper| {
        paper.questions[0].points_awarded = None;
        paper.questions[1].points_awarded = None;
    });
    assert!(!found.ready);
    assert_eq!((found.graded_answers, found.total_answers), (4, 6));
    let ungraded = problem(&found, HandBackReason::Ungraded);
    assert_eq!(ungraded.kind, ProblemKind::Blocking);
    assert_eq!((ungraded.count, ungraded.students), (2, 1));
    assert_eq!(ungraded.question_ids, ["q1", "q2"]);
    assert_eq!(ungraded.examples.len(), 1);
    assert_eq!(ungraded.examples[0].student_name, "Ann Li");
}

#[test]
fn each_blocking_problem_is_found() {
    let blocking = |found: HandBackCheck, reason| {
        assert!(!found.ready, "{reason:?}");
        let problem = problem(&found, reason);
        assert_eq!(problem.kind, ProblemKind::Blocking);
        assert_eq!((problem.count, problem.examples.len()), (1, 1));
    };
    blocking(
        with(|paper| paper.student_id.clear()),
        HandBackReason::NoStudentId,
    );
    blocking(
        with(|paper| paper.student_id = "10003".into()),
        HandBackReason::OffRoster,
    );

    // Without a roster, a short ID cannot be right.
    let class = Class::new(KEY);
    class.run("DELETE FROM students", &[]);
    class.add(paper("Ann Li", "12-34"));
    class.add(paper("Bo Diaz", "12-345"));
    blocking(check(&class), HandBackReason::OddStudentId);

    // The same ID written two ways is still the same ID.
    let class = Class::new(KEY);
    class.add(paper("Ann Li", "10001"));
    class.add(paper("Annie Li", " 10001 "));
    class.add(paper("Bo Diaz", "10002"));
    let found = check(&class);
    assert!(!found.ready);
    let same = problem(&found, HandBackReason::DuplicateStudentId);
    assert_eq!(same.kind, ProblemKind::Blocking);
    assert_eq!((same.count, same.students, same.examples.len()), (2, 1, 2));
    assert!(
        same.examples
            .iter()
            .all(|example| example.student_id.trim() == "10001")
    );
}

#[test]
fn each_warning_is_found_and_does_not_block() {
    let warning = |found: HandBackCheck, reason| {
        let problem = problem(&found, reason);
        assert_eq!(problem.kind, ProblemKind::Warning);
        assert_eq!(
            (problem.count, problem.examples.len()),
            (1, 1),
            "{reason:?}"
        );
        assert_eq!(
            problem.examples[0].submission_id.is_some(),
            reason != HandBackReason::NoPaper
        );
        found
    };
    assert!(
        warning(
            with(|paper| paper.name_confidence = Some(50.0)),
            HandBackReason::IdentityUnsure
        )
        .ready
    );
    assert!(
        warning(
            with(|paper| paper.questions[0].analysis = "[AI · 50% · some-model] Why".into()),
            HandBackReason::AiUnconfirmed
        )
        .ready
    );
    // An unreadable answer is also ungraded, which blocks; the warning stays.
    let unreadable = warning(
        with(|paper| read_as(paper, "-", 20.0)),
        HandBackReason::Unreadable,
    );
    assert!(!unreadable.ready);

    let (class, ann, bo) = Class::graded();
    class.run(
        "UPDATE answers SET value=json_set(value, '$.key_changed', json('true'))
         WHERE submission_id=?1 AND question_id='q2'",
        &[&ann.to_string()],
    );
    let changed = warning(check(&class), HandBackReason::KeyChanged);
    assert!(changed.ready);
    assert_eq!(
        problem(&changed, HandBackReason::KeyChanged).question_ids,
        ["q2"]
    );

    record_regrade_request(&class.course, "a", bo, "q1", "Look", None).unwrap();
    assert!(warning(check(&class), HandBackReason::RegradeOpen).ready);

    // Bo is on the roster but has no paper.
    let class = Class::new(KEY);
    class.add(paper("Ann Li", "10001"));
    let absent = warning(check(&class), HandBackReason::NoPaper);
    assert!(absent.ready);
    let text = &problem(&absent, HandBackReason::NoPaper).detail;
    assert!(text.contains("absent, not scored zero"), "{text}");
    assert_eq!(
        absent.examples_of(HandBackReason::NoPaper)[0].submission_id,
        None
    );
}

impl HandBackCheck {
    /// The examples of one problem, for the tests.
    fn examples_of(&self, reason: HandBackReason) -> &[HandBackExample] {
        &problem(self, reason).examples
    }
}

#[test]
fn problems_list_blocking_ones_first_and_name_at_most_three_papers() {
    let class = Class::new(KEY);
    for index in 0..5 {
        let mut ungraded = paper(&format!("Student {index}"), &format!("2000{index}"));
        ungraded.questions[0].points_awarded = None;
        class.add(ungraded);
    }
    let found = check(&class);
    let kinds: Vec<_> = found.problems.iter().map(|problem| problem.kind).collect();
    let mut sorted = kinds.clone();
    sorted.sort_by_key(|kind| *kind == ProblemKind::Warning);
    assert_eq!(kinds, sorted);
    let ungraded = problem(&found, HandBackReason::Ungraded);
    assert_eq!((ungraded.count, ungraded.students), (5, 5));
    assert_eq!((ungraded.examples.len(), ungraded.more), (3, 2));
    let numbers: Vec<_> = ungraded
        .examples
        .iter()
        .map(|example| example.submission_id.unwrap())
        .collect();
    assert!(numbers.is_sorted());
}

#[test]
fn the_text_never_names_the_student() {
    let found = with(|paper| {
        paper.student_name = "Zelda Quark".into();
        paper.student_id = "77777".into();
        paper.name_confidence = Some(10.0);
    });
    for problem in &found.problems {
        for secret in ["Zelda", "Quark", "77777"] {
            assert!(!problem.detail.contains(secret), "{}", problem.detail);
        }
    }
}

#[test]
fn one_paper_with_several_ungraded_answers_has_no_more_to_name() {
    let class = Class::new(KEY);
    let mut ungraded = paper("Student 0", "20000");
    for question in &mut ungraded.questions {
        question.points_awarded = None;
    }
    let answers = ungraded.questions.len();
    class.add(ungraded);
    let found = check(&class);
    let ungraded = problem(&found, HandBackReason::Ungraded);
    // Every answer counts, but they are all on the one paper already named.
    assert_eq!(
        (ungraded.count, ungraded.examples.len(), ungraded.more),
        (answers, 1, 0)
    );
}
