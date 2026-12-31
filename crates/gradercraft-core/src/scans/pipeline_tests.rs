//! The whole way from a class scan to submissions, on the sample course:
//! 39 pages, 5 students, 8 printed pages each, the first missing one.

use super::jobs::{JobContext, ScanJob, run, unfinished};
use super::moves::{ArrangeGroup, ArrangeScan, arrange, undo};
use super::removal;
use super::split::{
    AnalyzeScan, PaperMarks, ProcessScan, ReviewScan, SplitMode, Whose, accept_paper, analyze,
    process, review,
};
use super::*;
use crate::assignments;
use crate::outline::RegionBox;
use crate::outline_edit;
use crate::pdf::{PageSource, split_range};
use crate::submissions::{
    self, GradeEdit, LookReason, PaperBoxesUpdate, QuestionBoxes, ScoreMode, SubmissionError,
    graded_questions,
};
use crate::template::{add_asset, upsert_outline};
use serde_json::json;
use std::io::Cursor;

fn sample(path: &str) -> Vec<u8> {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    std::fs::read(samples.join(path)).unwrap()
}

const KEY: &str = "Answer Key/course-default-answer-key.md";
const TEMPLATE: &str = "Assignment Template/Course Default Assignment.pdf";
const SCAN: &str = "Course Assignment Scan/Entire Course Submission Scan.pdf";

/// A course whose assignment `a` has the sample key and template, and a box
/// for each question: the questions are spread over the 8 pages in order.
fn sample_course() -> (tempfile::TempDir, Course, Vec<(String, u32)>) {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
    let key = String::from_utf8(sample(KEY)).unwrap();
    let parsed = crate::qa::parse_qa_markdown(&key).unwrap();
    let ids: Vec<String> = graded_questions(&parsed.questions)
        .into_iter()
        .map(|q| q.id)
        .collect();
    let places: Vec<(String, u32)> = ids
        .iter()
        .enumerate()
        .map(|(index, id)| (id.clone(), (index * 8 / ids.len()) as u32 + 1))
        .collect();
    let regions = json!({
        "source": { "file": "t.pdf", "pages": 8, "page_size": [612.0, 792.0] },
        "fields": {
            "name": { "page": 1, "bbox": [0.1, 0.02, 0.5, 0.06] },
            "student_id": null,
        },
        "questions": places.iter().enumerate().map(|(index, (id, page))| json!({
            "id": id, "number": index + 1, "page": page,
            "bbox": [0.1, 0.2, 0.8, 0.25], "continuations": [],
        })).collect::<Vec<_>>(),
    });
    let template = add_asset(&course, &sample(TEMPLATE), "pdf").unwrap();
    course
        .write(|db| {
            db.execute(
                "INSERT INTO assignments VALUES ('a', 'Sampler', ?1)",
                [&key],
            )?;
            Ok(upsert_outline(db, "a", "", &template, &regions)?)
        })
        .unwrap();
    (dir, course, places)
}

fn work(course: &Course, job: &ScanJob) {
    let context = JobContext {
        course,
        changed: &|| {},
        stopped: &|| false,
    };
    run(&context, job).unwrap();
}

fn received(course: &Course, bytes: &[u8]) -> ScanUpload {
    let mut received = ScanUpload::new(course).unwrap();
    received.write(bytes).unwrap();
    received
}

fn conflict<T: std::fmt::Debug>(result: Result<T, ScanError>) -> String {
    match result.unwrap_err() {
        ScanError::Conflict(message) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_class_scan_becomes_one_submission_per_student() {
    let (_dir, course, places) = sample_course();
    let (batch, job) = accept(&course, "a", received(&course, &sample(SCAN)), "class.pdf").unwrap();
    // The template has 8 pages, so the split starts on its own.
    assert_eq!(batch.status, ScanStatus::Checking);
    work(&course, &job.unwrap());
    let batch = get(&course, "a", &batch.id).unwrap();
    assert_eq!(batch.status, ScanStatus::Review, "{}", batch.message);
    let sizes: Vec<usize> = batch.groups.iter().map(|g| g.pages.len()).collect();
    assert_eq!(sizes, [7, 8, 8, 8, 8]);
    assert!(!batch.groups[0].scan_warnings.is_empty());
    assert!(batch.groups[1..].iter().all(|g| g.scan_warnings.is_empty()));
    let recognised = page_matches(&batch.template_scores);
    assert_eq!(recognised.len(), 39);
    // The pages themselves are fine; one is missing.
    assert_eq!(found(&batch), [("page_count", vec![])]);

    let request = |revision, acknowledge_findings| ProcessScan {
        expected_revision: revision,
        acknowledge_findings,
        assignment_version: None,
        group_versions: BTreeMap::new(),
    };
    assert_eq!(
        process(&course, "a", &batch.id, &request(batch.revision, false))
            .unwrap_err()
            .to_string(),
        "Review the scan findings before creating submissions."
    );
    let (queued, job) = process(&course, "a", &batch.id, &request(batch.revision, true)).unwrap();
    assert!(queued.started);
    work(&course, &job);
    let batch = get(&course, "a", &batch.id).unwrap();
    assert_eq!(
        (batch.status, batch.message.as_str()),
        (ScanStatus::Ready, "5 submissions ready.")
    );
    let papers: Vec<i64> = batch
        .groups
        .iter()
        .map(|g| g.submission_id.unwrap())
        .collect();

    // The first paper has no page 8 of its own, or whichever is missing:
    // only the questions printed there have no picture.
    let missing: Vec<u32> = {
        let printed = &submissions::document(&course, "a", papers[0])
            .unwrap()
            .printed_pages;
        (1..=8).filter(|page| !printed.contains(page)).collect()
    };
    assert_eq!(missing.len(), 1);
    for answer in submissions::answers(&course, "a", papers[0]).unwrap() {
        let page = places
            .iter()
            .find(|(id, _)| *id == answer.question.id)
            .unwrap()
            .1;
        assert_eq!(
            answer.response_image_url.is_none(),
            missing.contains(&page),
            "{}",
            answer.question.id
        );
    }
    for &paper in &papers[1..] {
        for answer in submissions::answers(&course, "a", paper).unwrap() {
            assert_eq!(
                (answer.response_image_width, answer.response_image_height),
                (Some(1360), Some(550))
            );
        }
    }
    let (pdf, _) = submissions::paper_pdf(&course, "a", papers[0]).unwrap();
    assert_eq!(PdfDocument::open(pdf).unwrap().page_count(), 7);

    // ----- Pages moved between papers -----
    let first = submissions::answers(&course, "a", papers[1]).unwrap();
    let graded = first.last().unwrap();
    let edit = GradeEdit {
        request_id: uuid::Uuid::new_v4(),
        expected_context_revision: graded.context_revision.clone(),
        expected_revision: graded.revision.clone(),
        rubric_labels: vec![],
        analysis: String::new(),
        score_mode: ScoreMode::Manual,
        points_awarded: Some(1.0),
        confirm_assigned: false,
    };
    submissions::save_grade(&course, "a", papers[1], &graded.question.id, &edit, None).unwrap();
    let mut groups: Vec<ArrangeGroup> = batch
        .groups
        .iter()
        .map(|g| ArrangeGroup {
            key: g.key.clone(),
            pages: g.pages.clone(),
        })
        .collect();
    let moved = groups[1].pages.pop().unwrap();
    groups[2].pages.push(moved);
    let arranged = ArrangeScan {
        expected_revision: batch.revision,
        groups,
        excluded_pages: vec![],
    };
    let (after, job) = arrange(&course, "a", &batch.id, &arranged).unwrap();
    assert!(
        after.message.contains("1 graded answer to check"),
        "{}",
        after.message
    );
    assert_eq!(unfinished(&course).unwrap(), std::slice::from_ref(&job));
    work(&course, &job);
    assert!(unfinished(&course).unwrap().is_empty());
    let now = submissions::answer(&course, "a", papers[1], &graded.question.id).unwrap();
    assert!(now.page_changed && now.response_image_url.is_none());
    assert_eq!(now.points_awarded, Some(1.0));
    assert_eq!(
        conflict(arrange(&course, "a", &batch.id, &arranged)),
        "This scan changed. Reload it before moving pages."
    );
    let (undone, job) = undo(&course, "a", &batch.id, after.revision).unwrap();
    work(&course, &job);
    let now = submissions::answer(&course, "a", papers[1], &graded.question.id).unwrap();
    assert_eq!(now.response_image_url, graded.response_image_url);
    assert_eq!(
        conflict(undo(&course, "a", &batch.id, undone.revision)),
        "There is no page move to undo."
    );

    // ----- A paper taken off, and put back -----
    removal::remove(&course, "a", papers[4], None).unwrap();
    let loose = get(&course, "a", &batch.id).unwrap();
    assert_eq!(loose.status, ScanStatus::Review);
    assert_eq!(loose.groups[4].removed_submission, Some(papers[4]));
    removal::restore(&course, "a", papers[4], None).unwrap();
    let back = get(&course, "a", &batch.id).unwrap();
    assert_eq!(
        (back.status, back.groups[4].submission_id),
        (ScanStatus::Ready, Some(papers[4]))
    );

    // ----- A box moved: every paper's answer is cut again -----
    let outline = crate::outline::assignment_outline(&course, "a", None).unwrap();
    let mut update: outline_edit::OutlineUpdate = serde_json::from_value(json!({
        "version": outline.version, "revision": outline.revision,
        "outline": serde_json::to_value(&outline.outline).unwrap(),
    }))
    .unwrap();
    let question = &mut update.outline.questions[1];
    question.boxes = vec![RegionBox {
        page: question.boxes[0].page,
        bbox: [0.1, 0.5, 0.4, 0.1],
    }];
    let id = question.id.clone().unwrap();
    let saved = outline_edit::save_outline(&course, "a", &update).unwrap();
    assert_eq!(saved.recut.unwrap().remaining, 5);
    let size = |paper| {
        let answer = submissions::answer(&course, "a", paper, &id).unwrap();
        (answer.response_image_width, answer.response_image_height)
    };
    let progress = || {
        let outline = crate::outline::assignment_outline(&course, "a", None).unwrap();
        // Nothing is reported once no paper is waiting or failed.
        outline.recut.map_or((0, vec![]), |recut| {
            let failed = recut.failures.iter().map(|f| f.submission_id);
            (recut.remaining, failed.collect::<Vec<i64>>())
        })
    };
    // One paper's PDF is missing. Only that paper fails; the ones cut at the
    // same time are saved, and it can be tried again once the PDF is back.
    let pdf = submissions::document(&course, "a", papers[1])
        .unwrap()
        .source_pdf;
    let pdf = submissions::asset_path(&course, &pdf).unwrap();
    let aside = pdf.with_extension("aside");
    let before = size(papers[1]);
    std::fs::rename(&pdf, &aside).unwrap();
    work(&course, &ScanJob::recut("a"));
    assert_eq!(progress(), (0, vec![papers[1]]));
    for paper in [papers[0], papers[2], papers[3], papers[4]] {
        assert_eq!(size(paper), (Some(680), Some(220)));
    }
    assert_eq!(size(papers[1]), before);
    std::fs::rename(&aside, &pdf).unwrap();
    outline_edit::retry_recut(&course, "a", None).unwrap();
    work(&course, &ScanJob::recut("a"));
    assert_eq!(progress(), (0, vec![]));
    assert_eq!(size(papers[1]), (Some(680), Some(220)));

    // ----- Where students wrote -----
    let png = outline_edit::writing_overlay(&course, "a", 1, None).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    assert_eq!(
        outline_edit::writing_overlay(&course, "a", 1, None).unwrap(),
        png
    );

    // The assignment goes with its scans and papers.
    assignments::delete(&course, "a").unwrap();
    work(&course, &ScanJob::process("a", &batch));
    assert!(matches!(
        get(&course, "a", &batch.id),
        Err(ScanError::NotFound(_))
    ));
}

#[test]
fn a_teacher_groups_the_pages_and_a_stopped_job_changes_nothing() {
    let (_dir, course, _) = sample_course();
    let scan = split_range(&sample(SCAN), 7..11).unwrap();
    crate::scan_setup::set_scan_setup(
        &course,
        "a",
        &crate::scan_setup::ScanSetupUpdate {
            split_automatically: Some(Some(false)),
            ..Default::default()
        },
    )
    .unwrap();
    let (batch, job) = accept(&course, "a", received(&course, &scan), "four.pdf").unwrap();
    assert!(job.is_none());
    let wrong = AnalyzeScan {
        expected_revision: batch.revision,
        mode: SplitMode::Fixed,
        pages_per_submission: None,
    };
    assert_eq!(
        analyze(&course, "a", &batch.id, &wrong)
            .unwrap_err()
            .to_string(),
        "Enter the number of scanned pages per submission."
    );
    let (checking, job) = analyze(
        &course,
        "a",
        &batch.id,
        &AnalyzeScan {
            pages_per_submission: Some(2),
            ..wrong
        },
    )
    .unwrap();
    assert_eq!(
        conflict(analyze(
            &course,
            "a",
            &batch.id,
            &AnalyzeScan {
                expected_revision: checking.revision,
                mode: SplitMode::Individual,
                pages_per_submission: None
            }
        )),
        "This scan is processing or already complete."
    );
    let stopped = JobContext {
        course: &course,
        changed: &|| {},
        stopped: &|| true,
    };
    run(&stopped, &job).unwrap();
    assert_eq!(get(&course, "a", &batch.id).unwrap(), checking);
    work(&course, &job);
    let split = get(&course, "a", &batch.id).unwrap();
    assert_eq!(split.groups.len(), 2);

    let page = |number, rotation| PageSelection { number, rotation };
    let save = |revision, groups: Vec<Vec<PageSelection>>, excluded_pages| {
        review(
            &course,
            "a",
            &batch.id,
            &ReviewScan {
                expected_revision: revision,
                groups,
                excluded_pages,
            },
        )
    };
    for (groups, excluded, message) in [
        (
            vec![vec![]],
            vec![1, 2, 3, 4],
            "Keep at least one page in each submission.",
        ),
        (
            vec![vec![page(1, 0), page(1, 0)]],
            vec![3, 4],
            "Include each scan page exactly once, or mark it as excluded.",
        ),
        (
            vec![vec![page(1, 45), page(2, 0)]],
            vec![3, 4],
            "Page rotations must be 0, 90, 180, or 270 degrees.",
        ),
    ] {
        assert_eq!(
            save(split.revision, groups, excluded)
                .unwrap_err()
                .to_string(),
            message
        );
    }
    let kept = split.groups[0].key.clone();
    let groups = vec![vec![page(1, 90), page(2, 0)], vec![page(4, 0)]];
    let saved = save(split.revision, groups, vec![3]).unwrap();
    // The same pages, turned, are the same group.
    assert_eq!(saved.groups[0].key, kept);
    assert_ne!(saved.groups[1].key, split.groups[1].key);
    assert_eq!(saved.excluded_pages, [3]);
}

#[test]
fn one_students_paper_is_uploaded_for_them() {
    let (_dir, course, _) = sample_course();
    course
        .write(|db| {
            db.execute(
                "INSERT INTO students VALUES ('s', '77', 'Ann', 'Li', NULL, 1)",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let paper = split_range(&sample(SCAN), 7..15).unwrap();
    let add = |bytes: &[u8], sid| {
        accept_paper(
            &course,
            "a",
            received(&course, bytes),
            "ann.pdf",
            Whose::Chosen(sid),
            None,
            PaperMarks::default(),
        )
    };
    assert_eq!(
        add(&paper, "78").unwrap_err().to_string(),
        "No student on the roster has SID 78."
    );
    let (batch, job) = add(&paper, "77").unwrap();
    assert_eq!(
        batch.message,
        "Waiting to process the submission for Ann Li."
    );
    assert_eq!(
        conflict(add(&split_range(&paper, 0..7).unwrap(), "77")),
        "An upload for Ann Li is already on the Scans page."
    );
    work(&course, &job);
    let batch = get(&course, "a", &batch.id).unwrap();
    assert_eq!(batch.status, ScanStatus::Ready, "{}", batch.message);
    let made = submissions::document(&course, "a", batch.groups[0].submission_id.unwrap()).unwrap();
    assert_eq!(
        (made.student_name.as_str(), made.student_id.as_str()),
        ("Ann Li", "77")
    );
    assert_eq!(
        add(&paper, "77").unwrap_err().to_string(),
        "Ann Li already has a submission."
    );
}

#[test]
fn a_late_paper_is_added_beside_the_first_and_keeps_its_mark() {
    let (_dir, course, _) = sample_course();
    course
        .write(|db| {
            db.execute(
                "INSERT INTO students VALUES ('s', '77', 'Ann', 'Li', NULL, 1)",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let scan = sample(SCAN);
    let add = |pages, marks| {
        let paper = split_range(&scan, pages).unwrap();
        let upload = received(&course, &paper);
        accept_paper(
            &course,
            "a",
            upload,
            "ann.pdf",
            Whose::Chosen("77"),
            None,
            marks,
        )
    };
    let (_, job) = add(7..15, PaperMarks::default()).unwrap();
    work(&course, &job);

    let late = PaperMarks {
        late: true,
        additional: false,
    };
    assert_eq!(
        add(15..23, late).unwrap_err().to_string(),
        "Ann Li already has a submission."
    );
    let another = PaperMarks {
        late: true,
        additional: true,
    };
    let (batch, job) = add(15..23, another).unwrap();
    work(&course, &job);
    let batch = get(&course, "a", &batch.id).unwrap();
    assert_eq!(batch.status, ScanStatus::Ready, "{}", batch.message);
    let id = batch.groups[0].submission_id.unwrap();
    let marks = || -> Vec<(i64, bool)> {
        course
            .submissions("a")
            .unwrap()
            .into_iter()
            .map(|paper| (paper.id, paper.late))
            .collect()
    };
    // Both papers are there; only the one added as late says so.
    let first = marks()[0].0;
    assert_eq!(marks(), [(first, false), (id, true)]);

    // Marking changes no score.
    let scores = || course.submissions("a").unwrap()[0].question_scores.clone();
    let before = scores();
    assert!(
        submissions::set_late(&course, "a", first, true)
            .unwrap()
            .late
    );
    assert_eq!(scores(), before);
    assert!(
        !submissions::set_late(&course, "a", first, false)
            .unwrap()
            .late
    );
    assert_eq!(
        submissions::set_late(&course, "a", 999, true)
            .unwrap_err()
            .to_string(),
        "Submission not found."
    );

    // Removing and restoring keeps the mark.
    removal::remove(&course, "a", id, None).unwrap();
    removal::restore(&course, "a", id, None).unwrap();
    assert_eq!(marks(), [(first, false), (id, true)]);

    // A removal saved before there was a mark still comes back, as not late.
    removal::remove(&course, "a", id, None).unwrap();
    course
        .write(|db| {
            db.execute(
                "UPDATE removed_submissions
                 SET snapshot=json_remove(snapshot, '$.submission.late')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    removal::restore(&course, "a", id, None).unwrap();
    assert_eq!(marks(), [(first, false), (id, false)]);

    // Made again from its returned pages, the paper has the mark it had when
    // it was removed.
    submissions::set_late(&course, "a", id, true).unwrap();
    removal::remove(&course, "a", id, None).unwrap();
    let returned = get(&course, "a", &batch.id).unwrap();
    let request = ProcessScan {
        expected_revision: returned.revision,
        acknowledge_findings: true,
        assignment_version: None,
        group_versions: BTreeMap::new(),
    };
    let (_, job) = process(&course, "a", &batch.id, &request).unwrap();
    work(&course, &job);
    let again = get(&course, "a", &batch.id).unwrap();
    assert_eq!(again.status, ScanStatus::Ready, "{}", again.message);
    let new = again.groups[0].submission_id.unwrap();
    assert_eq!(marks(), [(first, false), (new, true)]);
}

/// A scan record written before papers could be late has neither field.
#[test]
fn an_older_scan_record_opens_with_no_mark() {
    let group: ScanGroup = serde_json::from_value(json!({ "key": "k", "pages": [] })).unwrap();
    assert!(!group.late && !group.additional);
    let written = serde_json::to_value(&group).unwrap();
    assert!(written.get("late").is_none() && written.get("additional").is_none());
}

#[test]
fn a_paper_cut_from_the_scan_holds_only_its_pages() {
    let scan = sample(SCAN);
    let source = PageSource::open(&scan).unwrap();
    let paper = source.write(&[(8, 0), (7, 90)]).unwrap();
    assert!(
        paper.len() * 8 < scan.len(),
        "{} of {}",
        paper.len(),
        scan.len()
    );
    let (paper, whole) = (
        PdfDocument::open(paper).unwrap(),
        PdfDocument::open(scan).unwrap(),
    );
    assert_eq!(paper.page_count(), 2);
    assert_eq!(
        paper.render_page(0, 40).unwrap(),
        whole.render_page(8, 40).unwrap()
    );
    let (turned, upright) = (
        paper.page_pixels(1, 40).unwrap(),
        whole.page_pixels(7, 40).unwrap(),
    );
    assert_eq!(turned, (upright.1, upright.0));
    assert!(matches!(source.write(&[]), Err(PdfError::NothingChosen)));
}

#[test]
fn found_areas_names_and_marked_choices_need_no_hand_work() {
    let (_dir, course, _) = sample_course();
    course
        .write(|db| {
            db.execute(
                "UPDATE outlines SET regions=json_set(regions, '$.questions', json('[]'),
                 '$.fields.name', NULL)",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let (_, job) = crate::answer_areas::start(&course, "a", None).unwrap();
    work(&course, &job.unwrap());
    let outline = crate::outline::assignment_outline(&course, "a", None).unwrap();
    let check = outline.area_check.unwrap();
    assert_eq!(
        (check.status.as_str(), check.reasons),
        ("unchecked", vec![])
    );

    let (batch, job) = accept(&course, "a", received(&course, &sample(SCAN)), "class.pdf").unwrap();
    work(&course, &job.unwrap());
    let batch = get(&course, "a", &batch.id).unwrap();
    let request = ProcessScan {
        expected_revision: batch.revision,
        acknowledge_findings: true,
        assignment_version: None,
        group_versions: BTreeMap::new(),
    };
    let (_, job) = process(&course, "a", &batch.id, &request).unwrap();
    work(&course, &job);

    // Without a roster a paper says what is written on it, to be checked.
    let papers = course.submissions("a").unwrap();
    assert_eq!(papers.len(), 5);
    assert!(papers.iter().all(|paper| paper.read_from_page));
    let ids: Vec<&str> = papers
        .iter()
        .map(|paper| paper.student_id.as_str())
        .collect();
    assert_eq!(ids, ["523479", "123654", "785314", "483216", "1420769"]);
    // Typed in a script font, which is hard to read.
    assert_eq!(papers[4].student_name, "Ivan Altaf");

    // What each student circled on questions 5 and 6, read off by eye; the
    // key says B for both, for 2 points.
    let circled = [["B", "B"], ["B", "C"], ["B", "B"], ["B", "C"], ["B", "C"]];
    for (paper, letters) in papers.iter().zip(circled) {
        let answers = submissions::answers(&course, "a", paper.id).unwrap();
        for (question, letter) in ["q5", "q6"].iter().zip(letters) {
            let answer = answers.iter().find(|a| a.question.id == *question).unwrap();
            assert_eq!(answer.response_text, letter, "{} {question}", paper.id);
            let points = if letter == "B" { 2.0 } else { 0.0 };
            assert_eq!(answer.points_awarded, Some(points));
        }
    }

    // A person's choice stays when the rest is matched to the roster.
    submissions::set_student(&course, "a", papers[1].id, "Chosen By Hand", "1").unwrap();
    let refused = crate::identity::match_papers(&course, "a").unwrap_err();
    assert!(refused.to_string().contains("Add students to the roster"));
    for (first, last, sid) in [
        ("Gabby", "Mendez", "523479"),
        ("Alex", "Rivera", "785314"),
        ("Ivan", "Altaf", "1420769"),
        ("Zed", "Absent", "999001"),
    ] {
        let details = crate::roster::StudentDetails {
            first_name: first.into(),
            last_name: last.into(),
            sid: sid.into(),
            email: None,
        };
        crate::roster::add_student(&course, &details).unwrap();
    }
    let counts = crate::identity::match_papers(&course, "a").unwrap();
    assert_eq!(
        (counts.matched, counts.ambiguous, counts.unmatched),
        (3, 0, 1)
    );
    let papers = course.submissions("a").unwrap();
    let names: Vec<&str> = papers.iter().map(|p| p.student_name.as_str()).collect();
    assert_eq!(
        (names[0], names[1], names[2], names[4]),
        (
            "Gabby Mendez",
            "Chosen By Hand",
            "Alex Rivera",
            "Ivan Altaf"
        )
    );
    let unsure: Vec<bool> = papers.iter().map(|p| p.read_from_page).collect();
    assert_eq!(unsure, [false, false, false, true, false]);
}

/// Two sheets of white paper with strokes on them, as a scanner makes them.
/// The second is darker, so a picture tells which one it came from.
fn own_sheets() -> Vec<u8> {
    let sheets = [70u8, 20].map(|ink| {
        let mut sheet = gradercraft_vision::Rgb::filled(850, 1100, [255; 3]);
        for line in 0..9 {
            for stroke in 0..12 {
                let mark = gradercraft_vision::Rgb::filled(9, 24, [ink; 3]);
                sheet.paste(&mark, 110 + stroke * 41 + line * 3, 100 + line * 90);
            }
        }
        let image = image::RgbImage::from_raw(850, 1100, sheet.data).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        crate::canvas::photos::photo_page(&png.into_inner(), None)
            .unwrap()
            .0
    });
    crate::pdf::merge_pdfs(&[&sheets[0], &sheets[1]]).unwrap()
}

/// A paper on the student's own sheets, from being recognised to its boxes
/// staying put when the class's outline changes.
#[test]
fn a_paper_on_own_sheets_gets_boxes_of_its_own() {
    let (_dir, course, places) = sample_course();
    let upload = received(&course, &own_sheets());
    let (batch, job) = accept_paper(
        &course,
        "a",
        upload,
        "own.pdf",
        Whose::Unknown,
        None,
        PaperMarks::default(),
    )
    .unwrap();
    work(&course, &job);
    let batch = get(&course, "a", &batch.id).unwrap();
    let paper = batch.groups[0].submission_id.expect(&batch.message);

    // Every question shows both whole pages, nothing was read, and the paper
    // asks for a look.
    let answers = submissions::answers(&course, "a", paper).unwrap();
    assert_eq!(answers.len(), places.len());
    for answer in &answers {
        assert_eq!(answer.response_image_url, answers[0].response_image_url);
        assert!(answer.response_image_height > answer.response_image_width);
        assert!(answer.response_text.is_empty() && answer.points_awarded.is_none());
    }
    let looks = || -> Vec<LookReason> {
        submissions::needs_look(&course, "a")
            .unwrap()
            .into_iter()
            .map(|entry| entry.reason)
            .collect()
    };
    assert!(looks().contains(&LookReason::OwnPaper));
    assert!(!looks().contains(&LookReason::PagesMissing));

    let (first, second) = (places[0].0.clone(), places[1].0.clone());
    submissions::save_grade(
        &course,
        "a",
        paper,
        &first,
        &GradeEdit {
            request_id: uuid::Uuid::new_v4(),
            expected_context_revision: answers[0].context_revision.clone(),
            expected_revision: answers[0].revision.clone(),
            rubric_labels: vec![],
            analysis: "Good".into(),
            score_mode: ScoreMode::Manual,
            points_awarded: Some(1.0),
            confirm_assigned: false,
        },
        None,
    )
    .unwrap();

    // ----- Boxes drawn on this paper -----
    let shown = submissions::paper_boxes(&course, "a", paper).unwrap();
    assert!(shown.unchecked && shown.own_paper);
    let region = |page, y| RegionBox {
        page,
        bbox: [0.1, y, 0.5, 0.1],
    };
    let mut update = PaperBoxesUpdate {
        revision: shown.revision.clone(),
        own_paper: true,
        no_name: false,
        name_box: Some(region(1, 0.0)),
        id_box: None,
        questions: vec![QuestionBoxes {
            question_id: first.clone(),
            boxes: vec![region(1, 0.2), region(2, 0.3)],
        }],
    };
    let saved = submissions::save_paper_boxes(&course, "a", paper, &update, None).unwrap();
    assert!(!saved.unchecked);
    assert_ne!(saved.revision, shown.revision);
    let boxed = submissions::answer(&course, "a", paper, &first).unwrap();
    // Two pieces, one under the other, at 200 dots per inch.
    assert_eq!(
        (boxed.response_image_width, boxed.response_image_height),
        (Some(850), Some(440))
    );
    assert_eq!(boxed.points_awarded, Some(1.0));
    assert!(boxed.page_changed, "a grade given before is to be checked");
    let other = submissions::answer(&course, "a", paper, &second).unwrap();
    assert_eq!(other, answers[1], "a question without a box is untouched");
    assert!(!looks().contains(&LookReason::OwnPaper));
    let listed = &course.submissions("a").unwrap()[0];
    assert_eq!(listed.own_paper, Some(crate::course::OwnPaper::Checked));
    assert!(listed.name_image_url.is_some());

    // Drawn on an older state, or wrongly: nothing changes.
    assert!(matches!(
        submissions::save_paper_boxes(&course, "a", paper, &update, None),
        Err(SubmissionError::Conflict(_))
    ));
    update.revision = saved.revision.clone();
    update.questions[0].boxes[0].page = 3;
    assert!(matches!(
        submissions::save_paper_boxes(&course, "a", paper, &update, None),
        Err(SubmissionError::Invalid(message)) if message.contains("the paper has 2")
    ));

    // ----- The class's outline changes -----
    let outline = crate::outline::assignment_outline(&course, "a", None).unwrap();
    let mut value = serde_json::to_value(&outline.outline).unwrap();
    for question in value["questions"].as_array_mut().unwrap() {
        for part in question["parts"].as_array_mut().unwrap() {
            part["boxes"][0]["bbox"] = json!([0.2, 0.6, 0.3, 0.1]);
        }
        if let Some(bbox) = question["boxes"].get_mut(0) {
            bbox["bbox"] = json!([0.2, 0.6, 0.3, 0.1]);
        }
    }
    let moved: outline_edit::OutlineUpdate = serde_json::from_value(json!({
        "version": outline.version, "revision": outline.revision, "outline": value,
    }))
    .unwrap();
    outline_edit::save_outline(&course, "a", &moved).unwrap();
    work(&course, &ScanJob::recut("a"));
    assert!(unfinished(&course).unwrap().is_empty());
    let now = submissions::answers(&course, "a", paper).unwrap();
    assert_eq!(now[0].response_image_url, boxed.response_image_url);
    assert_eq!(now[1].response_image_url, other.response_image_url);

    // ----- The two sheets change places: the boxes go with them -----
    let groups = vec![ArrangeGroup {
        key: batch.groups[0].key.clone(),
        pages: batch.groups[0].pages.iter().rev().cloned().collect(),
    }];
    let arranged = ArrangeScan {
        expected_revision: get(&course, "a", &batch.id).unwrap().revision,
        groups,
        excluded_pages: vec![],
    };
    let (_, job) = arrange(&course, "a", &batch.id, &arranged).unwrap();
    work(&course, &job);
    let turned = submissions::paper_boxes(&course, "a", paper).unwrap();
    assert_eq!(turned.questions[0].boxes, [region(2, 0.2), region(1, 0.3)]);
    let same = submissions::answer(&course, "a", paper, &first).unwrap();
    assert_eq!(same.response_image_url, boxed.response_image_url);

    // ----- "It is the printed assignment" puts the printed boxes back -----
    let printed = PaperBoxesUpdate {
        revision: turned.revision,
        own_paper: false,
        no_name: false,
        name_box: None,
        id_box: None,
        questions: vec![],
    };
    submissions::save_paper_boxes(&course, "a", paper, &printed, None).unwrap();
    let back = submissions::answer(&course, "a", paper, &first).unwrap();
    // 0.3 by 0.1 of a Letter page, as the outline has it now.
    assert_eq!(
        (back.response_image_width, back.response_image_height),
        (Some(510), Some(220))
    );
    assert_eq!(course.submissions("a").unwrap()[0].own_paper, None);
}

/// What the scan check says of a scan: each finding's kind and pages.
fn found(batch: &ScanBatch) -> Vec<(&str, Vec<u32>)> {
    let findings = batch.findings.iter();
    findings
        .map(|finding| (finding.kind.as_str(), finding.pages.clone()))
        .collect()
}

#[test]
fn an_upside_down_page_is_one_problem_until_it_is_turned() {
    let (_dir, course, _) = sample_course();
    // The second student's paper, its third page fed in the wrong way round.
    let paper = split_range(&sample(SCAN), 7..15).unwrap();
    let scan = crate::pdf::rotate_page(&paper, 2, 180).unwrap();
    let (batch, job) = accept(&course, "a", received(&course, &scan), "one.pdf").unwrap();
    work(&course, &job.unwrap());
    let batch = get(&course, "a", &batch.id).unwrap();
    assert_eq!(found(&batch), [("turned", vec![3])]);
    assert_eq!(batch.findings[0].turn, Some(180));

    // Apply makes the same edit as turning the page by hand.
    let mut pages = batch.groups[0].pages.clone();
    pages[2].rotation = 180;
    let edit = |revision, pages| ReviewScan {
        expected_revision: revision,
        groups: vec![pages],
        excluded_pages: vec![],
    };
    let turned = review(&course, "a", &batch.id, &edit(batch.revision, pages)).unwrap();
    assert!(turned.findings.is_empty());
    // Undoing it brings the problem back.
    let before = batch.groups[0].pages.clone();
    let undone = review(&course, "a", &batch.id, &edit(turned.revision, before)).unwrap();
    assert_eq!(found(&undone), [("turned", vec![3])]);
}

#[test]
fn a_scan_without_a_template_is_checked_by_its_text_and_only_once() {
    let (_dir, course, _) = sample_course();
    course
        .write(|db| Ok(db.execute("DELETE FROM outlines", []).map(|_| ())?))
        .unwrap();
    let pages = split_range(&sample(SCAN), 7..9).unwrap();
    let scan = crate::pdf::rotate_page(&pages, 1, 90).unwrap();
    let (batch, job) = accept(&course, "a", received(&course, &scan), "two.pdf").unwrap();
    assert!(job.is_none());
    let split = |revision, count| AnalyzeScan {
        expected_revision: revision,
        mode: SplitMode::Fixed,
        pages_per_submission: Some(count),
    };
    let (_, job) = analyze(&course, "a", &batch.id, &split(batch.revision, 2)).unwrap();
    work(&course, &job);
    let first = get(&course, "a", &batch.id).unwrap();
    assert_eq!(found(&first), [("turned", vec![2])]);
    assert_eq!(first.findings[0].turn, Some(270));

    // Splitting again uses what was found: a mark left in the record stays.
    let mut marked = first;
    marked.page_checks.get_mut(&1).unwrap().blank = true;
    save_changed(&course, "a", &mut marked).unwrap();
    let (_, job) = analyze(&course, "a", &batch.id, &split(marked.revision, 1)).unwrap();
    work(&course, &job);
    let again = get(&course, "a", &batch.id).unwrap();
    assert_eq!(again.groups.len(), 2);
    assert_eq!(found(&again), [("turned", vec![2]), ("blank", vec![1])]);
}

/// Numbers that look random and are the same every time (the SplitMix64
/// generator), for writing that differs from page to page.
struct Shaky(u64);

impl Shaky {
    /// A number from `from` up to `to`.
    fn between(&mut self, from: f32, to: f32) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        from + (to - from) * ((mixed >> 40) as f32 / (1u64 << 24) as f32)
    }
}

/// A page of the printed assignment as a scanner gives it back: a picture,
/// moved a little and slightly gray, with `lines` lines of handwriting-like
/// strokes over the whole page, some across what is printed.
fn written_on(page: &crate::pdf::RenderedPage, lines: usize, seed: u64) -> Vec<u8> {
    let (width, height) = (page.width, page.height);
    let mut hand = Shaky(seed);
    let (dx, dy) = (
        hand.between(-9.0, 9.0) as i64,
        hand.between(-9.0, 9.0) as i64,
    );
    let printed = image::RgbImage::from_raw(width, height, page.rgb.clone()).unwrap();
    let mut scan = image::RgbImage::from_fn(width, height, |x, y| {
        let from = |at: u32, by: i64, size: u32| {
            u32::try_from(i64::from(at) - by)
                .ok()
                .filter(|&at| at < size)
        };
        match (from(x, dx, width), from(y, dy, height)) {
            (Some(x), Some(y)) => image::Rgb(
                printed
                    .get_pixel(x, y)
                    .0
                    .map(|v| 20 + (f32::from(v) * 0.9) as u8),
            ),
            _ => image::Rgb([250; 3]),
        }
    });
    let mut dot = |x: f32, y: f32| {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (x, y) = (x as u32 + dx, y as u32 + dy);
            if x < width && y < height {
                scan.put_pixel(x, y, image::Rgb([45, 45, 70]));
            }
        }
    };
    for line in 0..lines {
        let mut y = height as f32 * (0.04 + 0.92 * (line as f32 + 0.5) / lines as f32);
        let mut x = width as f32 * hand.between(0.1, 0.2);
        let end = width as f32 * hand.between(0.6, 0.9);
        // Short straight strokes up and down, joined like letters of a word.
        while x < end {
            let (to_x, to_y) = (x + hand.between(2.0, 9.0), y + hand.between(-11.0, 11.0));
            for step in 0..12 {
                let part = step as f32 / 12.0;
                dot(x + (to_x - x) * part, y + (to_y - y) * part);
            }
            (x, y) = (
                to_x,
                height as f32 * (0.04 + 0.92 * (line as f32 + 0.5) / lines as f32),
            );
            if hand.between(0.0, 1.0) < 0.12 {
                x += 14.0; // The space between two words.
            }
        }
    }
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(scan)
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

/// A course with an assignment of `extra` extra pages, and a class scan of
/// its papers: for each paper, how many lines are written on every page.
/// Returns also how many pages the assignment has.
fn with_extra_pages(
    extra: u32,
    papers: &[usize],
) -> (tempfile::TempDir, Course, String, Vec<u8>, usize) {
    use crate::pdf::generate::{Op, PageOps, Rect, canvas, fonts::Fonts};
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
    let key = format!(
        "---\ntitle: Loops\nblank_pages: {extra}\n---\n\n\
         - (5 points) What does a loop do?\n  - **Space**\n    - rest of page\n\
         - (5 points) Name two kinds of loops and say when you use each.\n"
    );
    let id = assignments::create(&course, &key).unwrap().id;
    crate::template::generate_template(&course, &id, None, None).unwrap();
    let printed = crate::template::assignment_pdf(&course, &id, None).unwrap();
    let printed = PdfDocument::open(printed).unwrap();
    let count = printed.page_count();
    let mut pages = Vec::new();
    for (paper, &lines) in papers.iter().enumerate() {
        for index in 0..count {
            let page = printed.render_page(index, 200).unwrap();
            let seed = (paper * 100 + index) as u64;
            // The questions' own pages are written on as usual; it is the
            // extra pages that must stand being filled from edge to edge.
            let lines = if index < 2 { lines.min(12) } else { lines };
            let photo = written_on(&page, lines, seed);
            let (picture, _) = canvas::Picture::load("page.jpg", photo).unwrap();
            pages.push(PageOps {
                ops: vec![Op::Image {
                    rect: Rect::new(0.0, 0.0, 612.0, 792.0),
                    picture,
                }],
            });
        }
    }
    let scan = canvas::render_pdf(&pages, 612.0, 792.0, &Fonts::new()).unwrap();
    (dir, course, id, scan, count)
}

/// Extra pages look alike to a person, so each must be told from the others
/// and from the questions' pages by its pattern, written on or not.
#[test]
fn extra_pages_are_recognised_by_number_and_are_not_blank() {
    for extra in [1, 2, 5] {
        // Nothing written, half a page and a full page of writing.
        let papers = [0, 12, 30];
        let (_dir, course, id, scan, count) = with_extra_pages(extra, &papers);
        assert_eq!(count, 2 + extra as usize);
        let (batch, job) = accept(&course, &id, received(&course, &scan), "class.pdf").unwrap();
        work(&course, &job.unwrap());
        let batch = get(&course, &id, &batch.id).unwrap();
        assert_eq!(batch.pages_per_submission, Some(count as u32));

        let matches = page_matches(&batch.template_scores);
        for (number, found) in &matches {
            let printed = (number - 1) % count as u32 + 1;
            assert_eq!(
                found.printed_page,
                Some(printed),
                "{extra} extra, scan page {number}: {:?}",
                batch.template_scores[number]
            );
        }
        assert_eq!(matches.len(), count * papers.len());
        // Not blank, in order, none missing and none twice.
        assert!(batch.page_checks.values().all(|check| !check.blank));
        assert_eq!(found(&batch), [], "{extra} extra");
        let sizes = |batch: &ScanBatch| -> Vec<usize> {
            batch.groups.iter().map(|group| group.pages.len()).collect()
        };
        assert_eq!(sizes(&batch), [count; 3]);
        assert!(
            batch
                .groups
                .iter()
                .all(|group| group.scan_warnings.is_empty())
        );
    }
}

/// Splitting by what is printed also works when a student kept an extra page.
#[test]
fn papers_are_split_by_print_with_an_extra_page_missing() {
    // Each paper has two pages of questions and two extra ones. The second
    // paper's first extra page is left out of the scan.
    let (_dir, course, id, whole, count) = with_extra_pages(2, &[0, 12, 30]);
    assert_eq!(count, 4);
    let scan = crate::pdf::split_pages(&whole, &[0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11]).unwrap();
    let (batch, job) = accept(&course, &id, received(&course, &scan), "class.pdf").unwrap();
    work(&course, &job.unwrap());
    let batch = get(&course, &id, &batch.id).unwrap();
    let (_, job) = analyze(
        &course,
        &id,
        &batch.id,
        &AnalyzeScan {
            expected_revision: batch.revision,
            mode: SplitMode::Printed,
            pages_per_submission: Some(4),
        },
    )
    .unwrap();
    work(&course, &job);
    let batch = get(&course, &id, &batch.id).unwrap();
    let papers: Vec<Vec<u32>> = batch.groups.iter().map(ScanGroup::numbers).collect();
    assert_eq!(
        papers,
        [vec![1, 2, 3, 4], vec![5, 6, 7], vec![8, 9, 10, 11]],
        "{}",
        batch.message
    );
    // Which one is missing is known, though extra pages look alike.
    assert!(
        batch.groups[1]
            .scan_warnings
            .contains(&"No scan page looks like page 3 of the assignment.".to_string()),
        "{:?}",
        batch.groups[1].scan_warnings
    );
}

#[test]
fn extra_pages_have_no_boxes_and_last_pages_may_be_kept() {
    let (_dir, course, id, scan, count) = with_extra_pages(1, &[10]);
    let outline = crate::outline::assignment_outline(&course, &id, None).unwrap();
    let boxes = outline.outline.questions.iter().flat_map(|q| &q.boxes);
    assert!(boxes.map(|b| b.page).all(|page| page < count as i64));

    // Two of the three pages are handed in: the last is not missed.
    let short = split_range(&scan, 0..count - 1).unwrap();
    let (batch, job) = accept(&course, &id, received(&course, &short), "short.pdf").unwrap();
    if let Some(job) = job {
        work(&course, &job);
    }
    let batch = get(&course, &id, &batch.id).unwrap();
    let (_, job) = analyze(
        &course,
        &id,
        &batch.id,
        &AnalyzeScan {
            expected_revision: batch.revision,
            mode: SplitMode::Fixed,
            pages_per_submission: Some(count as u32 - 1),
        },
    )
    .unwrap();
    work(&course, &job);
    let batch = get(&course, &id, &batch.id).unwrap();
    assert!(
        batch.groups[0].scan_warnings.is_empty(),
        "{:?}",
        batch.groups
    );
}
