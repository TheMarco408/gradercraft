//! A copy of an assignment as the assistant works in it. Its answers are
//! never changed: what the assistant reads and grades is added to a list of
//! its own, which the teacher merges into the course.

use super::{Done, HIDDEN, KEY_FILE, Kind, Marker, PROVIDER, Purpose, refuse, write_within};
use crate::ai_work::tag::AiTag;
use crate::qa::scoring::RubricOptionKind;
use crate::qa::{QaDocument, format_g, media::image_path_error, parse_qa_markdown};
use crate::registry::utc_now_iso;
use crate::submissions::{
    Question, READ_ROUGHLY, RubricClash, graded_questions, points_for, rubric_clash,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};

const ANSWERS: &str = "answers.json";
const WORK: &str = "work.jsonl";
/// Where the pictures of answers are in a copy.
pub(super) const PICTURES: &str = "answers";
pub const DEFAULT_CONFIDENCE: f64 = 0.8;
const COMMENT_LIMIT: usize = 2000;
const READING_LIMIT: usize = 50_000;

/// What was done to an answer's picture before it went into the copy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PictureCheck {
    /// There is no picture.
    #[default]
    None,
    Kept,
    /// Something that could name the student is covered.
    Painted,
    /// It may show who the student is, so it stayed with the teacher.
    Withheld,
}

/// One student's answer, as it was when the copy was made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct KeptAnswer {
    /// The student's code.
    pub student: String,
    pub question: String,
    pub version: Option<String>,
    pub text: String,
    pub read_by: Option<String>,
    /// From the copy's folder.
    pub picture: Option<String>,
    pub check: PictureCheck,
    /// Given before the copy was made: not the assistant's to change.
    pub grade: Option<KeptGrade>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct KeptGrade {
    pub points: Option<f64>,
    pub labels: Vec<String>,
}

/// A grade the assistant suggests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SuggestedGrade {
    pub rubric_labels: Vec<String>,
    pub points: f64,
    pub confidence: f64,
    pub comment: String,
    pub model: String,
}

impl SuggestedGrade {
    /// The comment it is saved with in the course.
    pub fn analysis(&self) -> String {
        let model = match self.model.trim() {
            "" => "assistant",
            model => model,
        };
        AiTag {
            confidence: Some((self.confidence * 100.0).round() as u32),
            model: format!("{model} ({PROVIDER})"),
            ..AiTag::default()
        }
        .with(&self.comment)
    }
}

/// One line of what the assistant did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct WorkLine {
    at: String,
    task: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grade: Option<SuggestedGrade>,
}

/// The latest the assistant did with one answer.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Work {
    pub reading: Option<String>,
    pub grade: Option<SuggestedGrade>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Open,
    /// The assistant suggested a grade.
    Suggested,
    /// Graded before the copy was made.
    Graded,
    /// A choice question without a correct choice: nothing to grade against
    /// until the teacher chooses one.
    Waiting,
}

/// One answer to look at, with its question.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub id: String,
    pub version: Option<String>,
    pub question: Question,
    pub text: String,
    read_by: Option<String>,
    /// From the copy's folder.
    pub picture: Option<String>,
    check: PictureCheck,
    pub status: TaskStatus,
    points: Option<f64>,
    labels: Vec<String>,
    comment: String,
}

impl Task {
    /// The pictures printed with the question, from the copy's folder.
    pub fn figures(&self) -> impl Iterator<Item = &str> {
        let question = &self.question;
        let shown = question.images.iter().chain(&question.answer_images);
        shown.map(|image| image.src.as_str())
    }

    /// Nothing here can be graded from.
    fn unseen(&self) -> bool {
        self.picture.is_none() && self.text.trim().is_empty()
    }

    fn notes(&self) -> Vec<&'static str> {
        let mut notes = Vec::new();
        match self.check {
            PictureCheck::Withheld => notes.push(
                "The picture may show who the student is, so it stayed with the teacher. Grade \
                 from the text only if that is clearly enough, otherwise leave this one.",
            ),
            PictureCheck::Painted => notes.push(
                "Grey boxes cover a name or ID, and faint marks near them were turned white. \
                 Grade what is visible, and tell the teacher if part of the answer seems hidden.",
            ),
            PictureCheck::None | PictureCheck::Kept => {}
        }
        if self.read_by.as_deref() == Some(READ_ROUGHLY) {
            notes.push("The text was read roughly and is often wrong: go by the picture.");
        }
        if self.status == TaskStatus::Waiting {
            notes.push(
                "The teacher has not chosen the correct choice yet, so this cannot be graded. \
                 Suggest the answer for the key if you are sure of it.",
            );
        }
        notes
    }

    pub fn to_json(&self) -> Value {
        let question = &self.question;
        let rubric: Vec<Value> = question
            .rubric
            .iter()
            .map(|option| {
                let mut listed = json!({
                    "label": option.label,
                    "points": option.points_delta,
                    "kind": option.kind,
                    "selection": option.selection_mode,
                });
                if let Some(group) = &option.group {
                    listed["group"] = json!(group);
                    // Whether only one of the group may be chosen.
                    listed["pick_one"] = json!(option.pick_one);
                }
                listed
            })
            .collect();
        json!({
            "id": self.id,
            "question": question.id,
            "version": self.version,
            "type": question.question_type,
            "prompt": question.prompt,
            "figures": self.figures().collect::<Vec<_>>(),
            "points_possible": question.possible_points,
            "correct_answers": question.expected_answers,
            "correct_code": question.answer_code.as_ref().map(|code| &code.text),
            "rubric": rubric,
            "response_text": self.text,
            "read_by": self.read_by,
            "response_image": self.picture,
            "image_check": self.check,
            "notes": self.notes(),
            "status": self.status,
            "points": self.points,
            "chosen": self.labels,
            "comment": self.comment,
        })
    }
}

/// How far a copy is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub students: usize,
    pub open: usize,
    pub suggested: usize,
    pub graded_by_teacher: usize,
}

/// What became of one line of results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub line: usize,
    pub task: String,
    pub done: Result<String, String>,
}

/// A copy of an assignment, open for work.
#[derive(Debug, Clone)]
pub struct Folder {
    root: PathBuf,
    purpose: Purpose,
}

impl Folder {
    pub fn open(root: &Path) -> Done<Self> {
        match Marker::read(root) {
            Some(Marker {
                kind: Kind::Grading,
                purpose,
                ..
            }) => Ok(Self {
                root: root.to_path_buf(),
                purpose,
            }),
            Some(_) => refuse(format!(
                "{} is a folder for writing an assignment or its answer key; there is nothing to \
                 grade in it.",
                root.display()
            )),
            None => refuse(format!(
                "{} is not a copy made for an assistant.",
                root.display()
            )),
        }
    }

    /// The copy that `start` is in.
    pub fn around(start: &Path) -> Done<Self> {
        start
            .ancestors()
            .find(|folder| Marker::read(folder).is_some())
            .map_or_else(
                || {
                    refuse(
                        "This is not a copy made for an assistant. The teacher makes one on the \
                         assignment's AI assistant page; run this command inside it.",
                    )
                },
                Self::open,
            )
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    pub(super) fn hidden(&self, name: &str) -> PathBuf {
        self.root.join(HIDDEN).join(name)
    }

    /// A file of the copy named in its own lists.
    pub fn file(&self, relative: &str) -> Option<Vec<u8>> {
        if image_path_error(relative).is_some() {
            return None;
        }
        std::fs::read(self.root.join(relative)).ok()
    }

    pub fn key_text(&self) -> Done<String> {
        let path = self.root.join(KEY_FILE);
        std::fs::read_to_string(&path)
            .or_else(|e| refuse(format!("{KEY_FILE} could not be read: {e}")))
    }

    pub(super) fn key(&self) -> Done<QaDocument> {
        parse_qa_markdown(&self.key_text()?)
            .or_else(|e| refuse(format!("{KEY_FILE} could not be read: {e}")))
    }

    pub(super) fn write_answers(root: &Path, answers: &[KeptAnswer]) -> Done<()> {
        write_within(
            root,
            &root.join(HIDDEN).join(ANSWERS),
            super::pretty(&answers),
        )
    }

    fn answers(&self) -> Done<Vec<KeptAnswer>> {
        std::fs::read_to_string(self.hidden(ANSWERS))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .map_or_else(|| refuse("The copy's answers could not be read."), Ok)
    }

    /// What the assistant did, by task; a later line replaces an earlier one.
    pub(super) fn work(&self) -> BTreeMap<String, Work> {
        let text = std::fs::read_to_string(self.hidden(WORK)).unwrap_or_default();
        let mut done: BTreeMap<String, Work> = BTreeMap::new();
        for line in text.lines() {
            let Ok(line) = serde_json::from_str::<WorkLine>(line) else {
                continue;
            };
            let work = done.entry(line.task).or_default();
            work.reading = line.reading.or(work.reading.take());
            work.grade = line.grade.or(work.grade.take());
        }
        done
    }

    /// Every answer of the copy, question by question: one rubric in mind at
    /// a time.
    pub fn tasks(&self) -> Done<Vec<Task>> {
        let key = self.key()?;
        let mut questions: HashMap<(Option<&str>, String), (usize, Question)> = HashMap::new();
        if key.version_questions.is_empty() {
            for (at, question) in graded_questions(&key.questions).into_iter().enumerate() {
                questions.insert((None, question.id.clone()), (at, question));
            }
        }
        for (nth, (version, of_version)) in key.version_questions.iter().enumerate() {
            for (at, question) in graded_questions(of_version).into_iter().enumerate() {
                // A paper whose version is not known shows the first one's.
                if nth == 0 {
                    questions.insert((None, question.id.clone()), (at, question.clone()));
                }
                questions.insert((Some(version), question.id.clone()), (at, question));
            }
        }
        let mut work = self.work();
        let mut tasks: Vec<(usize, Task)> = self
            .answers()?
            .into_iter()
            .filter_map(|answer| {
                let place = (answer.version.as_deref(), answer.question.clone());
                let (at, question) = questions.get(&place)?.clone();
                let id = format!("{}/{}", answer.student, answer.question);
                let done = work.remove(&id).unwrap_or_default();
                let (text, read_by) = match done.reading {
                    Some(text) => (text, Some(PROVIDER.to_string())),
                    None => (answer.text, answer.read_by),
                };
                let (status, points, labels, comment) = match (answer.grade, done.grade) {
                    (Some(grade), _) => (
                        TaskStatus::Graded,
                        grade.points,
                        grade.labels,
                        String::new(),
                    ),
                    (None, Some(grade)) => (
                        TaskStatus::Suggested,
                        Some(grade.points),
                        grade.rubric_labels,
                        grade.comment,
                    ),
                    (None, None) => {
                        let status = if question.awaits_choice() {
                            TaskStatus::Waiting
                        } else {
                            TaskStatus::Open
                        };
                        (status, None, Vec::new(), String::new())
                    }
                };
                let task = Task {
                    id,
                    version: answer.version,
                    question,
                    text,
                    read_by,
                    picture: answer.picture,
                    check: answer.check,
                    status,
                    points,
                    labels,
                    comment,
                };
                Some((at, task))
            })
            .collect();
        tasks.sort_by(|(a, one), (b, other)| (a, &one.id).cmp(&(b, &other.id)));
        Ok(tasks.into_iter().map(|(_, task)| task).collect())
    }

    pub fn task(&self, id: &str) -> Done<Task> {
        let id = id.trim();
        self.tasks()?
            .into_iter()
            .find(|task| task.id == id)
            .map_or_else(
                || {
                    refuse(format!(
                        "There is no task {id:?} here. Tasks look like og-1a2b3c4d/q2."
                    ))
                },
                Ok,
            )
    }

    pub fn progress(&self) -> Done<Progress> {
        Ok(Self::progress_of(&self.tasks()?))
    }

    pub(super) fn progress_of(tasks: &[Task]) -> Progress {
        let mut progress = Progress::default();
        let mut students: Vec<&str> = Vec::new();
        for task in tasks {
            students.push(task.id.split('/').next().unwrap_or_default());
            match task.status {
                TaskStatus::Open => progress.open += 1,
                TaskStatus::Suggested => progress.suggested += 1,
                TaskStatus::Graded => progress.graded_by_teacher += 1,
                TaskStatus::Waiting => {}
            }
        }
        students.sort_unstable();
        students.dedup();
        progress.students = students.len();
        progress
    }

    /// Nothing is left here for the assistant or the teacher to do.
    pub(super) fn finished(&self, tasks: &[Task]) -> bool {
        let graded = self.purpose == Purpose::Rubrics
            || tasks
                .iter()
                .all(|task| task.status != TaskStatus::Open || task.unseen());
        graded && self.suggestions().iter().all(|one| one.decided())
    }

    // ----- Recording -----

    /// Add a line to one of the copy's lists.
    pub(super) fn add_line(&self, name: &str, line: &impl Serialize) -> Done<()> {
        let path = self.hidden(name);
        let mut text = serde_json::to_string(line).unwrap_or_default();
        text.push('\n');
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            // In one write, so two commands at once cannot mix their lines.
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .map_err(super::not_written(&path))
    }

    fn add_work(
        &self,
        task: &Task,
        reading: Option<String>,
        grade: Option<SuggestedGrade>,
    ) -> Done<()> {
        let line = WorkLine {
            at: utc_now_iso(),
            task: task.id.clone(),
            reading,
            grade,
        };
        self.add_line(WORK, &line)
    }

    /// Keep what the student wrote, as the assistant read it.
    pub fn transcribe(&self, task_id: &str, text: &str) -> Done<()> {
        let task = self.task(task_id)?;
        let text = text.trim();
        if text.is_empty() {
            return refuse("Give the text the student wrote.");
        }
        if text.chars().count() > READING_LIMIT {
            return refuse("That text is too long for one answer.");
        }
        self.add_work(&task, Some(text.to_string()), None)
    }

    /// Suggest a grade by the labels of rubric options.
    pub fn grade(
        &self,
        task_id: &str,
        labels: &[String],
        confidence: f64,
        comment: &str,
        model: &str,
    ) -> Done<SuggestedGrade> {
        if self.purpose == Purpose::Rubrics {
            return refuse(
                "This copy is for drafting rubrics, not grading. Suggest partial credit for a \
                 question instead.",
            );
        }
        let task = self.task(task_id)?;
        if task.status == TaskStatus::Graded {
            return refuse(format!(
                "{} was already graded by the teacher or by the key. An assistant never changes \
                 that grade.",
                task.id
            ));
        }
        if task.question.awaits_choice() {
            return refuse(format!(
                "{} has no correct choice in the answer key yet, so it cannot be graded. The \
                 teacher chooses it first.",
                task.id
            ));
        }
        if !(0.0..=1.0).contains(&confidence) {
            return refuse("The confidence is a number from 0 to 1.");
        }
        let comment = comment.split_whitespace().collect::<Vec<_>>().join(" ");
        if comment.chars().count() > COMMENT_LIMIT {
            return refuse("Keep the comment to one short sentence.");
        }
        let chosen = chosen(&task, labels)?;
        let points = points_for(&task.question, &chosen)
            .or_else(|e| refuse(format!("{}: {e}", task.id)))?
            .unwrap_or_default();
        let grade = SuggestedGrade {
            rubric_labels: chosen,
            points,
            confidence,
            comment,
            model: model.trim().to_string(),
        };
        self.add_work(&task, None, Some(grade.clone()))?;
        Ok(grade)
    }

    /// Results from an assistant that cannot run commands: one JSON object a
    /// line, `{"task", "transcription", "rubric", "confidence", "comment"}`.
    /// A bad line is reported; the others are still recorded.
    pub fn record(&self, results: &str, model: &str) -> Vec<Recorded> {
        results
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
            .map(|(at, line)| {
                let value: Value = serde_json::from_str(line).unwrap_or_default();
                let task = value["task"].as_str().unwrap_or_default().to_string();
                let done = self
                    .record_one(&task, &value, model)
                    .map_err(|e| e.to_string());
                Recorded {
                    line: at + 1,
                    task,
                    done,
                }
            })
            .collect()
    }

    fn record_one(&self, task: &str, value: &Value, model: &str) -> Done<String> {
        if !value.is_object() {
            return refuse("Each line must be a JSON object.");
        }
        let mut done = Vec::new();
        if let Some(text) = value["transcription"]
            .as_str()
            .filter(|t| !t.trim().is_empty())
        {
            self.transcribe(task, text)?;
            done.push("transcription".to_string());
        }
        let labels: Option<Vec<String>> = match &value["rubric"] {
            Value::Null => None,
            Value::String(label) => Some(vec![label.clone()]),
            Value::Array(labels) => labels
                .iter()
                .map(|label| label.as_str().map(str::to_string))
                .collect::<Option<_>>()
                .map_or_else(
                    || refuse("The rubric is a list of option labels."),
                    |l| Ok(Some(l)),
                )?,
            _ => return refuse("The rubric is a list of option labels."),
        };
        if let Some(labels) = labels {
            let confidence = value["confidence"].as_f64().unwrap_or(DEFAULT_CONFIDENCE);
            let comment = value["comment"].as_str().unwrap_or_default();
            let model = value["model"].as_str().unwrap_or(model);
            let grade = self.grade(task, &labels, confidence, comment, model)?;
            done.push(format!("{} points", format_g(grade.points)));
        }
        if done.is_empty() {
            return refuse("There is nothing to record: give a rubric, a transcription or both.");
        }
        Ok(done.join(", "))
    }
}

/// The rubric options an assistant named, as the key writes them.
fn chosen(task: &Task, labels: &[String]) -> Done<Vec<String>> {
    let options = &task.question.rubric;
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    let mut chosen: Vec<&crate::submissions::RubricOption> = Vec::new();
    for label in labels {
        let found = options
            .iter()
            .find(|option| option.label == *label)
            .or_else(|| options.iter().find(|option| same(&option.label, label)));
        let Some(option) = found else {
            let offered: Vec<String> = options.iter().map(|o| format!("{:?}", o.label)).collect();
            return refuse(format!(
                "{label:?} is not a rubric option of {}. Its options: {}",
                task.id,
                offered.join("; ")
            ));
        };
        if !chosen.contains(&option) {
            chosen.push(option);
        }
    }
    if chosen.is_empty() {
        return refuse(format!(
            "Choose at least one rubric option for {}.",
            task.id
        ));
    }
    if let Some(clash) = rubric_clash(&chosen) {
        let labels: Vec<String> = chosen
            .iter()
            .filter(|option| match clash {
                RubricClash::Exclusive => option.kind != RubricOptionKind::Bonus,
                RubricClash::PickOne(group) => option.group.as_deref() == Some(group),
            })
            .map(|option| format!("{:?}", option.label))
            .collect();
        return refuse(format!(
            "{}: {} cannot be chosen together. Pick one.",
            task.id,
            labels.join(" and ")
        ));
    }
    Ok(chosen.iter().map(|option| option.label.clone()).collect())
}
