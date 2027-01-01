use super::*;
use crate::pdf::split_range;

fn sample_pdf(pages: usize) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/Course Assignment Scan/Entire Course Submission Scan.pdf");
    split_range(&std::fs::read(path).unwrap(), 0..pages).unwrap()
}

/// A course with one assignment, `a`.
fn course_with_assignment() -> (tempfile::TempDir, Course) {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
    course
        .write(|db| {
            db.execute("INSERT INTO assignments VALUES ('a', 'A', '')", [])?;
            db.execute("INSERT INTO assignments VALUES ('b', 'B', '')", [])?;
            Ok(())
        })
        .unwrap();
    (dir, course)
}

fn upload(
    course: &Course,
    assignment: &str,
    bytes: &[u8],
    name: &str,
) -> Result<ScanBatch, ScanError> {
    let mut received = ScanUpload::new(course)?;
    received.write(bytes)?;
    // As `accept` does, before the split starts (`pipeline_tests.rs`).
    let received = check_upload(received)?;
    let _guard = coordinate();
    add_batch(course, assignment, received, name)
}

fn uploads_left(course: &Course) -> usize {
    std::fs::read_dir(assignments_dir(course))
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(".upload-"))
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn an_upload_is_kept_as_it_came_and_the_same_content_is_one_batch() {
    let (_dir, course) = course_with_assignment();
    let content = sample_pdf(3);
    let first = upload(&course, "a", &content, "scan.pdf").unwrap();
    assert_eq!(
        (first.page_count, first.status, first.revision, first.mode),
        (3, ScanStatus::Uploaded, 1, ScanMode::Fixed)
    );
    assert_eq!(first.message, "Choose how to separate this scan.");
    assert!(!first.started && first.groups.is_empty());
    let again = upload(&course, "a", &content, "renamed.pdf").unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!(again.filename, "scan.pdf");
    let (_, path) = original(&course, "a", &first.id).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), content);
    assert_eq!(list(&course, "a").unwrap().len(), 1);
    assert_eq!(uploads_left(&course), 0);
    // The same content in another assignment is its own batch.
    let other = upload(&course, "b", &content, "scan.pdf").unwrap();
    assert_ne!(other.id, first.id);
}

#[test]
fn a_batch_is_not_found_in_another_assignment_or_by_a_bad_id() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(2), "s.pdf").unwrap();
    let message = |e: Result<ScanBatch, ScanError>| e.unwrap_err().to_string();
    assert_eq!(message(get(&course, "b", &batch.id)), "Scan not found.");
    assert_eq!(message(get(&course, "a", "../x")), "Scan not found.");
    assert_eq!(
        message(get(&course, "a", &batch.id.to_uppercase())),
        "Scan not found."
    );
    assert_eq!(
        message(get(&course, "nope", &batch.id)),
        "Assignment not found."
    );
    assert_eq!(
        message(get(&course, "../a", &batch.id)),
        "Assignment not found."
    );
}

#[test]
fn a_file_that_is_not_a_usable_pdf_leaves_no_batch() {
    let (_dir, course) = course_with_assignment();
    let refused = upload(&course, "a", b"not pdf", "bad.pdf").unwrap_err();
    assert!(matches!(refused, ScanError::Invalid(_)));
    assert!(
        refused
            .to_string()
            .starts_with("Could not open this scan. "),
        "{refused}"
    );
    assert!(list(&course, "a").unwrap().is_empty());
    assert_eq!(uploads_left(&course), 0);
}

#[test]
fn an_upload_over_the_limit_is_refused() {
    let (_dir, course) = course_with_assignment();
    let mut received = ScanUpload::new(&course).unwrap().with_limit(10);
    let refused = received.write(&sample_pdf(1)).unwrap_err();
    assert!(matches!(refused, ScanError::TooLarge(_)));
    assert_eq!(
        refused.to_string(),
        "This PDF exceeds the 250 MB limit. Split it into smaller files."
    );
    drop(received);
    assert_eq!(uploads_left(&course), 0);
}

#[test]
fn pages_are_drawn_once_and_cached() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(2), "s.pdf").unwrap();
    let small = page_png(&course, "a", &batch.id, 1, PageSize::Small).unwrap();
    assert_eq!(&small[..8], b"\x89PNG\r\n\x1a\n");
    // IHDR width and height: a letter page whose longest side is about 320 (a whole number of dpi).
    let size = |png: &[u8]| {
        (
            u32::from_be_bytes(png[16..20].try_into().unwrap()),
            u32::from_be_bytes(png[20..24].try_into().unwrap()),
        )
    };
    let (w, h) = size(&small);
    assert!(h.abs_diff(320) <= 4 && w < h, "{w}x{h}");
    let cached = scans_root(&course, "a")
        .join(&batch.id)
        .join("thumbnails/1-small.png");
    assert!(cached.is_file());
    // A cached picture is served as it is.
    std::fs::write(&cached, b"cached").unwrap();
    assert_eq!(
        page_png(&course, "a", &batch.id, 1, PageSize::Small).unwrap(),
        b"cached"
    );
    let large = page_png(&course, "a", &batch.id, 2, PageSize::Large).unwrap();
    assert!(size(&large).1.abs_diff(1400) <= 14);
    for page in [0, 3, -1] {
        let missing = page_png(&course, "a", &batch.id, page, PageSize::Small).unwrap_err();
        assert!(matches!(missing, ScanError::NotFound(_)));
        assert_eq!(missing.to_string(), "Scan page not found.");
    }
}

#[test]
fn remove_and_restore_keep_the_original_and_refuse_stale_revisions() {
    let (_dir, course) = course_with_assignment();
    let content = sample_pdf(2);
    let batch = upload(&course, "a", &content, "s.pdf").unwrap();
    let stale = remove(&course, "a", &batch.id, 5).unwrap_err();
    assert!(matches!(stale, ScanError::Conflict(_)));
    assert_eq!(
        stale.to_string(),
        "This scan changed. Reload it before removing."
    );
    // Only a removed scan can be restored.
    assert_eq!(
        restore(&course, "a", &batch.id, 1).unwrap_err().to_string(),
        "This scan changed. Reload it before restoring."
    );
    let removed = remove(&course, "a", &batch.id, 1).unwrap();
    assert_eq!((removed.status, removed.revision), (ScanStatus::Removed, 2));
    assert_eq!(
        removed.message,
        "Scan removed from intake. Its original PDF is preserved and can be restored."
    );
    assert!(restore(&course, "a", &batch.id, 1).is_err());
    let restored = restore(&course, "a", &batch.id, 2).unwrap();
    assert_eq!(
        (restored.status, restored.revision),
        (ScanStatus::Uploaded, 3)
    );
    assert_eq!(
        restored.message,
        "Scan restored. Review its page groups before processing."
    );
    let (_, path) = original(&course, "a", &batch.id).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), content);
    // The same content found again is the same batch, removed or not.
    assert_eq!(
        upload(&course, "a", &content, "s.pdf").unwrap().id,
        batch.id
    );
}

/// Change a stored record, as the later slices' jobs will.
fn edit(course: &Course, id: &str, change: impl FnOnce(&mut ScanBatch)) -> ScanBatch {
    let mut batch = get(course, "a", id).unwrap();
    change(&mut batch);
    save_changed(course, "a", &mut batch).unwrap();
    batch
}

fn group(key: &str, submission: Option<i64>, removed: Option<i64>) -> ScanGroup {
    ScanGroup {
        key: key.into(),
        pages: vec![PageSelection {
            number: 1,
            rotation: 0,
        }],
        submission_id: submission,
        scan_warnings: Vec::new(),
        error: String::new(),
        assignment_version: None,
        matched_version: None,
        student: None,
        student_matched: false,
        removed_submission: removed,
        late: false,
        additional: false,
    }
}

#[test]
fn restoring_goes_back_to_review_ready_or_failed_by_how_far_it_got() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(2), "s.pdf").unwrap();
    let mut revision = batch.revision;
    let mut check = |groups: Vec<ScanGroup>, started: bool, expected: ScanStatus, text: &str| {
        let changed = edit(&course, &batch.id, |b| {
            b.groups = groups;
            b.started = started;
            b.status = ScanStatus::Review;
        });
        let removed = remove(&course, "a", &batch.id, changed.revision).unwrap();
        let restored = restore(&course, "a", &batch.id, removed.revision).unwrap();
        revision = restored.revision;
        assert_eq!(restored.status, expected);
        assert!(restored.message.starts_with(text), "{}", restored.message);
    };
    let review = "Scan restored. Review";
    let kept = "Scan restored. Existing";
    check(
        vec![group("g", None, None)],
        false,
        ScanStatus::Review,
        review,
    );
    check(vec![], false, ScanStatus::Uploaded, review);
    check(
        vec![group("g", Some(1), None)],
        true,
        ScanStatus::Ready,
        kept,
    );
    check(
        vec![group("g", Some(1), None), group("h", None, Some(2))],
        true,
        ScanStatus::Review,
        kept,
    );
    check(
        vec![group("g", Some(1), None), group("h", None, None)],
        true,
        ScanStatus::Failed,
        kept,
    );
    assert!(revision > 1);
}

#[test]
fn a_scan_being_processed_cannot_be_removed_or_deleted() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(2), "s.pdf").unwrap();
    for status in [
        ScanStatus::Checking,
        ScanStatus::Queued,
        ScanStatus::Processing,
    ] {
        let busy = edit(&course, &batch.id, |b| b.status = status);
        assert_eq!(
            remove(&course, "a", &batch.id, busy.revision)
                .unwrap_err()
                .to_string(),
            "Wait for processing to finish before removing this scan."
        );
        assert_eq!(
            delete(&course, "a", &batch.id, busy.revision)
                .unwrap_err()
                .to_string(),
            "Wait for this scan to finish processing before deleting it."
        );
    }
    assert!(is_processing(&course, "a").unwrap());
    assert!(has_batches(&course, "a").unwrap());
    assert!(!has_batches(&course, "b").unwrap());
}

#[test]
fn deleting_a_scan_erases_its_files_and_the_submissions_made_from_it() {
    let (_dir, course) = course_with_assignment();
    let content = sample_pdf(2);
    let batch = upload(&course, "a", &content, "s.pdf").unwrap();
    let key = format!("scan-{}-g", batch.id);
    let batch = edit(&course, &batch.id, |b| {
        b.groups = vec![group("g", Some(7), None)];
        b.started = true;
        b.status = ScanStatus::Ready;
    });
    page_png(&course, "a", &batch.id, 1, PageSize::Small).unwrap();
    // A paper's leftover working folder, and the submission with its rows.
    let work = assignments_dir(&course).join("a/submissions").join(&key);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("work.submission.md"), "Student work").unwrap();
    course
        .write(|db| {
            db.execute(
                "INSERT INTO submissions VALUES ('a', 7, '', NULL, ?1, 0)",
                [&key],
            )?;
            db.execute("INSERT INTO answers VALUES ('a', 7, 'q1', 'x')", [])?;
            db.execute(
                "INSERT INTO removed_submissions VALUES ('a', 8, ?1, '{}', NULL, NULL, 'now')",
                [&key],
            )?;
            Ok(())
        })
        .unwrap();
    let stale = delete(&course, "a", &batch.id, batch.revision - 1).unwrap_err();
    assert_eq!(
        stale.to_string(),
        "This scan changed. Reload it before deleting."
    );
    assert!(original(&course, "a", &batch.id).is_ok());

    delete(&course, "a", &batch.id, batch.revision).unwrap();

    assert!(matches!(
        get(&course, "a", &batch.id),
        Err(ScanError::NotFound(_))
    ));
    assert!(list(&course, "a").unwrap().is_empty());
    assert!(!work.exists());
    let left = |table: &str| -> i64 {
        course
            .read(
                |db| Ok(db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?),
            )
            .unwrap()
    };
    assert_eq!(
        (
            left("submissions"),
            left("answers"),
            left("removed_submissions")
        ),
        (0, 0, 0)
    );
    let events: i64 = course
        .read(|db| {
            Ok(db.query_row(
                "SELECT count(*) FROM events WHERE kind='submission' AND submission_id=7",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(events, 1);
    assert!(
        std::fs::read_dir(assignments_dir(&course))
            .unwrap()
            .flatten()
            .all(|e| !e
                .file_name()
                .to_string_lossy()
                .starts_with(".deleted-scan-"))
    );
    // The same PDF can be uploaded again, as a new batch.
    let again = upload(&course, "a", &content, "s.pdf").unwrap();
    assert_ne!(again.id, batch.id);
}

#[test]
fn a_removed_scan_can_be_deleted() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(2), "s.pdf").unwrap();
    let removed = remove(&course, "a", &batch.id, batch.revision).unwrap();
    delete(&course, "a", &batch.id, removed.revision).unwrap();
    assert!(list(&course, "a").unwrap().is_empty());
}

#[test]
fn a_scan_that_cannot_be_moved_stays_and_its_papers_come_back() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(2), "s.pdf").unwrap();
    let key = format!("scan-{}-g", batch.id);
    let batch = edit(&course, &batch.id, |b| {
        b.groups = vec![group("g", None, None)];
        b.status = ScanStatus::Review;
    });
    let work = assignments_dir(&course).join("a/submissions").join(&key);
    std::fs::create_dir_all(&work).unwrap();
    // The submission row cannot be removed: a trigger refuses it.
    course
        .write(|db| {
            db.execute(
                "INSERT INTO submissions VALUES ('a', 7, '', NULL, ?1, 0)",
                [&key],
            )?;
            db.execute_batch(
                "CREATE TRIGGER no_delete BEFORE DELETE ON submissions
                 BEGIN SELECT RAISE(ABORT, 'locked'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    assert!(delete(&course, "a", &batch.id, batch.revision).is_err());
    assert!(work.is_dir());
    assert!(original(&course, "a", &batch.id).is_ok());
    assert_eq!(
        get(&course, "a", &batch.id).unwrap().revision,
        batch.revision
    );
    assert!(
        std::fs::read_dir(assignments_dir(&course))
            .unwrap()
            .flatten()
            .all(|e| !e
                .file_name()
                .to_string_lossy()
                .starts_with(".deleted-scan-"))
    );
}

#[test]
fn work_interrupted_by_a_restart_can_be_retried() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(2), "s.pdf").unwrap();
    let busy = edit(&course, &batch.id, |b| b.status = ScanStatus::Checking);
    let idle = upload(&course, "b", &sample_pdf(1), "t.pdf").unwrap();
    recover(&course).unwrap();
    let after = get(&course, "a", &batch.id).unwrap();
    assert_eq!(after.status, ScanStatus::Failed);
    assert_eq!(after.revision, busy.revision + 1);
    assert_eq!(
        after.message,
        "Processing was interrupted. Retry to continue; completed submissions are preserved."
    );
    assert_eq!(get(&course, "b", &idle.id).unwrap(), idle);
}

#[test]
fn a_stored_record_reads_and_shows_every_field() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(2), "s.pdf").unwrap();
    let json = serde_json::json!({
        "id": batch.id, "filename": "s.pdf", "sha256": batch.sha256, "page_count": 2,
        "created_at": "2026-12-17T09:30:00.123456+00:00", "status": "review", "revision": 4,
        "mode": "printed", "pages_per_submission": 1,
        "groups": [{
            "key": "g1", "pages": [{"number": 1, "rotation": 90}], "submission_id": null,
            "scan_warnings": ["Short."], "error": "", "assignment_version": null,
            "matched_version": "A", "student": {"student_id": "1001", "name": "Ada Lovelace"},
            "removed_submission": null,
        }],
        "excluded_pages": [2], "findings": [{
            "kind": "turned", "severity": "high", "detail": "Upside down.", "pages": [1],
            "turn": 180, "order": [], "must_check": true,
        }],
        "message": "Review.", "started": false, "assignment_version": null,
        "template_scores": {"1": {"A": [3, 4]}},
        "undo_arrangements": [{"groups": {"g1": [{"number": 1, "rotation": 0}]}, "excluded_pages": []}],
    });
    let path = scans_root(&course, "a").join(&batch.id).join("batch.json");
    // What looking at the pages found is kept, but not shown.
    let mut stored = json.clone();
    stored["page_checks"] = serde_json::json!({"1": {"turn": 180, "dpi": 300}});
    std::fs::write(&path, stored.to_string()).unwrap();
    let read = get(&course, "a", &batch.id).unwrap();
    assert_eq!(read.page_checks[&1].turn, Some(180));
    assert_eq!(read.status, ScanStatus::Review);
    assert_eq!(read.groups[0].pages[0].rotation, 90);
    assert_eq!(read.template_scores[&1]["A"], vec![3, 4]);
    let shown = read.to_json();
    let mut expected = json;
    // Too few matches to say which printed page it is.
    expected["page_matches"] = serde_json::json!({ "1": { "version": "A", "printed_page": null } });
    assert_eq!(shown, expected);
}

#[test]
fn a_record_with_only_the_required_fields_gets_the_defaults() {
    let (_dir, course) = course_with_assignment();
    let batch = upload(&course, "a", &sample_pdf(1), "s.pdf").unwrap();
    let path = scans_root(&course, "a").join(&batch.id).join("batch.json");
    std::fs::write(
        &path,
        serde_json::json!({
            "id": batch.id, "filename": "s.pdf", "sha256": "x", "page_count": 1,
            "created_at": "2026-01-01T00:00:00+00:00", "status": "uploaded", "mode": "fixed",
        })
        .to_string(),
    )
    .unwrap();
    let read = get(&course, "a", &batch.id).unwrap();
    assert_eq!(read.revision, 1);
    assert_eq!(read.message, "Choose how to separate this scan.");
    assert!(read.groups.is_empty() && read.template_scores.is_empty());
}

#[test]
fn the_list_carries_the_upload_limits() {
    let listed = list_json(&[]);
    assert_eq!(
        listed,
        serde_json::json!({"batches": [], "max_file_bytes": 262144000, "max_pages": 3000})
    );
}
