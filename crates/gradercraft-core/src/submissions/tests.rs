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
fn a_marked_choice_is_right_or_wrong_and_a_typed_one_only_right() {
    let (_dir, course) = course_with_key(KEY);
    let ids = ids(&course, KEY);
    for (text, source, points) in [
        ("b)", Some(MARKED_CHOICE), Some(4.0)),
        ("A", Some(MARKED_CHOICE), Some(0.0)),
        (" B. ", Some("typed"), Some(4.0)),
        ("a", Some("typed"), None),
    ] {
        let paper = paper("Ann", &[(&ids[0], text, source)]);
        let id = publish(&course, "a", paper, &HashMap::new(), text).unwrap();
        let scored = score_by_key(&course, "a", id).unwrap();
        assert_eq!(scored, usize::from(points.is_some()));
        assert_eq!(
            answer(&course, "a", id, &ids[0]).unwrap().points_awarded,
            points
        );
        // Again: a graded answer is left alone.
        assert_eq!(score_by_key(&course, "a", id).unwrap(), 0);
    }
}

/// The points the key gives `text` for a 4-point question with these bullets
/// under it, read `sure` percent well.
fn typed(question: &str, text: &str, sure: Option<f64>) -> Option<f64> {
    let key = format!("---\ntitle: Quiz\n---\n\n- (4 points) Q\n{question}");
    let (_dir, course) = course_with_key(&key);
    let ids = ids(&course, &key);
    let mut paper = paper("Ann", &[(&ids[0], text, Some(READ_BY_AI))]);
    paper.questions[0].response_confidence = sure;
    let id = publish(&course, "a", paper, &HashMap::new(), "k").unwrap();
    score_by_key(&course, "a", id).unwrap();
    answer(&course, "a", id, &ids[0]).unwrap().points_awarded
}

#[test]
fn typed_answers_that_match_the_key_get_full_points_and_others_none() {
    let truth = "  - **Correct**\n    - True\n";
    let several = "  - **Choices**\n    - A) Red\n    - B) Blue\n    - C) Green\n  - **Correct**\n    - A\n    - C\n";
    let number = "  - **Correct**\n    - 42 ±0.5 mL\n";
    let text = "  - **Correct**\n    - Quick Sort\n    - quicksort\n";
    for (question, right, wrong) in [
        (
            truth,
            &["true", "T", "yes", "1", "A"][..],
            &["False", "maybe", "B"][..],
        ),
        (several, &["A, C", "c a", "AC"], &["A", "A, B, C", "B"]),
        (
            number,
            &["42", "42.5", "= 41.5 mL"],
            &["43", "42 L", "42 or 50", "42/2", "about 42"],
        ),
        (
            text,
            &["quicksort", " QUICK   sort "],
            &["quick sorting", "merge sort"],
        ),
    ] {
        for given in right {
            assert_eq!(typed(question, given, None), Some(4.0), "{given}");
        }
        for given in wrong {
            // Never zero: a person may still give it points.
            assert_eq!(typed(question, given, None), None, "{given}");
        }
    }
    assert_eq!(typed(text, "quicksort", Some(59.0)), None);
    assert_eq!(typed(text, "quicksort", Some(60.0)), Some(4.0));
}

/// A course with one paper, `name`'s with the ID `sid`.
fn paper_of(name: &str, sid: &str) -> (tempfile::TempDir, Course, i64) {
    let (dir, course) = course_with_key(KEY);
    let read = SubmissionDocument {
        student_id: sid.into(),
        name_confidence: Some(90.0),
        ..paper(name, &[])
    };
    let id = publish(&course, "a", read, &HashMap::new(), "k").unwrap();
    (dir, course, id)
}

fn suggest(course: &Course, id: i64, name: &str, sid: &str, by: &str) -> StudentSuggestion {
    let student = Named {
        name,
        student_id: sid,
    };
    suggest_other_student(course, "a", id, student, " Name on page 2. ", Some(by)).unwrap()
}

#[test]
fn a_grader_fills_in_or_confirms_a_student_but_never_replaces_one() {
    let (_dir, course, id) = paper_of("", "");
    let fill = |name: &str, sid: &str| fill_in_student(&course, "a", id, name, sid);
    assert_eq!(fill(" Ann  Li ", "7").unwrap().student_name, "Ann Li");
    // The page may have been opened before Ann was chosen: still refused.
    for (name, sid) in [("Bo Diaz", "9"), ("Ann Li", "9"), ("", "")] {
        assert!(matches!(fill(name, sid), Err(SubmissionError::Conflict(_))));
    }

    let (_dir, course, id) = paper_of("Ann Li", "7");
    let confirmed = fill_in_student(&course, "a", id, "Ann Li", "7").unwrap();
    assert_eq!(confirmed.match_percent, None);
    assert_eq!(confirmed.student_name, "Ann Li");
}

#[test]
fn a_suggested_student_waits_and_is_approved_or_dismissed_once() {
    let (_dir, course, id) = paper_of("Ann Li", "7");
    let student = || course.submissions("a").unwrap()[0].student_name.clone();
    let decide = |suggestion: &StudentSuggestion, approve| {
        decide_student(&course, "a", suggestion.id, approve, None)
    };
    let waiting = |by| student_suggestions(&course, "a", by).unwrap();

    // The newer one of the same person replaces the older.
    suggest(&course, id, "Cy Ray", "8", "ta");
    let bo = suggest(&course, id, "Bo Diaz", "9", "ta");
    assert_eq!((bo.current_name.as_str(), bo.outdated), ("Ann Li", false));
    assert_eq!(bo.reason, "Name on page 2.");
    assert_eq!(waiting(None), std::slice::from_ref(&bo));
    assert_eq!(waiting(Some("ta")).len(), 1);
    assert!(waiting(Some("someone else")).is_empty());
    assert_eq!(student(), "Ann Li");

    let approved = decide(&bo, true).unwrap();
    assert_eq!(approved.status, "approved");
    assert_eq!(approved.decided_by.as_deref(), Some("teacher"));
    assert_eq!(student(), "Bo Diaz");
    assert!(matches!(
        decide(&bo, false),
        Err(SubmissionError::NotFound(_))
    ));

    let ann = suggest(&course, id, "Ann Li", "7", "ta");
    assert_eq!(decide(&ann, false).unwrap().status, "dismissed");
    assert_eq!(student(), "Bo Diaz");
    assert!(waiting(None).is_empty());
}

#[test]
fn a_suggestion_does_not_overwrite_a_student_chosen_since() {
    let (_dir, course, id) = paper_of("Ann Li", "7");
    let bo = suggest(&course, id, "Bo Diaz", "9", "ta");
    set_student(&course, "a", id, "Cy Ray", "8").unwrap();
    let waiting = student_suggestions(&course, "a", None).unwrap();
    assert!(waiting[0].outdated);
    assert_eq!(waiting[0].current_name, "Cy Ray");
    assert!(matches!(
        decide_student(&course, "a", bo.id, true, None),
        Err(SubmissionError::Conflict(_))
    ));
    assert_eq!(course.submissions("a").unwrap()[0].student_name, "Cy Ray");
    decide_student(&course, "a", bo.id, false, None).unwrap();
}

#[test]
fn a_suggestion_needs_a_paper_with_a_student_another_name_and_a_reason() {
    let (_dir, course, id) = paper_of("Ann Li", "7");
    let ask = |course: &Course, id, name, sid, reason| {
        let student = Named {
            name,
            student_id: sid,
        };
        suggest_other_student(course, "a", id, student, reason, Some("ta")).unwrap_err()
    };
    for (name, sid, reason) in [
        ("Bo Diaz", "9", " "),
        (" ", "9", "why"),
        ("Ann  Li", "7", "why"),
    ] {
        let refused = ask(&course, id, name, sid, reason);
        assert!(matches!(refused, SubmissionError::Invalid(_)), "{refused}");
    }
    assert!(matches!(
        ask(&course, 99, "Bo", "9", "why"),
        SubmissionError::NotFound(_)
    ));
    let (_dir, course, id) = paper_of("", "");
    assert!(matches!(
        ask(&course, id, "Bo", "9", "why"),
        SubmissionError::Conflict(_)
    ));
}

#[test]
fn the_key_leaves_an_answer_someone_graded_or_commented_on() {
    let (_dir, course) = course_with_key(KEY);
    let ids = ids(&course, KEY);
    let read = paper("Ann", &[(&ids[1], "because", None), (&ids[2], "so", None)]);
    let id = publish(&course, "a", read, &HashMap::new(), "k").unwrap();
    let save = |question: &str, labels: &[&str]| {
        let before = answer(&course, "a", id, question).unwrap();
        save_grade(&course, "a", id, question, &edit(&before, labels), None).unwrap();
    };
    save(&ids[1], &["Incorrect"]);
    save(&ids[2], &[]);
    assert_eq!(score_by_key(&course, "a", id).unwrap(), 0);
    let points = |question| answer(&course, "a", id, question).unwrap().points_awarded;
    assert_eq!((points(&ids[1]), points(&ids[2])), (Some(0.0), None));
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

/// The rule holds where a grade is saved, whoever asks: a browser that did
/// not follow it, an old page or a program.
#[test]
fn of_a_group_to_pick_one_from_only_one_is_saved() {
    let key = "---\ntitle: Quiz\n---\n\n- (10 points) Sort\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct\n      - **Group** Syntax\n        - Semicolon (-1)\n        - Return (-1)\n      - **Group** Logic (pick one)\n        - Mostly (-1)\n        - Barely (-3)\n    - Incorrect (-10)\n";
    let (_dir, course) = course_with_key(key);
    let ids = ids(&course, key);
    let id = publish(&course, "a", paper("Ann", &[]), &HashMap::new(), "k").unwrap();
    let before = answer(&course, "a", id, &ids[0]).unwrap();
    let label = |name: &str| format!("Partially Correct - {name}");
    let save = |names: &[&str]| {
        let labels: Vec<String> = names.iter().map(|name| label(name)).collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        save_grade(&course, "a", id, &ids[0], &edit(&before, &labels), None)
    };
    assert_eq!(
        save(&["Logic - Mostly", "Logic - Barely"])
            .unwrap_err()
            .to_string(),
        "Choose only one rubric item under “Logic”."
    );
    let saved = save(&["Syntax - Semicolon", "Syntax - Return", "Logic - Barely"])
        .unwrap()
        .answer;
    assert_eq!(saved.points_awarded, Some(5.0));
}
