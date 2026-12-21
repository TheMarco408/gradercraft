//! One small paper for each reason in [`needs_look`], and a clean class that
//! gives an empty list.

use super::*;
use crate::submissions::{
    GradeEdit, ScoreMode, SubmissionQuestion, publish, record_regrade_request, save_grade,
    score_marked_choices,
};

/// Two written questions, then one with choices; ids q1, q2 and q3.
pub(in crate::submissions) const KEY: &str = "---\ntitle: Quiz\n---\n\n\
    - (4 points) Why\n  - **Correct**\n    - because\n\n\
    - (6 points) How\n  - **Correct**\n    - so\n\n\
    - (2 points) Pick one\n  - **Choices**\n    - A) Red\n    - B) Blue\n  - **Correct**\n    - B\n";

/// A course with one assignment `a`, its outline (q1 on page 1, q2 on page 2,
/// q3 on page 3) and two students.
pub(in crate::submissions) struct Class {
    pub(in crate::submissions) _dir: tempfile::TempDir,
    pub(in crate::submissions) course: Course,
}

impl Class {
    pub(in crate::submissions) fn new(key: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        let class = Self { _dir: dir, course };
        class.run("INSERT INTO assignments VALUES ('a', 'Quiz', ?1)", &[key]);
        let boxes: Vec<_> = ["q1", "q2", "q3"]
            .iter()
            .zip(1..)
            .map(|(id, page)| serde_json::json!({ "id": id, "page": page, "bbox": [0.1, 0.1, 0.8, 0.2] }))
            .collect();
        let regions = serde_json::json!({ "source": { "pages": 3 }, "questions": boxes });
        class.run(
            "INSERT INTO outlines VALUES ('a', '', 'assets/t.pdf', ?1)",
            &[&regions.to_string()],
        );
        class.student("10001", "Ann", "Li");
        class.student("10002", "Bo", "Diaz");
        class
    }

    pub(in crate::submissions) fn run(&self, sql: &str, values: &[&str]) {
        self.course
            .write(|db| {
                db.execute(sql, rusqlite::params_from_iter(values))?;
                Ok(())
            })
            .unwrap();
    }

    pub(in crate::submissions) fn student(&self, sid: &str, first: &str, last: &str) {
        self.run(
            "INSERT INTO students VALUES (?1, ?1, ?2, ?3, NULL, 0)",
            &[sid, first, last],
        );
    }

    pub(in crate::submissions) fn add(&self, paper: SubmissionDocument) -> i64 {
        let source = format!("scan-{}", uuid::Uuid::new_v4());
        publish(&self.course, "a", paper, &HashMap::new(), &source).unwrap()
    }

    /// Both students' papers, complete and graded.
    pub(in crate::submissions) fn graded() -> (Self, i64, i64) {
        let class = Self::new(KEY);
        let ann = class.add(paper("Ann Li", "10001"));
        let bo = class.add(paper("Bo Diaz", "10002"));
        (class, ann, bo)
    }

    /// Each entry as (reason, paper, questions).
    fn list(&self) -> Vec<(LookReason, Option<i64>, Vec<String>)> {
        needs_look(&self.course, "a")
            .unwrap()
            .into_iter()
            .map(|entry| (entry.reason, entry.submission_id, entry.question_ids))
            .collect()
    }

    fn reasons(&self) -> Vec<LookReason> {
        self.list().into_iter().map(|entry| entry.0).collect()
    }
}

/// A complete paper of one student, every answer graded with full points.
pub(in crate::submissions) fn paper(name: &str, id: &str) -> SubmissionDocument {
    let question = |(question, page, points): (&str, i64, f64)| SubmissionQuestion {
        question_id: question.into(),
        points_awarded: Some(points),
        source_segments: vec![SourceSegment {
            page_number: page,
            bbox_norm: [0.1, 0.1, 0.8, 0.2],
        }],
        ..SubmissionQuestion::default()
    };
    SubmissionDocument {
        student_name: name.into(),
        student_id: id.into(),
        questions: [("q1", 1, 4.0), ("q2", 2, 6.0), ("q3", 3, 2.0)]
            .map(question)
            .into(),
        ..SubmissionDocument::default()
    }
}

/// What a class where one paper was changed by `change` lists for that paper.
fn with(change: impl FnOnce(&mut SubmissionDocument)) -> Vec<LookReason> {
    let class = Class::new(KEY);
    class.add(paper("Bo Diaz", "10002"));
    let mut changed = paper("Ann Li", "10001");
    change(&mut changed);
    class.add(changed);
    class.reasons()
}

/// Make the first answer read by AI as `text`, `percent` sure.
pub(in crate::submissions) fn read_as(paper: &mut SubmissionDocument, text: &str, percent: f64) {
    let question = &mut paper.questions[0];
    question.points_awarded = None;
    question.response_text = text.into();
    question.response_source = Some(crate::submissions::READ_BY_AI.into());
    question.response_confidence = Some(percent);
}

#[test]
fn a_clean_class_needs_no_look() {
    let (class, ..) = Class::graded();
    assert_eq!(needs_look(&class.course, "a").unwrap(), []);
    assert!(matches!(
        needs_look(&class.course, "other"),
        Err(SubmissionError::NotFound(_))
    ));
}

#[test]
fn an_assignment_without_papers_does_not_list_the_whole_class() {
    assert!(Class::new(KEY).list().is_empty());
}

#[test]
fn a_missing_page_is_named_once() {
    // By position: the third page is not there, so its box was not cut.
    let reasons = with(|paper| paper.questions[2].source_segments.clear());
    assert_eq!(reasons, [LookReason::PagesMissing]);
    // Known printed pages: the second is not among them.
    let class = Class::new(KEY);
    class.add(paper("Bo Diaz", "10002"));
    let mut short = paper("Ann Li", "10001");
    short.printed_pages = vec![1, 3];
    short.questions[1].source_segments.clear();
    let id = class.add(short);
    let entries = needs_look(&class.course, "a").unwrap();
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].detail, "Page 2 is missing from this paper.");
    assert_eq!(entries[0].submission_id, Some(id));
}

#[test]
fn a_paper_being_cut_again_is_not_called_incomplete() {
    let (class, ann, _) = Class::graded();
    class.run(
        "UPDATE submissions SET original=json_set(original, '$.questions[2].source_segments', json('[]'))
         WHERE id=?1",
        &[&ann.to_string()],
    );
    assert_eq!(class.reasons(), [LookReason::PagesMissing]);
    class.run(
        "INSERT INTO recuts VALUES ('a', ?1, '[\"q3\"]', 0, 'pending', NULL)",
        &[&ann.to_string()],
    );
    assert!(class.list().is_empty());
}

#[test]
fn a_version_that_could_not_be_told_is_listed() {
    let part = KEY.split_once("---\n\n").unwrap().1;
    let key = format!("---\ntitle: Quiz\n---\n\n## Version A\n\n{part}\n## Version B\n\n{part}");
    let class = Class::new(&key);
    class.add(paper("Ann Li", "10001"));
    let mut known = paper("Bo Diaz", "10002");
    known.assignment_version = Some("B".into());
    class.add(known);
    assert_eq!(class.reasons(), [LookReason::VersionUnknown]);
}

#[test]
fn students_who_cannot_be_right_are_listed() {
    // The name still says whose paper it is, so nobody is called absent.
    assert_eq!(
        with(|paper| paper.student_id.clear()),
        [LookReason::NoStudentId]
    );
    assert_eq!(
        with(|paper| paper.student_id = "10003".into()),
        [LookReason::OffRoster]
    );
    assert_eq!(
        with(|paper| paper.student_name.clear()),
        [LookReason::NoName]
    );
    assert_eq!(
        with(|paper| paper.name_confidence = Some(79.0)),
        [LookReason::IdentityUnsure]
    );
    assert!(with(|paper| paper.name_confidence = Some(80.0)).is_empty());

    // Without a roster only the look of an ID can be doubted.
    let class = Class::new(KEY);
    class.run("DELETE FROM students", &[]);
    class.add(paper("Ann Li", "12-34"));
    class.add(paper("Bo Diaz", "12-345"));
    assert_eq!(class.reasons(), [LookReason::OddStudentId]);
}

#[test]
fn a_student_without_a_paper_is_listed_after_the_serious_ones() {
    let class = Class::new(KEY);
    class.student("10003", "Ann", "Li");
    let mut nameless = paper("Ann Li", "10001");
    nameless.student_id.clear();
    class.add(nameless);
    // Two students are called Ann Li, so the name does not say whose it is.
    let found: Vec<_> = needs_look(&class.course, "a")
        .unwrap()
        .into_iter()
        .map(|entry| (entry.reason, entry.student_id))
        .collect();
    assert_eq!(found[0], (LookReason::NoStudentId, String::new()));
    let mut absent: Vec<_> = found[1..].to_vec();
    absent.sort();
    let no_paper = |id: &str| (LookReason::NoPaper, id.to_string());
    assert_eq!(
        absent,
        [no_paper("10001"), no_paper("10002"), no_paper("10003")]
    );
}

#[test]
fn doubtful_readings_are_listed_until_a_person_grades_the_answer() {
    use LookReason::{EmptyAnswer, ReadingUnsure, Ungraded, Unreadable};
    assert_eq!(
        with(|paper| read_as(paper, "-", 20.0)),
        [Unreadable, Ungraded]
    );
    assert_eq!(
        with(|paper| read_as(paper, "becuase", 59.0)),
        [ReadingUnsure, Ungraded]
    );
    assert_eq!(
        with(|paper| read_as(paper, " N/A ", 95.0)),
        [EmptyAnswer, Ungraded]
    );
    assert_eq!(with(|paper| read_as(paper, "because", 60.0)), [Ungraded]);
    // Nothing read it, which does not make it empty.
    assert_eq!(
        with(|paper| paper.questions[0].points_awarded = None),
        [Ungraded]
    );
    let graded = with(|paper| {
        read_as(paper, "-", 20.0);
        paper.questions[0].points_awarded = Some(1.0);
    });
    assert!(graded.is_empty(), "{graded:?}");
}

#[test]
fn a_choice_the_key_scored_is_still_doubted() {
    let class = Class::new(KEY);
    class.add(paper("Bo Diaz", "10002"));
    let mut marked = paper("Ann Li", "10001");
    marked.questions[2] = SubmissionQuestion {
        points_awarded: None,
        response_text: "B".into(),
        response_source: Some(MARKED_CHOICE.into()),
        response_confidence: Some(40.0),
        ..marked.questions[2].clone()
    };
    let id = class.add(marked);
    assert_eq!(score_marked_choices(&class.course, "a", id).unwrap(), 1);
    assert_eq!(class.reasons(), [LookReason::ReadingUnsure]);
}

#[test]
fn an_ai_grade_is_listed_until_someone_confirms_it() {
    let comment = |text: &str| {
        let text = text.to_string();
        with(move |paper| paper.questions[0].analysis = text)
    };
    assert_eq!(
        comment("[AI · 79% · some-model] Why"),
        [LookReason::AiUnconfirmed]
    );
    assert!(comment("[AI · 79% · some-model · confirmed] Why").is_empty());
    assert!(comment("[AI · 80% · some-model] Why").is_empty());
}

#[test]
fn only_zeros_stand_out_once_there_are_two() {
    let zeros = |count: usize| {
        with(move |paper| {
            for (index, question) in paper.questions.iter_mut().enumerate() {
                question.points_awarded = (index < count).then_some(0.0);
            }
        })
    };
    assert_eq!(zeros(3), [LookReason::AllZero]);
    assert_eq!(zeros(1), [LookReason::Ungraded]);
}

#[test]
fn a_grade_whose_key_or_page_changed_is_listed_until_it_is_saved_again() {
    let (class, ann, _) = Class::graded();
    let set = |field: &str| {
        class.run(
            "UPDATE answers SET value=json_set(value, ?2, json('true'))
             WHERE submission_id=?1 AND question_id='q1'",
            &[&ann.to_string(), field],
        );
    };
    set("$.key_changed");
    set("$.page_changed");
    assert_eq!(
        class.reasons(),
        [LookReason::KeyChanged, LookReason::PageMoved]
    );
    let before = crate::submissions::answer(&class.course, "a", ann, "q1").unwrap();
    let edit = GradeEdit {
        request_id: uuid::Uuid::new_v4(),
        expected_context_revision: before.context_revision.clone(),
        expected_revision: before.revision.clone(),
        rubric_labels: vec!["Correct".into()],
        analysis: String::new(),
        score_mode: ScoreMode::Rubric,
        points_awarded: None,
        confirm_assigned: false,
    };
    save_grade(&class.course, "a", ann, "q1", &edit, None).unwrap();
    assert!(class.list().is_empty());
    // A rubric item that is no longer in the rubric.
    class.run(
        "UPDATE answers SET value=json_set(value, '$.rubric_labels', json('[\"Gone\"]'))
         WHERE submission_id=?1 AND question_id='q1'",
        &[&ann.to_string()],
    );
    assert_eq!(class.reasons(), [LookReason::KeyChanged]);
}

#[test]
fn an_answer_without_a_box_has_no_place() {
    let (class, ann, bo) = Class::graded();
    class.run(
        "UPDATE outlines SET regions=json_remove(regions, '$.questions[2]') WHERE version=?1",
        &[""],
    );
    // Cut while there was a box: graders still find these two answers.
    assert!(class.list().is_empty());
    for id in [ann, bo] {
        class.run(
            "UPDATE submissions SET original=json_set(original, '$.questions[2].source_segments',
             json('[]')) WHERE id=?1",
            &[&id.to_string()],
        );
    }
    assert_eq!(
        class.list(),
        [ann, bo].map(|id| (LookReason::NoPlace, Some(id), vec!["q3".to_string()]))
    );
}

#[test]
fn the_list_goes_by_seriousness_then_student_then_question() {
    let class = Class::new(KEY);
    let mut bo = paper("Bo Diaz", "10002");
    for question in &mut bo.questions {
        question.points_awarded = None;
    }
    let bo = class.add(bo);
    let mut ann = paper("Ann Li", "10001");
    ann.name_confidence = Some(50.0);
    let ann = class.add(ann);
    for (paper, question) in [(bo, "q2"), (bo, "q1"), (ann, "q3")] {
        record_regrade_request(&class.course, "a", paper, question, "Look", None).unwrap();
    }
    let one = |question: &str| vec![question.to_string()];
    assert_eq!(
        class.list(),
        [
            (LookReason::RegradeOpen, Some(ann), one("q3")),
            (LookReason::RegradeOpen, Some(bo), one("q1")),
            (LookReason::RegradeOpen, Some(bo), one("q2")),
            (LookReason::IdentityUnsure, Some(ann), vec![]),
            (
                LookReason::Ungraded,
                Some(bo),
                ["q1", "q2", "q3"].map(String::from).into()
            ),
        ]
    );
}

#[test]
fn the_reason_never_names_the_student() {
    let class = Class::new(KEY);
    let mut odd = paper("Zelda Quark", "77777");
    odd.name_confidence = Some(10.0);
    odd.id_confidence = Some(10.0);
    class.add(odd);
    for entry in needs_look(&class.course, "a").unwrap() {
        for secret in ["Zelda", "Quark", "77777", "Ann", "10001"] {
            assert!(!entry.detail.contains(secret), "{}", entry.detail);
        }
    }
}
