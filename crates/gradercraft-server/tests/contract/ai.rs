//! Reading answers and drafting grades and rubrics with AI. The service is
//! a stand-in (see `setup_and_copies`); nothing reaches the network.

use super::*;
use gradercraft_core::course::Course;
use gradercraft_core::pdf::RenderedPage;
use gradercraft_core::submissions::{SubmissionDocument, SubmissionQuestion, publish};
use gradercraft_core::template::add_asset;
use serde_json::json;

/// One answer of `QUIZ`: text, or a blank picture still to be read.
fn written(folder: &std::path::Path, one: &str, name: &str, text: &str) {
    let course = Course::open(folder).unwrap();
    let blank = RenderedPage {
        width: 120,
        height: 60,
        rgb: vec![255; 120 * 60 * 3],
    };
    let picture = add_asset(&course, &blank.to_png().unwrap(), "png").unwrap();
    let paper = SubmissionDocument {
        student_name: name.into(),
        questions: vec![SubmissionQuestion {
            question_id: "q1".into(),
            response_text: text.into(),
            response_image_path: text.is_empty().then_some(picture),
            ..SubmissionQuestion::default()
        }],
        ..SubmissionDocument::default()
    };
    let id = one.rsplit('/').next().unwrap();
    publish(&course, id, paper, &Default::default(), name).unwrap();
}

async fn use_cloud(scratch: &Scratch, one: &str) {
    let setup = format!("{}/setup/ai", one.split("/assignments").next().unwrap());
    let key = Some(json!({ "name": "anthropic", "key": "good" }));
    let (status, said) = call(scratch, "POST", &format!("{setup}/services"), key).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let choice = Some(json!({ "provider": "anthropic", "accept_cloud": true }));
    let (status, said) = call(scratch, "PUT", &format!("{setup}/provider"), choice).await;
    assert_eq!(status, StatusCode::OK, "{said}");
}

#[tokio::test]
async fn answers_are_read_after_the_teacher_agrees_to_send_them() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    written(&folder, &one, "Ann Lee", "");
    let base = format!("{one}/read-answers");

    // Without an AI the plan says why, and starting is refused.
    let (status, plan) = call(&scratch, "GET", &format!("{base}/plan"), None).await;
    assert_eq!(
        (status, keys(&plan)),
        (StatusCode::OK, schema_keys("ReadPlan"))
    );
    assert_eq!(
        (&plan["unread"], &plan["handwriting_ai"]),
        (&json!(1), &json!(false))
    );
    assert!(plan["ai_problem"].is_string() && plan["confirm"].is_null());
    let (status, said) = call(&scratch, "POST", &base, Some(json!({}))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert_eq!(call(&scratch, "GET", &base, None).await.1, Value::Null);

    use_cloud(&scratch, &one).await;
    let (_, plan) = call(&scratch, "GET", &format!("{base}/plan"), None).await;
    let confirm = plan["confirm"].as_str().unwrap();
    assert!(confirm.contains("api.anthropic.com"), "{confirm}");
    for refused in [json!({}), json!({ "reader": "tesseract" })] {
        let (status, said) = call(&scratch, "POST", &base, Some(refused)).await;
        assert_eq!(
            (status, keys(&said)),
            (StatusCode::CONFLICT, vec!["detail".into()])
        );
    }
    let (status, _) = call(&scratch, "POST", &base, Some(json!({ "reader": "x" }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let go = Some(json!({ "send_to_cloud": true }));
    let (status, job) = call(&scratch, "POST", &base, go.clone()).await;
    assert_eq!(
        (status, keys(&job)),
        (StatusCode::OK, schema_keys("ReadJob"))
    );
    let job = until(&scratch, &base, |job| job["status"] == "done").await;
    assert_eq!((&job["read"], &job["total"]), (&json!(1), &json!(1)));
    let (_, answer) = call(
        &scratch,
        "GET",
        &format!("{one}/submissions/1/answers/q1"),
        None,
    )
    .await;
    assert_eq!(answer["response_text"], "two", "{answer}");
    let (status, _) = call(&scratch, "POST", &base, go).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let cancel = format!("{base}/cancel");
    assert_eq!(
        call(&scratch, "POST", &cancel, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&scratch, "DELETE", &base, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(call(&scratch, "GET", &base, None).await.1, Value::Null);
}

#[tokio::test]
async fn grades_are_drafted_then_approved_by_a_person() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    written(&folder, &one, "Ann Lee", "two, says Ann Lee");
    use_cloud(&scratch, &one).await;
    let base = format!("{one}/ai-drafts");
    let (status, plan) = call(&scratch, "GET", &format!("{base}/plan"), None).await;
    assert_eq!(
        (status, keys(&plan)),
        (StatusCode::OK, schema_keys("DraftPlan"))
    );
    let (status, job) = call(&scratch, "POST", &base, None).await;
    assert_eq!(
        (status, keys(&job)),
        (StatusCode::OK, schema_keys("DraftJob"))
    );
    assert_eq!(keys(&job["questions"][0]), schema_keys("QuestionRun"));
    let job = until(&scratch, &base, |job| job["status"] == "done").await;
    assert_eq!(job["questions"][0]["drafted"], 1, "{job}");
    let (status, said) = call(&scratch, "GET", &format!("{base}/plan"), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");

    let at = format!("{one}/submissions/1/answers/q1");
    let (_, answer) = call(&scratch, "GET", &at, None).await;
    assert_eq!(answer["points_awarded"], 2.0);
    let review = Some(json!({
        "expected_revision": answer["revision"],
        "expected_context_revision": answer["context_revision"],
    }));
    let at = format!("{at}/ai-review");
    let (status, saved) = call(&scratch, "POST", &at, review.clone()).await;
    assert_eq!(
        (status, keys(&saved)),
        (StatusCode::OK, schema_keys("GradeSaveResult"))
    );
    let analysis = saved["answer"]["analysis"].as_str().unwrap();
    assert!(
        analysis.contains("confirmed") && analysis.ends_with("Right."),
        "{analysis}"
    );
    assert_eq!(saved["answer"]["points_awarded"], 2.0);
    assert_eq!(
        call(&scratch, "POST", &at, review).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(&scratch, "POST", &at, Some(json!({}))).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let cancel = format!("{base}/cancel");
    assert_eq!(
        call(&scratch, "POST", &cancel, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&scratch, "DELETE", &base, None).await.0,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn saving_another_score_over_an_ai_draft_reviews_it() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    written(&folder, &one, "Ann Lee", "two, says Ann Lee");
    use_cloud(&scratch, &one).await;
    let base = format!("{one}/ai-drafts");
    let (status, _) = call(&scratch, "POST", &base, None).await;
    assert_eq!(status, StatusCode::OK);
    until(&scratch, &base, |job| job["status"] == "done").await;

    let at = format!("{one}/submissions/1/answers/q1");
    let (_, drafted) = call(&scratch, "GET", &at, None).await;
    // A save as the Grade page sends it, against the answer as it is now.
    let save = |answer: &Value, grade: Value| {
        let mut edit = json!({
            "request_id": uuid(),
            "expected_revision": answer["revision"],
            "expected_context_revision": answer["context_revision"],
        });
        edit.as_object_mut()
            .unwrap()
            .extend(grade.as_object().unwrap().clone());
        Some(edit)
    };

    // The same rubric items with a longer comment: still the AI's grade.
    let comment = format!("{} Well done.", drafted["analysis"].as_str().unwrap());
    let same = json!({ "rubric_labels": drafted["rubric_labels"], "analysis": comment });
    let (status, kept) = call(&scratch, "PUT", &at, save(&drafted, same)).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let analysis = kept["answer"]["analysis"].as_str().unwrap();
    assert_eq!(analysis, comment);
    assert!(!analysis.contains("overridden") && !analysis.contains("confirmed"));

    // The instructor types another score: the grade is theirs now.
    let other = json!({
        "rubric_labels": [], "analysis": comment,
        "score_mode": "manual", "points_awarded": 1.0,
    });
    let (status, changed) = call(&scratch, "PUT", &at, save(&kept["answer"], other)).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let analysis = changed["answer"]["analysis"].as_str().unwrap();
    assert!(
        analysis.contains("· overridden]") && analysis.ends_with("Well done."),
        "{analysis}"
    );
    assert_eq!(changed["answer"]["points_awarded"], 1.0);
    // Nothing is left to confirm.
    let review = Some(json!({
        "expected_revision": changed["answer"]["revision"],
        "expected_context_revision": changed["answer"]["context_revision"],
    }));
    let (status, _) = call(&scratch, "POST", &format!("{at}/ai-review"), review).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_rubric_is_drafted_for_the_editor() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    use_cloud(&scratch, &one).await;
    let base = format!("{one}/questions/q1/rubric/draft");
    let (status, _) = call(&scratch, "GET", &format!("{base}/plan"), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    written(&folder, &one, "Ann Lee", "three");
    let (status, plan) = call(&scratch, "GET", &format!("{base}/plan"), None).await;
    assert_eq!(
        (status, keys(&plan)),
        (StatusCode::OK, schema_keys("DraftPlan"))
    );
    let input = |send: bool| Some(json!({ "expected_answers": ["2"], "send_to_cloud": send }));
    assert_eq!(
        call(&scratch, "POST", &base, input(false)).await.0,
        StatusCode::CONFLICT
    );
    let (status, draft) = call(&scratch, "POST", &base, input(true)).await;
    assert_eq!(
        (status, keys(&draft)),
        (StatusCode::OK, schema_keys("RubricDraftResult")),
        "{draft}"
    );
    assert_eq!(draft["rubric"][1]["points_delta"], -1.0);
}

// ----- The teacher's own assistant -----

#[tokio::test]
async fn an_assistants_copy_is_made_merged_and_deleted() {
    use gradercraft_core::assistant::folder::Folder;
    use gradercraft_core::assistant::suggestions::{Fix, SuggestionKind};

    let scratch = Scratch::new(None);
    let (_, one, course) = assignment_with(&scratch, QUIZ).await;
    let base = format!("{one}/assistant");
    let copies = format!("{base}/copies");

    let (status, shown) = call(&scratch, "GET", &base, None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(keys(&shown), schema_keys("AssistantOverview"));
    assert_eq!(keys(&shown["prompts"]), schema_keys("AssistantPrompts"));
    assert_eq!(shown["can_grade"], false);
    let (status, said) = call(&scratch, "POST", &copies, Some(json!({}))).await;
    assert_eq!(
        (status, keys(&said)),
        (StatusCode::UNPROCESSABLE_ENTITY, vec!["detail".into()])
    );

    written(&course, &one, "Ann Lee", "because");
    written(&course, &one, "Bob Roy", "dunno");
    let (status, made) = call(&scratch, "POST", &copies, Some(json!({}))).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(keys(&made), schema_keys("AssistantCopy"));
    let (_, shown) = call(&scratch, "GET", &base, None).await;
    assert_eq!(shown["copies"][0], made);
    let (status, left) = call(&scratch, "GET", &format!("{base}/leftovers"), None).await;
    assert_eq!(
        (status, keys(&left), &left["copies"]),
        (StatusCode::OK, schema_keys("AssistantLeftovers"), &json!(1))
    );

    // The assistant at work.
    let folder = Folder::open(std::path::Path::new(made["path"].as_str().unwrap())).unwrap();
    let tasks = folder.tasks().unwrap();
    let label = tasks[0].question.rubric[0].label.clone();
    folder
        .grade(&tasks[0].id, &[label], 0.9, "fits", "opus")
        .unwrap();
    let fix = Fix {
        kind: SuggestionKind::Other,
        question: "q1".into(),
        message: "Two readings".into(),
        ..Fix::default()
    };
    folder.suggest(fix).unwrap();

    let copy = format!("{copies}/{}", made["name"].as_str().unwrap());
    let merge = format!("{copy}/merge");
    let (status, preview) = call(&scratch, "GET", &merge, None).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(keys(&preview), schema_keys("AssistantLines"));
    assert_eq!(preview["grades"], 1);
    let (status, merged) = call(&scratch, "POST", &merge, None).await;
    assert_eq!(status, StatusCode::OK, "{merged}");
    assert_eq!(
        (&merged["grades"], &merged["copy_deleted"]),
        (&json!(1), &json!(false))
    );

    let listed = format!("{copy}/suggestions");
    let (status, found) = call(&scratch, "GET", &listed, None).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(keys(&found[0]), schema_keys("AssistantSuggestion"));
    let accept = format!("{listed}/s1/accept");
    let (status, said) = call(&scratch, "POST", &accept, Some(json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    let (status, said) = call(&scratch, "POST", &format!("{listed}/s1/dismiss"), None).await;
    assert_eq!(
        (status, &said["lines"]),
        (StatusCode::OK, &json!(["s1 dismissed."]))
    );

    let (status, _) = call(&scratch, "DELETE", &copy, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for (method, uri) in [("DELETE", &copy), ("GET", &merge), ("GET", &listed)] {
        let (status, said) = call(&scratch, method, uri, None).await;
        assert_eq!(
            (status, keys(&said)),
            (StatusCode::NOT_FOUND, vec!["detail".into()])
        );
    }
    let (status, gone) = call(&scratch, "DELETE", &copies, None).await;
    assert_eq!(
        (status, keys(&gone), &gone["deleted"]),
        (
            StatusCode::OK,
            schema_keys("AssistantCopiesDeleted"),
            &json!(0)
        )
    );
}

/// On a system where the assistant is not fenced (Windows), no folder is
/// made for it until the teacher confirms they were told.
#[tokio::test]
async fn an_unfenced_assistant_needs_the_teachers_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::open(&dir.path().join("server")).unwrap();
    let settings = ServerSettings {
        session_key: SCRATCH_KEY.into(),
        ..ServerSettings::default()
    };
    let unfenced = Outside {
        assistant_fenced: false,
        ..outside()
    };
    let state = AppState::new(
        registry,
        "abcdef0123456789".into(),
        None,
        settings,
        unfenced,
    )
    .unwrap();
    let scratch = Scratch { dir, state };
    let (whole, one, course) = assignment_with(&scratch, QUIZ).await;
    written(&course, &one, "Ann Lee", "because");
    let base = format!("{one}/assistant");

    let (_, _, pdf) = raw(&scratch, "GET", &format!("{one}/pdf"), Vec::new()).await;
    let new = format!("{whole}/assistant/new-assignments?filename=a.pdf");
    for (uri, expected) in [
        (new.clone(), StatusCode::UNPROCESSABLE_ENTITY),
        (format!("{new}&confirm_unfenced=true"), StatusCode::CREATED),
    ] {
        let (status, said) = call_raw(&scratch, "POST", &uri, "application/pdf", pdf.clone()).await;
        assert_eq!(status, expected, "{said}");
    }

    let (_, shown) = call(&scratch, "GET", &base, None).await;
    assert_eq!(shown["assistant_fenced"], false);
    let copies = format!("{base}/copies");
    let (status, said) = call(&scratch, "POST", &copies, Some(json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(said["detail"].as_str().unwrap().contains("Windows"));
    let folders = format!("{base}/key-folders");
    let (status, _) = call(&scratch, "POST", &folders, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, shown) = call(&scratch, "GET", &base, None).await;
    assert_eq!(shown["copies"], json!([]));

    // Confirmed: made.
    let yes = json!({"confirm_unfenced": true});
    let (status, made) = call(&scratch, "POST", &copies, Some(yes.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let (status, made) = call(&scratch, "POST", &folders, Some(yes)).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");

    // Where the assistant is fenced, nothing needs confirming.
    let fenced = Scratch::new(None);
    let (_, one, _) = assignment_with(&fenced, QUIZ).await;
    let (_, shown) = call(&fenced, "GET", &format!("{one}/assistant"), None).await;
    assert_eq!(shown["assistant_fenced"], true);
}

#[tokio::test]
async fn an_assistants_grades_are_saved_or_wait_for_the_teacher() {
    let scratch = Scratch::new(None);
    let (_, one, course) = assignment_with(&scratch, QUIZ).await;
    written(&course, &one, "Ann Lee", "");
    let (_, papers) = call(&scratch, "GET", &format!("{one}/submissions"), None).await;
    let paper = &papers[0]["id"];
    let send = format!("{one}/agent-grades");
    let work = |paper: &Value| {
        json!({
            "actor": "agent:mine",
            "grades": [{"submission_id": paper, "question_id": "q1", "rubric_labels": ["Correct"]}],
            "readings": [{"submission_id": paper, "question_id": "q1", "text": "because"}],
        })
    };
    let (status, done) = call(&scratch, "POST", &send, Some(work(paper))).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(keys(&done), schema_keys("AgentGradesResult"));
    assert_eq!(keys(&done["outcomes"][0]), schema_keys("AgentGradeOutcome"));
    assert_eq!(
        keys(&done["readings"][0]),
        schema_keys("AgentReadingOutcome")
    );
    assert_eq!(done["outcomes"][0]["outcome"], "saved");
    assert_eq!(done["readings"][0]["outcome"], "saved");
    let (_, done) = call(&scratch, "POST", &send, Some(work(&json!(999)))).await;
    assert_eq!(done["outcomes"][0]["outcome"], "missing");
    let mut someone = work(paper);
    someone["actor"] = json!("teacher");
    for refused in [someone, json!({})] {
        let (status, said) = call(&scratch, "POST", &send, Some(refused)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    }
}

#[tokio::test]
async fn a_key_filled_in_by_hand_is_reviewed_before_it_counts() {
    let scratch = Scratch::new(None);
    let (_, one, _) = assignment_with(&scratch, QUIZ).await;
    let by_hand = format!("{one}/answer-import/handwritten/key-folder");
    let send = async |uri: String, bytes: Vec<u8>| {
        call_raw(&scratch, "POST", &uri, "application/octet-stream", bytes).await
    };
    for (query, bytes) in [
        ("", b"x".to_vec()),
        ("?filename=key.txt", b"x".to_vec()),
        ("?filename=key.pdf", b"x".to_vec()),
    ] {
        let (status, said) = send(format!("{by_hand}{query}"), bytes).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    }
    let (_, _, pdf) = raw(&scratch, "GET", &format!("{one}/pdf"), Vec::new()).await;
    let (status, made) = send(format!("{by_hand}?filename=Key.PDF"), pdf).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(keys(&made), schema_keys("AssistantKeyFolder"));

    let name = made["name"].as_str().unwrap();
    let preview = format!("{one}/answer-import/key-folders/{name}/preview");
    let (status, review) = call(&scratch, "POST", &preview, None).await;
    assert_eq!(status, StatusCode::OK, "{review}");
    assert_eq!(keys(&review), schema_keys("ImportReview"));
    let (status, _) = call(&scratch, "POST", &preview.replace(name, "other"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let folders = format!("{one}/assistant/key-folders");
    let (status, made) = call(&scratch, "POST", &folders, None).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(keys(&made), schema_keys("AssistantKeyFolder"));
    let adopt = format!("{folders}/use");
    let (status, done) = call(
        &scratch,
        "POST",
        &adopt,
        Some(json!({"name": made["name"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(keys(&done), schema_keys("AssistantLines"));
    let (status, _) = call(&scratch, "POST", &adopt, Some(json!({"name": "other"}))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Every route of the folders for copying a PDF into a new assignment.
#[tokio::test]
async fn an_assistant_copies_a_pdf_into_a_new_assignment() {
    use gradercraft_core::assistant::new_assignment::{Cut, Transcription};
    let scratch = Scratch::new(None);
    let (base, one, _) = assignment_with(&scratch, QUIZ).await;
    let folders = format!("{base}/assistant/new-assignments");
    let send = async |query: &str, bytes: Vec<u8>| {
        let uri = format!("{folders}{query}");
        call_raw(&scratch, "POST", &uri, "application/pdf", bytes).await
    };
    for (query, bytes, expected) in [
        ("", b"x".to_vec(), StatusCode::UNPROCESSABLE_ENTITY),
        (
            "?filename=a.txt",
            b"x".to_vec(),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "?filename=a.pdf",
            b"x".to_vec(),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "?filename=a.pdf",
            vec![0; gradercraft_core::template::MAX_TEMPLATE_BYTES + 1],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
    ] {
        let (status, said) = send(query, bytes).await;
        assert_eq!((status, keys(&said)), (expected, vec!["detail".into()]));
    }
    let (_, _, pdf) = raw(&scratch, "GET", &format!("{one}/pdf"), Vec::new()).await;
    let (status, made) = send("?filename=Old%20Quiz.PDF", pdf).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(keys(&made), schema_keys("NewAssignmentFolder"));
    assert_eq!(made["title"], "Old Quiz");

    let (status, listed) = call(&scratch, "GET", &folders, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(keys(&listed), schema_keys("NewAssignmentFolders"));
    assert_eq!(listed["folders"], json!([made]));
    assert_eq!(listed["assistant_fenced"], true);

    // Before the assistant wrote anything, and after.
    let folder = format!("{folders}/{}", made["name"].as_str().unwrap());
    let review = format!("{folder}/review");
    let (status, said) = call(&scratch, "POST", &review, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    let path = std::path::Path::new(made["path"].as_str().unwrap());
    let top = Cut {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 0.3,
    };
    let work = Transcription::around(path).unwrap();
    let picture = work.cut_picture(1, top, "graph").unwrap();
    let key =
        format!("---\ntitle: Old Quiz\n---\n\n- (3 points) Why?\n  - **Image**\n    - {picture}\n");
    std::fs::write(path.join("qa.md"), &key).unwrap();
    let (status, reviewed) = call(&scratch, "POST", &review, None).await;
    assert_eq!(status, StatusCode::OK, "{reviewed}");
    assert_eq!(keys(&reviewed), schema_keys("NewAssignmentReview"));
    assert_eq!(
        (&reviewed["questions"], &reviewed["total_points"]),
        (&json!(1), &json!(3.0))
    );
    // The editor accepts what came back, and shows its picture.
    let draft = Some(json!({ "qa_markdown": reviewed["qa_markdown"] }));
    let (status, shown) = call(&scratch, "POST", &format!("{base}/drafts/preview"), draft).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let (_, assignments) = call(&scratch, "GET", &format!("{base}/assignments"), None).await;
    assert_eq!(assignments.as_array().unwrap().len(), 1);

    std::fs::write(path.join("qa.md"), key.replace("graph.png", "gone.png")).unwrap();
    let (status, reviewed) = call(&scratch, "POST", &review, None).await;
    assert_eq!(
        (status, &reviewed["qa_markdown"]),
        (StatusCode::OK, &Value::Null)
    );
    assert_eq!(reviewed["errors"].as_array().unwrap().len(), 1);

    let (status, _) = call(&scratch, "DELETE", &folder, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!path.exists());
    for (method, uri) in [("DELETE", &folder), ("POST", &review)] {
        let (status, said) = call(&scratch, method, uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{said}");
    }
}

/// An instructor who is not the owner may create assignments, but not have
/// folders made on the owner's computer.
#[tokio::test]
async fn only_the_owner_has_a_pdf_copied_by_an_assistant() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 146", "Courses/a").await;
    add_staff(&folder, "prof@school.edu", "instructor");
    let prof = account(&scratch, "prof@school.edu").await;
    let base = format!("/courses/{course}/api/assistant/new-assignments");
    for (method, uri) in [
        ("GET", base.clone()),
        ("POST", format!("{base}?filename=a.pdf")),
        ("DELETE", format!("{base}/one")),
        ("POST", format!("{base}/one/review")),
    ] {
        let reply = remote(&scratch, method, &uri, Some(&prof), None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        let said = reply.body["detail"].as_str().unwrap();
        assert!(said.contains("who owns this course"), "{said}");
    }
}
