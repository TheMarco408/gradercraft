//! Reading and drafting from end to end, with a service that answers what it
//! is told to and keeps what it was sent.

use super::*;
use crate::ai_setup::{AiSetup, Asked, Reply, Web, WebError};
use crate::canvas::send::JobStatus;
use crate::key_store::MemoryStore;
use crate::pdf::PdfDocument;
use crate::pdf::generate::{QuestionInput, TemplateSpec, generate_template_pdf};
use crate::qa::normalize_points;
use crate::submissions::{SourceSegment, SubmissionDocument, SubmissionQuestion, publish};
use base64::Engine;
use gradercraft_vision::{Rgb, read_both_ways, read_text};
use serde_json::{Value, json};
use std::sync::Arc;

const KEY: &str = "---\ntitle: Quiz\n---\n\n- (4 points) Why?\n  - **Correct**\n    - because\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-2)\n    - Incorrect (-4)\n";

type Answering = Arc<dyn Fn(&Value) -> (u16, Value) + Send + Sync>;

#[derive(Clone)]
struct Service {
    sent: Arc<Mutex<Vec<Value>>>,
    /// Until it is set up, it only says it is there.
    set_up: Arc<AtomicBool>,
    answer: Answering,
}

impl Web for Service {
    fn ask(&self, asked: Asked) -> Result<Reply, WebError> {
        let body = asked.body.ok_or_else(|| WebError("refused".into()))?;
        if !self.set_up.load(Ordering::SeqCst) {
            let (status, body) = says(json!("ready"));
            return Ok(Reply { status, body });
        }
        let (status, body) = {
            let answer = (self.answer)(&body);
            self.sent.lock().unwrap().push(body);
            answer
        };
        Ok(Reply { status, body })
    }
}

/// A model's answer, as the service wraps it.
fn says(value: Value) -> (u16, Value) {
    let body = json!({
        "content": [{"type": "text", "text": value.to_string()}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 10, "output_tokens": 2},
    });
    (200, body)
}

struct Place {
    _dir: tempfile::TempDir,
    course: Course,
    setup: AiSetup,
    service: Service,
    question: String,
}

fn place(answer: impl Fn(&Value) -> (u16, Value) + Send + Sync + 'static) -> Place {
    place_with(KEY, answer)
}

/// A course whose assignment has this answer key.
fn place_with(key: &str, answer: impl Fn(&Value) -> (u16, Value) + Send + Sync + 'static) -> Place {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
    let regions = json!({
        "source": {"pages": 1},
        "fields": {"name": {"page": 1, "bbox": [0.0, 0.0, 0.2, 0.05]}},
        "questions": [],
    });
    course
        .write(|db| {
            db.execute("INSERT INTO assignments VALUES ('a', 'Quiz', ?1)", [key])?;
            db.execute(
                "INSERT INTO students VALUES ('1', '20451133', 'Andy', 'Cortes', NULL, 1)",
                [],
            )?;
            db.execute(
                "INSERT INTO outlines VALUES ('a', '', 'x', ?1)",
                [regions.to_string()],
            )?;
            Ok(())
        })
        .unwrap();
    let service = Service {
        sent: Arc::default(),
        set_up: Arc::default(),
        answer: Arc::new(answer),
    };
    let keys = Arc::new(MemoryStore::default());
    let setup = AiSetup::new(dir.path(), keys, Box::new(service.clone()), |_| None);
    assert!(setup.add("anthropic", "sk-secret").unwrap().ok);
    setup.choose("anthropic", true).unwrap();
    service.set_up.store(true, Ordering::SeqCst);
    let question =
        crate::submissions::graded_questions(&crate::qa::parse_qa_markdown(key).unwrap().questions)
            [0]
        .id
        .clone();
    Place {
        _dir: dir,
        course,
        setup,
        service,
        question,
    }
}

impl Place {
    fn paper(&self, name: &str, id: &str, text: &str, picture: Option<&Rgb>) -> i64 {
        let path = picture.map(|picture| crop::keep_picture(&self.course, picture).unwrap());
        let paper = SubmissionDocument {
            student_name: name.into(),
            student_id: id.into(),
            questions: vec![SubmissionQuestion {
                question_id: self.question.clone(),
                response_text: text.into(),
                response_image_path: path,
                source_segments: vec![SourceSegment {
                    page_number: 1,
                    bbox_norm: [0.0, 0.0, 1.0, 0.5],
                }],
                ..SubmissionQuestion::default()
            }],
            ..SubmissionDocument::default()
        };
        publish(
            &self.course,
            "a",
            paper,
            &Default::default(),
            &format!("{name}{text}"),
        )
        .unwrap()
    }

    fn answer(&self, paper: i64) -> Answer {
        submissions::answer(&self.course, "a", paper, &self.question).unwrap()
    }

    fn read(&self) -> reading::ReadJob {
        let job = Mutex::default();
        reading::read_answers(&self.course, "a", &self.setup, &job, &|| false);
        job.into_inner().unwrap()
    }

    fn draft(&self) -> grades::DraftJob {
        let (job, _) = grades::plan(&self.course, "a", &self.setup).unwrap();
        let job = Mutex::new(job);
        grades::draft_grades(&self.course, "a", &self.setup, &job, &|| false);
        job.into_inner().unwrap()
    }

    fn sent(&self) -> Vec<Value> {
        self.service.sent.lock().unwrap().clone()
    }
}

/// A printed page that says `text`: the top half of it.
fn page_saying(text: &str) -> Rgb {
    let points = normalize_points(4.0, "t").unwrap();
    let pdf = generate_template_pdf(
        &[QuestionInput::plain("q1", points, text)],
        &TemplateSpec::letter("Quiz"),
    )
    .unwrap()
    .pdf;
    let page = PdfDocument::open(pdf).unwrap().render_page(0, 150).unwrap();
    let (width, height) = (page.width as usize, page.height as usize);
    let page = Rgb {
        width,
        height,
        data: page.rgb,
    };
    page.crop(0, 0, width, height / 2).unwrap()
}

/// What can still be read in the picture of a request.
fn words_in(request: &Value) -> String {
    let picture = &request["messages"][0]["content"][0]["source"]["data"];
    let png = base64::engine::general_purpose::STANDARD
        .decode(picture.as_str().unwrap())
        .unwrap();
    let image = image::load_from_memory(&png).unwrap().to_rgb8();
    let picture = Rgb {
        width: image.width() as usize,
        height: image.height() as usize,
        data: image.into_raw(),
    };
    let lines = read_text(&picture).unwrap();
    lines
        .iter()
        .map(|line| format!("{}\n", line.text))
        .collect()
}

#[test]
fn answers_are_read_without_the_students_name_or_id_leaving() {
    let place = place(|_| says(json!({"text": " because it rains "})));
    let picture = page_saying("Signed by Andy Cortes with number 20451133 because it rains");
    let paper = place.paper("Andy Cortes", "20451133", "", Some(&picture));
    let typed = place.paper("Bo Li", "", "typed", Some(&picture));

    let plan = reading::plan(&place.course, "a", &place.setup).unwrap();
    assert_eq!((plan.unread, plan.students), (1, 1));
    let confirm = plan.confirm.unwrap();
    assert!(
        confirm.starts_with("1 answer picture from 1 student will be sent to api.anthropic.com."),
        "{confirm}"
    );
    assert!(place.sent().is_empty());

    let job = place.read();
    assert_eq!(
        (job.status, job.total, job.read),
        (JobStatus::Done, 1, 1),
        "{job:?}"
    );
    let answer = place.answer(paper);
    assert_eq!(answer.response_text, "because it rains");
    assert_eq!(answer.response_source.as_deref(), Some("vision-model"));
    assert_eq!(answer.response_provider.as_deref(), Some("anthropic"));
    assert_eq!(place.answer(typed).response_text, "typed");
    // A grade can be saved against it: its context is the new text's.
    assert_eq!(
        answer.context_revision,
        submissions::context_revision(&answer.question, "because it rains")
    );

    let sent = place.sent();
    assert_eq!(sent.len(), 1);
    let words = words_in(&sent[0]);
    assert!(words.contains("rains"), "{words}");
    for hidden in ["Andy", "Cortes", "2045"] {
        assert!(!words.contains(hidden), "{hidden} in {words}");
    }
    let log = place.course.root().join(crate::course::DATABASE);
    let log = std::fs::read_to_string(log.with_file_name(sent::FILE)).unwrap();
    assert!(
        log.contains("\"painted\":true") && log.contains("\"input_tokens\":10"),
        "{log}"
    );
    assert!(!log.contains("Andy") && !log.contains("rains"));
}

#[test]
fn a_reading_that_matches_the_key_is_scored_without_drafting() {
    let place = place(|_| says(json!({"text": "Because"})));
    let blank = Rgb::filled(300, 100, [255; 3]);
    let paper = place.paper("A", "", "", Some(&blank));
    assert_eq!(place.read().read, 1);
    let answer = place.answer(paper);
    assert_eq!(answer.points_awarded, Some(4.0));
    assert_eq!(answer.rubric_labels, ["Correct"]);
    // The key gave the points, not the AI: nothing is left to draft or confirm.
    assert_eq!(answer.analysis, "");
    assert!(grades::plan(&place.course, "a", &place.setup).is_err());
}

#[test]
fn a_picture_is_read_upright_and_upside_down_at_once() {
    let page = page_saying("Signed by Andy Cortes because it rains");
    let [upright, turned] = read_both_ways(&page).unwrap();
    assert_eq!(upright, read_text(&page).unwrap());
    let [other, again] = read_both_ways(&page.upside_down()).unwrap();
    for lines in [&upright, &again] {
        assert!(lines.iter().any(|line| line.text.contains("Andy Cortes")));
    }
    for lines in [&turned, &other] {
        assert!(!lines.iter().any(|line| line.text.contains("Andy")));
    }
}

#[test]
fn a_service_without_credit_stops_the_work_and_says_why() {
    let place = place(|_| {
        let error = json!({"error": {"message": "Your credit balance is too low sk-secret"}});
        (400, error)
    });
    let blank = Rgb::filled(300, 100, [255; 3]);
    for name in ["A", "B", "C"] {
        place.paper(name, "", "", Some(&blank));
    }
    let job = place.read();
    assert_eq!((job.status, job.read), (JobStatus::Failed, 0));
    assert!(
        !job.message.is_empty() && !job.message.contains("sk-secret"),
        "{job:?}"
    );
}

#[test]
fn nothing_is_sent_once_stopped_or_without_consent() {
    let place = place(|_| says(json!({"text": "x"})));
    let blank = Rgb::filled(300, 100, [255; 3]);
    let paper = place.paper("A", "", "", Some(&blank));
    let job = Mutex::default();
    reading::read_answers(&place.course, "a", &place.setup, &job, &|| true);
    assert_eq!(job.into_inner().unwrap().status, JobStatus::Cancelled);
    place.setup.choose("ollama", false).unwrap();
    let job = place.read();
    assert_eq!(job.status, JobStatus::Failed);
    assert!(place.sent().is_empty());
    assert_eq!(place.answer(paper).response_text, "");
}

#[test]
fn identical_answers_are_drafted_once_and_unsure_ones_left() {
    let place = place(|asked| {
        let prompt = asked["messages"][0]["content"][0]["text"].as_str().unwrap();
        let sure = if prompt.contains("perhaps") {
            0.4
        } else {
            0.92
        };
        says(json!({
            "rationale": "Right reason.", "rubric_labels": ["Correct"], "confidence": sure,
        }))
    });
    let one = place.paper("Andy Cortes", "20451133", "because, says Andy", None);
    let two = place.paper("Bo Li", "", "because, says Andy", None);
    let unsure = place.paper("Cy Ray", "", "perhaps", None);

    let (_, plan) = grades::plan(&place.course, "a", &place.setup).unwrap();
    assert_eq!((plan.images, plan.calls), (0, 2));
    let job = place.draft();
    assert_eq!(job.status, JobStatus::Done, "{job:?}");
    let run = &job.questions[0];
    assert_eq!(
        (run.drafted, run.low_confidence, run.errors),
        (2, 1, 0),
        "{run:?}"
    );
    let sent = place.sent();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|asked| !asked.to_string().contains("Andy")));
    for paper in [one, two] {
        let answer = place.answer(paper);
        assert_eq!(answer.points_awarded, Some(4.0));
        assert_eq!(
            answer.analysis,
            "[AI · 92% · claude-haiku-5-5 (anthropic)] Right reason."
        );
    }
    assert_eq!(place.answer(unsure).points_awarded, None);
    // Only the unsure one is left to draft.
    let (_, plan) = grades::plan(&place.course, "a", &place.setup).unwrap();
    assert_eq!(plan.calls, 1);
}

#[test]
fn a_rubric_is_drafted_from_the_answers_after_consent() {
    let place = place(|_| {
        says(json!({"rationale": "Common.", "partial_credit": [
            {"description": "No reason", "deduction": 1, "comment": "Say why."},
        ]}))
    });
    let input = |send_to_cloud, expected: &str| rubric::RubricDraftInput {
        version: None,
        answers: None,
        expected_answers: vec![expected.into()],
        send_to_cloud,
    };
    let draft = |input| {
        rubric::draft(
            &place.course,
            "a",
            &place.question,
            &input,
            &place.setup,
            &|| false,
        )
    };
    assert!(matches!(
        draft(input(true, "because")),
        Err(WorkError::Invalid(_))
    ));
    place.paper("Andy Cortes", "20451133", "it just does, Andy", None);
    assert!(matches!(
        draft(input(false, "because")),
        Err(WorkError::Refused(_))
    ));
    assert!(matches!(
        draft(input(true, "other")),
        Err(WorkError::Refused(_))
    ));
    assert!(place.sent().is_empty());
    let drafted = draft(input(true, "because")).unwrap();
    assert_eq!((drafted.sample_count, drafted.student_count), (1, 1));
    assert_eq!(drafted.rubric[1].points_delta, Some(-1.0));
    assert!(!place.sent()[0].to_string().contains("Andy"));
}

#[test]
fn a_choice_question_without_a_correct_choice_is_not_drafted() {
    let key =
        "---\ntitle: Quiz\n---\n\n- (2 points) Pick\n  - **Choices**\n    - A) x\n    - B) y\n";
    let place = place_with(key, |_| {
        says(json!({"rationale": "", "rubric_labels": ["Incorrect"], "confidence": 0.99}))
    });
    let paper = place.paper("Andy Cortes", "20451133", "A", None);
    let refused = grades::plan(&place.course, "a", &place.setup).unwrap_err();
    assert!(
        refused.to_string().contains("Choose the correct choices"),
        "{refused}"
    );
    // Also when a job was planned before the correct choice was taken away.
    let job = Mutex::new(grades::DraftJob {
        questions: vec![grades::QuestionRun {
            question_id: "q1".into(),
            ..grades::QuestionRun::default()
        }],
        ..grades::DraftJob::default()
    });
    grades::draft_grades(&place.course, "a", &place.setup, &job, &|| false);
    assert_eq!(place.answer(paper).points_awarded, None);
    assert!(place.sent().is_empty());
}
