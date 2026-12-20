use super::*;
use crate::course::Course;
use crate::registry::utc_now_iso;

const KEY: &str = "---\ntitle: Quiz\n---\n\n- (4 points) Pick one\n  - **Choices**\n    - A) Red\n    - B) Blue\n  - **Correct**\n    - B\n\n- (6 points) Explain\n  - (2 points) Why\n    - **Correct**\n      - because\n    - **Rubric**\n      - Correct (+2)\n      - Partially Correct (+1)\n      - Incorrect (+0)\n  - (4 points) How\n    - **Correct**\n      - so\n";

fn course_with_key(key: &str) -> (tempfile::TempDir, Course) {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
    course
        .write(|db| {
            db.execute("INSERT INTO assignments VALUES ('a', 'Quiz', ?1)", [key])?;
            Ok(())
        })
        .unwrap();
    (dir, course)
}

fn ids(course: &Course, key: &str) -> Vec<String> {
    let _ = course;
    graded_questions(&parse_qa_markdown(key).unwrap().questions)
        .into_iter()
        .map(|question| question.id)
        .collect()
}

fn paper(name: &str, answers: &[(&str, &str, Option<&str>)]) -> SubmissionDocument {
    SubmissionDocument {
        student_name: name.into(),
        questions: answers
            .iter()
            .map(|(id, text, source)| SubmissionQuestion {
                question_id: (*id).into(),
                response_text: (*text).into(),
                response_source: source.map(str::to_string),
                ..SubmissionQuestion::default()
            })
            .collect(),
        ..SubmissionDocument::default()
    }
}

fn edit(answer: &Answer, labels: &[&str]) -> GradeEdit {
    GradeEdit {
        request_id: uuid::Uuid::new_v4(),
        expected_context_revision: answer.context_revision.clone(),
        expected_revision: answer.revision.clone(),
        rubric_labels: labels.iter().map(|l| (*l).to_string()).collect(),
        analysis: "Good.".into(),
        score_mode: ScoreMode::Rubric,
        points_awarded: None,
        confirm_assigned: false,
    }
}

fn count(course: &Course, table: &str) -> i64 {
    course
        .read(|db| Ok(db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?))
        .unwrap()
}

#[test]
fn a_paper_gets_an_answer_per_graded_question_and_joins_once() {
    let (_dir, course) = course_with_key(KEY);
    let ids = ids(&course, KEY);
    assert_eq!(ids.len(), 3);
    let sizes = HashMap::from([(ids[0].clone(), (30, 20))]);
    let paper = paper("Ann", &[(&ids[0], " ", Some("typed"))]);
    let id = publish(&course, "a", paper.clone(), &sizes, "scan-1-x").unwrap();
    let answers = answers(&course, "a", id).unwrap();
    assert_eq!(
        answers.iter().map(|a| &a.question.id).collect::<Vec<_>>(),
        ids.iter().collect::<Vec<_>>()
    );
    assert_eq!(answers[0].question.expected_answers, ["B"]);
    assert_eq!(answers[0].response_image_width, Some(30));
    // Nothing was read, so nothing says who read it.
    assert_eq!(answers[0].response_source, None);
    // A question without its own rubric is right or wrong.
    let labels: Vec<_> = answers[2]
        .question
        .rubric
        .iter()
        .map(|o| (o.label.as_str(), o.points_delta))
        .collect();
    assert_eq!(labels, [("Correct", 0.0), ("Incorrect", -4.0)]);
    assert!(answers.iter().all(|a| a.points_awarded.is_none()));
    // Ungraded: no feedback to make yet.
    assert_eq!(count(&course, "feedback_jobs"), 0);
    assert_eq!(
        publish(&course, "a", paper.clone(), &sizes, "scan-1-x").unwrap(),
        id
    );
    assert_eq!(
        publish(&course, "a", paper, &sizes, "scan-1-y").unwrap(),
        id + 1
    );
    assert_eq!(document(&course, "a", id).unwrap().questions.len(), 3);
}

#[test]
fn a_grade_is_saved_once_and_refused_when_the_answer_changed() {
    let (_dir, course) = course_with_key(KEY);
    let ids = ids(&course, KEY);
    let id = publish(&course, "a", paper("Ann", &[]), &HashMap::new(), "k").unwrap();
    let before = answer(&course, "a", id, &ids[1]).unwrap();
    let save = |edit: &GradeEdit, who| save_grade(&course, "a", id, &ids[1], edit, who);

    let first = edit(&before, &["Partially Correct"]);
    let saved = save(&first, None).unwrap().answer;
    assert_eq!(
        (saved.points_awarded, saved.revision.as_str()),
        (Some(1.0), "1")
    );
    // Sent again after a lost reply: the same result, saved once.
    assert_eq!(save(&first, None).unwrap().answer, saved);
    assert_eq!(count(&course, "history"), 1);
    assert_eq!(count(&course, "feedback_jobs"), 1);
    assert!(matches!(
        save(&first, Some("ta")),
        Err(SubmissionError::Conflict(_))
    ));

    match save(&edit(&before, &["Correct"]), None) {
        Err(SubmissionError::Changed { current, .. }) => assert_eq!(*current, saved),
        other => panic!("{other:?}"),
    }
    for (labels, message) in [
        (
            &["Nope"][..],
            "Choose rubric items from the current question.",
        ),
        (
            &["Partially Correct", "Partially Correct"][..],
            "Choose rubric items from the current question.",
        ),
        (
            &["Partially Correct", "Correct"][..],
            "An exclusive rubric item cannot be combined with other base items.",
        ),
    ] {
        assert_eq!(
            save(&edit(&saved, labels), None).unwrap_err().to_string(),
            message
        );
    }
    let manual = |points| GradeEdit {
        score_mode: ScoreMode::Manual,
        points_awarded: points,
        ..edit(&saved, &[])
    };
    assert!(matches!(
        save(&manual(Some(-1.0)), None),
        Err(SubmissionError::Invalid(_))
    ));
    let typed = save(&manual(Some(1.5)), None).unwrap().answer;
    assert_eq!(typed.points_awarded, Some(1.5));
    // No rubric item chosen: ungraded again.
    let cleared = save(&edit(&typed, &[]), None).unwrap().answer;
    assert_eq!(cleared.points_awarded, None);
    assert_eq!(count(&course, "history"), 3);
}

#[test]
fn a_marked_choice_is_scored_by_the_key_and_typed_text_is_not() {
    let (_dir, course) = course_with_key(KEY);
    let ids = ids(&course, KEY);
    for (text, source, points) in [
        ("b)", Some(MARKED_CHOICE), Some(4.0)),
        ("A", Some(MARKED_CHOICE), Some(0.0)),
        ("B", Some("typed"), None),
    ] {
        let paper = paper("Ann", &[(&ids[0], text, source)]);
        let id = publish(&course, "a", paper, &HashMap::new(), text).unwrap();
        let scored = score_marked_choices(&course, "a", id).unwrap();
        assert_eq!(scored, usize::from(points.is_some()));
        assert_eq!(
            answer(&course, "a", id, &ids[0]).unwrap().points_awarded,
            points
        );
        // Again: a graded answer is left alone.
        assert_eq!(score_marked_choices(&course, "a", id).unwrap(), 0);
    }
}

#[test]
fn a_person_names_a_paper_and_a_later_match_does_not_change_it() {
    let (_dir, course) = course_with_key(KEY);
    let id = publish(&course, "a", paper("", &[]), &HashMap::new(), "k").unwrap();
    let found = Suggestion {
        name: "Ann Li".into(),
        student_id: "7".into(),
        match_percent: Some(91.0),
        candidates: vec![],
    };
    assert!(suggest_student(&course, "a", id, &found).unwrap());
    let named = set_student(&course, "a", id, "  Bo   Diaz ", " 9 ").unwrap();
    assert_eq!(
        (named.student_name.as_str(), named.student_id.as_str()),
        ("Bo Diaz", "9")
    );
    assert!(!suggest_student(&course, "a", id, &found).unwrap());
    assert!(matches!(
        set_student(&course, "a", 99, "X", ""),
        Err(SubmissionError::NotFound(_))
    ));
    assert!(matches!(
        set_student(&course, "a", id, &"x".repeat(201), ""),
        Err(SubmissionError::Invalid(_))
    ));
}

#[test]
fn a_removed_paper_comes_back_with_its_grades_and_requests() {
    use crate::scans::{ScanError, removal};
    let (_dir, course) = course_with_key(KEY);
    let ids = ids(&course, KEY);
    let id = publish(&course, "a", paper("Ann", &[]), &HashMap::new(), "k").unwrap();
    let before = answer(&course, "a", id, &ids[1]).unwrap();
    save_grade(
        &course,
        "a",
        id,
        &ids[1],
        &edit(&before, &["Partially Correct"]),
        None,
    )
    .unwrap();
    let request =
        record_regrade_request(&course, "a", id, &ids[1], " Please look. ", Some("ta")).unwrap();
    assert_eq!(request.reason, "Please look.");
    assert!(matches!(
        record_regrade_request(&course, "a", id, &ids[1], "Again", None),
        Err(SubmissionError::Conflict(_))
    ));
    assert!(request.recorded_at <= utc_now_iso());
    let kept = document(&course, "a", id).unwrap();

    let info = removal::removal_info(&course, "a", id).unwrap();
    assert_eq!(
        (
            info.answers,
            info.graded,
            info.open_regrades,
            info.from_scan
        ),
        (3, 1, 1, false)
    );
    let gone = removal::remove(&course, "a", id, Some("ta")).unwrap();
    assert!(gone.can_undo);
    assert_eq!((gone.graded, gone.removed_by.as_deref()), (1, Some("ta")));
    for table in [
        "submissions",
        "answers",
        "feedback_jobs",
        "regrade_requests",
    ] {
        assert_eq!(count(&course, table), 0, "{table}");
    }
    assert_eq!(removal::removed(&course, "a").unwrap(), [gone]);
    assert!(matches!(
        removal::remove(&course, "a", id, None),
        Err(ScanError::NotFound(_))
    ));

    removal::restore(&course, "a", id, None).unwrap();
    assert_eq!(document(&course, "a", id).unwrap(), kept);
    assert_eq!(count(&course, "regrade_requests"), 1);
    assert_eq!(count(&course, "feedback_jobs"), 1);
    assert!(removal::removed(&course, "a").unwrap().is_empty());
    assert!(matches!(
        removal::restore(&course, "a", id, None),
        Err(ScanError::NotFound(_))
    ));
}

#[test]
fn a_regrade_request_is_closed_once_with_a_reply() {
    let (_dir, course) = course_with_key(KEY);
    let paper = publish(&course, "a", paper("Ann", &[]), &HashMap::new(), "k").unwrap();
    let q1 = ids(&course, KEY)[0].clone();
    let asked = record_regrade_request(&course, "a", paper, &q1, "Look again", None).unwrap();
    let close = |decision, reply: &str| {
        close_regrade_request(
            &course,
            "a",
            asked.id,
            decision,
            reply,
            Some("ta@school.edu"),
        )
    };
    assert!(matches!(
        close(RegradeDecision::Denied, "  "),
        Err(SubmissionError::Invalid(_))
    ));
    let long = "x".repeat(4001);
    assert!(matches!(
        close(RegradeDecision::Resolved, &long),
        Err(SubmissionError::Invalid(_))
    ));
    let denied = close(RegradeDecision::Denied, " The key is right. ").unwrap();
    assert_eq!(denied.status, "denied");
    assert_eq!(denied.reply, "The key is right.");
    assert_eq!(denied.closed_by.as_deref(), Some("ta@school.edu"));
    let again = close(RegradeDecision::Resolved, "").unwrap_err();
    assert_eq!(again.to_string(), "This request was already denied.");

    // Open requests come before closed ones.
    let next = record_regrade_request(&course, "a", paper, &q1, "Once more", None).unwrap();
    let listed: Vec<i64> = regrade_requests(&course, "a")
        .unwrap()
        .iter()
        .map(|request| request.id)
        .collect();
    assert_eq!(listed, [next.id, asked.id]);
}

#[test]
fn a_change_request_is_approved_or_dismissed_once() {
    let (_dir, course) = course_with_key(KEY);
    let paper = publish(&course, "a", paper("Ann", &[]), &HashMap::new(), "k").unwrap();
    let q1 = ids(&course, KEY)[0].clone();
    let request = |labels: &str| {
        course
            .write(|db| {
                db.execute(
                    "INSERT INTO change_requests (assignment_id, submission_id, question_id,
                     edit, requested_by, graded_by, created, status)
                     VALUES ('a', ?1, ?2, ?3, 'helper', 'teacher', ?4, 'pending')",
                    (
                        paper,
                        &q1,
                        format!("{{\"rubric_labels\":[{labels}],\"analysis\":\"Seen.\"}}"),
                        utc_now_iso(),
                    ),
                )?;
                Ok(db.last_insert_rowid())
            })
            .unwrap()
    };
    let (first, second) = (request("\"Correct\""), request("\"Incorrect\""));
    let waiting = change_requests(&course, "a").unwrap();
    assert_eq!(waiting.len(), 2);
    assert!(waiting[0].current_rubric_labels.is_empty());

    let approved = decide_change(&course, "a", first, true, Some("boss@school.edu")).unwrap();
    assert_eq!(approved.status, "approved");
    assert_eq!(approved.decided_by.as_deref(), Some("boss@school.edu"));
    assert_eq!(approved.current_rubric_labels, ["Correct"]);
    assert_eq!(approved.current_points, Some(4.0));
    let dismissed = decide_change(&course, "a", second, false, None).unwrap();
    assert_eq!(dismissed.decided_by.as_deref(), Some("teacher"));
    assert_eq!(answer(&course, "a", paper, &q1).unwrap().analysis, "Seen.");
    assert!(change_requests(&course, "a").unwrap().is_empty());
    assert!(matches!(
        decide_change(&course, "a", first, true, None),
        Err(SubmissionError::NotFound(_))
    ));
}
