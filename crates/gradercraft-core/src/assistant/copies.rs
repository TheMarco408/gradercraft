//! An assignment's copies for an AI assistant, seen from the course: making
//! one, merging its work back and deleting it.
//!
//! A copy lies beside the course, never in it. Which student each code stands
//! for stays in the course, in `.gradercraft/assistant/<assignment>/`.

use super::folder::{Folder, KeptAnswer, KeptGrade, PICTURES, PictureCheck, SuggestedGrade, Task};
use super::suggestions::Suggestion;
use super::{
    AssistantError, Done, FORMAT, GRADING_GUIDE, GRADING_PROMPT, HIDDEN, KEY_FILE, KEY_PROMPT,
    Kind, Marker, Program, Purpose, RUBRICS_GUIDE, RUBRICS_PROMPT, format_size, free_folder,
    key_folder, make_folder, names_nobody, pretty, refuse, size_of, write, write_instructions,
    write_settings,
};
use crate::ai_work::identities::{Identity, Scrubber};
use crate::ai_work::pictures::{Cleared, Pictures};
use crate::ai_work::{Class, all_answers};
use crate::assignment_pdf::course_images;
use crate::assignments;
use crate::course::Course;
use crate::page_match::in_parallel;
use crate::qa::scoring::RubricOptionKind;
use crate::qa::{QaDocument, answer_fields, flatten_rubric_options, parse_qa_markdown};
use crate::registry::utc_now_iso;
use crate::submissions::{
    AgentGrade, AgentGrades, AgentGradesResult, AgentReading, Answer, GradeOutcome, ReadingOutcome,
    ScoreMode, is_graded, last_grader, merge_agent_work,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The most answers a merge lists one by one.
const MOST_LISTED: usize = 200;

/// What the course keeps about a copy.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    format: u32,
    name: String,
    folder: PathBuf,
    made: String,
    /// Each student's code and paper.
    papers: BTreeMap<String, i64>,
    /// The work already taken into the course, by task.
    #[serde(default)]
    merged: BTreeMap<String, Taken>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Taken {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grade: Option<SuggestedGrade>,
}

fn records(course: &Course, assignment_id: &str) -> PathBuf {
    let hidden = course.root().join(HIDDEN).join("assistant");
    hidden.join(super::slug(assignment_id))
}

/// Beside the course: `cs146/` → `cs146-ai-assistant/`.
pub fn output_dir(course: &Course) -> PathBuf {
    let root = course.root();
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    root.with_file_name(format!("{name}-ai-assistant"))
}

/// A copy that is still on this computer.
struct Copy {
    record: Record,
    at: PathBuf,
    folder: Folder,
}

impl Copy {
    fn save(&self) -> Done<()> {
        write(&self.at, pretty(&self.record))
    }

    /// Delete the copy and what the course keeps about it; bytes freed.
    fn delete(self) -> Done<u64> {
        let root = self.folder.root();
        let size = size_of(root);
        std::fs::remove_dir_all(root).or_else(|e| {
            refuse(format!(
                "The copy could not be deleted: {e}. Close the apps that use {}.",
                root.display()
            ))
        })?;
        let _ = std::fs::remove_file(&self.at);
        // The folder it was in, when that is empty now.
        let _ = root.parent().map(std::fs::remove_dir);
        Ok(size)
    }
}

/// The copies made from an assignment, newest first.
fn copies(course: &Course, assignment_id: &str) -> Vec<Copy> {
    let Ok(entries) = std::fs::read_dir(records(course, assignment_id)) else {
        return Vec::new();
    };
    let mut found: Vec<Copy> = entries
        .flatten()
        .filter_map(|entry| {
            let at = entry.path();
            let record: Record = serde_json::from_slice(&std::fs::read(&at).ok()?).ok()?;
            // Only a folder that says it is this very copy: it may be deleted.
            let marker = Marker::read(&record.folder)?;
            if marker.name != record.name || record.folder.is_symlink() {
                return None;
            }
            let folder = Folder::open(&record.folder).ok()?;
            Some(Copy { record, at, folder })
        })
        .collect();
    found.sort_by(|a, b| b.record.made.cmp(&a.record.made));
    found
}

fn find(course: &Course, assignment_id: &str, name: &str) -> Done<Copy> {
    copies(course, assignment_id)
        .into_iter()
        .find(|copy| copy.record.name == name)
        .ok_or_else(|| {
            AssistantError::NotFound(format!(
                "No copy called {name} was made from this assignment."
            ))
        })
}

// ----- What the page shows -----

/// The contract's `AssistantCopy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CopyInfo {
    pub name: String,
    pub path: String,
    pub purpose: Purpose,
    pub students: usize,
    pub ungraded: usize,
    pub graded_by_agent: usize,
    pub open_suggestions: usize,
    pub size_bytes: u64,
    /// Nothing is left in it to do: merging it deletes it.
    pub finished: bool,
    pub mcp_setup: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Prompts {
    grading: &'static str,
    rubrics: &'static str,
    key: &'static str,
}

/// The contract's `AssistantOverview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Overview {
    pub title: String,
    pub submission_count: usize,
    pub unanswered: usize,
    pub rubric_gaps: usize,
    pub can_grade: bool,
    pub can_draft_rubrics: bool,
    /// Always empty: an assignment's key is kept in the course alone.
    pub key_file: Option<String>,
    pub output_dir: String,
    pub copies: Vec<CopyInfo>,
    pub copies_size_bytes: u64,
    pub key_folders: Vec<key_folder::KeyFolder>,
    pub prompts: Prompts,
    /// Whether the assistant is fenced on this system. When it is not, the
    /// teacher is warned and must confirm before a folder is made for it.
    pub assistant_fenced: bool,
}

/// The contract's `AssistantLeftovers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Leftovers {
    pub all_graded: bool,
    pub copies: usize,
    pub size_bytes: u64,
}

/// The contract's `AssistantLines`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Lines {
    pub lines: Vec<String>,
    pub grades: usize,
    pub requests: usize,
    pub readings: usize,
    pub copy_deleted: bool,
    pub freed_bytes: u64,
}

impl Lines {
    pub(super) fn say(lines: Vec<String>) -> Self {
        Self {
            lines,
            ..Self::default()
        }
    }
}

/// The contract's `AssistantCopiesDeleted`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CopiesDeleted {
    pub deleted: usize,
    pub freed_bytes: u64,
    pub lines: Vec<String>,
}

fn describe(copy: &Copy, program: &Program) -> Done<CopyInfo> {
    let folder = &copy.folder;
    let tasks = folder.tasks()?;
    let progress = Folder::progress_of(&tasks);
    Ok(CopyInfo {
        name: copy.record.name.clone(),
        path: folder.root().to_string_lossy().into_owned(),
        purpose: folder.purpose(),
        students: progress.students,
        ungraded: progress.open,
        graded_by_agent: progress.suggested,
        open_suggestions: folder
            .suggestions()
            .iter()
            .filter(|one| !one.decided())
            .count(),
        size_bytes: size_of(folder.root()),
        finished: folder.finished(&tasks),
        mcp_setup: program.mcp_setup(folder.root()),
    })
}

/// The written questions whose rubric names no mistake worth part of the
/// points.
fn rubric_gaps(key: &QaDocument) -> BTreeSet<String> {
    let versions = key.version_questions.values();
    let questions: Vec<_> = if key.version_questions.is_empty() {
        key.questions.iter().collect()
    } else {
        versions.flatten().collect()
    };
    let mut gaps = BTreeSet::new();
    let mut check = |id: &str, choices: bool, rubric: &[crate::qa::QaRubricItem]| {
        let named = flatten_rubric_options(rubric).iter().any(|option| {
            option.kind == RubricOptionKind::Partial
                && (option.label != "Partially Correct" || option.default_comment.is_some())
        });
        if !choices && !named {
            gaps.insert(id.to_string());
        }
    };
    for question in questions {
        if question.subquestions.is_empty() {
            check(&question.id, !question.choices.is_empty(), &question.rubric);
        }
        for part in &question.subquestions {
            check(&part.id, !part.choices.is_empty(), &part.rubric);
        }
    }
    gaps
}

/// What the assignment is ready for, and what was made from it so far.
pub fn overview(course: &Course, assignment_id: &str, program: &Program) -> Done<Overview> {
    let source = assignments::source(course, assignment_id)?;
    let key = parse_qa_markdown(&source).map_err(assignments::AssignmentError::from)?;
    let unanswered = answer_fields(&source)
        .unwrap_or_default()
        .iter()
        .filter(|field| field.answers.is_empty() && !field.shown_answer)
        .count();
    let papers = course.submissions(assignment_id)?.len();
    let gaps = rubric_gaps(&key).len();
    // One that was half deleted by hand is not offered.
    let copies: Vec<CopyInfo> = copies(course, assignment_id)
        .iter()
        .filter_map(|copy| describe(copy, program).ok())
        .collect();
    Ok(Overview {
        title: assignments::title_of(&key),
        submission_count: papers,
        unanswered,
        rubric_gaps: gaps,
        can_grade: papers > 0,
        can_draft_rubrics: papers > 0 && gaps > 0,
        key_file: None,
        output_dir: output_dir(course).to_string_lossy().into_owned(),
        copies_size_bytes: copies.iter().map(|copy| copy.size_bytes).sum(),
        copies,
        key_folders: key_folder::list(course, assignment_id),
        prompts: Prompts {
            grading: GRADING_PROMPT,
            rubrics: RUBRICS_PROMPT,
            key: KEY_PROMPT,
        },
        assistant_fenced: program.is_fenced(),
    })
}

/// The copies still on disk, and whether grading is done and they can go.
pub fn leftovers(course: &Course, assignment_id: &str) -> Done<Leftovers> {
    assignments::source(course, assignment_id)?;
    let papers = course.submissions(assignment_id)?;
    let ungraded =
        |paper: &crate::course::Submission| paper.question_scores.values().any(Option::is_none);
    let copies = copies(course, assignment_id);
    Ok(Leftovers {
        all_graded: !papers.is_empty() && !papers.iter().any(ungraded),
        copies: copies.len(),
        size_bytes: copies.iter().map(|copy| size_of(copy.folder.root())).sum(),
    })
}

// ----- Making one -----

/// The contract's `MakeCopy`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MakeCopy {
    #[serde(default)]
    pub purpose: Purpose,
    /// Only these; all when empty.
    #[serde(default)]
    pub questions: Vec<String>,
    /// Also answers that are graded already, as examples.
    #[serde(default)]
    pub with_graded: bool,
    /// The teacher confirmed that they know the assistant is not fenced on
    /// this system (see `super::check_fence`). The server passes it on in
    /// the [`Program`].
    #[serde(default)]
    pub confirm_unfenced: bool,
}

/// The answers a copy holds.
fn wanted(
    course: &Course,
    assignment_id: &str,
    key: &QaDocument,
    asked: &MakeCopy,
) -> Done<Vec<Answer>> {
    let mut questions: BTreeSet<String> = asked.questions.iter().cloned().collect();
    if asked.purpose == Purpose::Rubrics {
        let gaps = rubric_gaps(key);
        if questions.is_empty() {
            questions = gaps;
        } else {
            questions.retain(|question| gaps.contains(question));
        }
        if questions.is_empty() {
            return refuse(
                "Every written question already has partial credit, so there is no rubric to draft.",
            );
        }
    }
    let all = all_answers(course, assignment_id)?;
    if all.is_empty() {
        return refuse("This assignment has no submissions yet, so there is nothing to copy.");
    }
    let with_graded = asked.with_graded || asked.purpose == Purpose::Rubrics;
    let answers: Vec<Answer> = all
        .into_iter()
        .filter(|answer| questions.is_empty() || questions.contains(&answer.question.id))
        .filter(|answer| with_graded || !is_graded(answer))
        .filter(|answer| {
            !answer.response_text.trim().is_empty() || answer.response_image_url.is_some()
        })
        .collect();
    if answers.is_empty() {
        return refuse("There is no answer left for the assistant to grade.");
    }
    Ok(answers)
}

/// A code for every paper, with nothing in it that could lead back to one.
fn codes(answers: &[Answer]) -> Done<HashMap<i64, String>> {
    let mut codes = HashMap::new();
    let mut taken = BTreeSet::new();
    for answer in answers {
        if codes.contains_key(&answer.submission_id) {
            continue;
        }
        let code = loop {
            let mut bytes = [0u8; 4];
            getrandom::fill(&mut bytes)
                .or_else(|e| refuse(format!("No random numbers on this computer: {e}")))?;
            let code = format!("og-{:08x}", u32::from_be_bytes(bytes));
            if taken.insert(code.clone()) {
                break code;
            }
        };
        codes.insert(answer.submission_id, code);
    }
    Ok(codes)
}

/// Write the pictures that may be shown, and list every answer.
fn keep_answers(
    course: &Course,
    assignment_id: &str,
    folder: &Path,
    answers: &[Answer],
    codes: &HashMap<i64, String>,
    (class, purpose): (&Class, Purpose),
) -> Done<Vec<KeptAnswer>> {
    let pictures = Pictures::of(course, assignment_id)?;
    let scrubber = Scrubber::new(&class.everyone);
    let nobody = Identity::default();
    let keep = |answer: &Answer| -> Done<KeptAnswer> {
        let (student, question) = (&codes[&answer.submission_id], &answer.question.id);
        let (picture, check) = match pictures.cleared(answer)? {
            Cleared::None => (None, PictureCheck::None),
            Cleared::Withheld => (None, PictureCheck::Withheld),
            Cleared::Ready { png, painted } => {
                let name = format!("{PICTURES}/{student}/{}.png", super::slug(question));
                write(&folder.join(&name), png)?;
                let check = if painted {
                    PictureCheck::Painted
                } else {
                    PictureCheck::Kept
                };
                (Some(name), check)
            }
        };
        let writer = class.writers.get(&answer.submission_id).unwrap_or(&nobody);
        Ok(KeptAnswer {
            student: student.clone(),
            question: question.clone(),
            version: answer.version.clone(),
            text: scrubber.scrub(&answer.response_text, &[writer]),
            read_by: answer.response_source.clone(),
            picture,
            check,
            grade: (purpose == Purpose::Grading && is_graded(answer)).then(|| KeptGrade {
                points: answer.points_awarded,
                labels: answer.rubric_labels.clone(),
            }),
        })
    };
    let mut kept: Vec<KeptAnswer> = in_parallel(answers, keep)
        .into_iter()
        .collect::<Done<_>>()?;
    // Not in the order of the papers.
    kept.sort_by(|a, b| (&a.student, &a.question).cmp(&(&b.student, &b.question)));
    Ok(kept)
}

/// Make a copy for the assistant: the answers still to grade, with a code for
/// each student, and no name, ID, scan or class list.
pub fn make(
    course: &Course,
    assignment_id: &str,
    asked: &MakeCopy,
    program: &Program,
) -> Done<CopyInfo> {
    // Before anything is read or written: nothing is made unasked where the
    // assistant cannot be fenced.
    program.check_fence()?;
    let source = assignments::source(course, assignment_id)?;
    let key = parse_qa_markdown(&source).map_err(assignments::AssignmentError::from)?;
    let answers = wanted(course, assignment_id, &key, asked)?;
    let class = Class::of(course, assignment_id)?;
    names_nobody(&class, &source)?;
    let codes = codes(&answers)?;

    let today: String = course.read(|db| {
        let sql = "SELECT strftime('%Y-%m-%d-%H%M', 'now', 'localtime')";
        Ok(db.query_row(sql, [], |row| row.get(0))?)
    })?;
    let kind = match asked.purpose {
        Purpose::Grading => "ai-assistant",
        Purpose::Rubrics => "ai-rubrics",
    };
    let records = records(course, assignment_id);
    let target = free_folder(&output_dir(course), &format!("{kind}-{today}"), |name| {
        records.join(format!("{name}.json")).exists()
    });
    let name = target
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    make_folder(&target, |folder| {
        let who = (&class, asked.purpose);
        let kept = keep_answers(course, assignment_id, folder, &answers, &codes, who)?;
        Folder::write_answers(folder, &kept)?;
        write(&folder.join(KEY_FILE), &source)?;
        write_figures(course, folder, &answers)?;
        let guide = match asked.purpose {
            Purpose::Grading => GRADING_GUIDE,
            Purpose::Rubrics => RUBRICS_GUIDE,
        };
        let fill = [
            ("assignment", assignments::title_of(&key)),
            ("students", codes.len().to_string()),
            ("qa_file", KEY_FILE.to_string()),
            ("og", program.shell()),
        ];
        write_instructions(
            folder,
            guide,
            &fill.each_ref().map(|(n, v)| (*n, v.as_str())),
        )?;
        write_settings(folder, course.root(), program)?;
        Marker {
            format: FORMAT,
            kind: Kind::Grading,
            purpose: asked.purpose,
            name: name.clone(),
            key: None,
            new_assignment: None,
        }
        .write(folder)
    })?;

    let copy = Copy {
        at: records.join(format!("{name}.json")),
        folder: Folder::open(&target)?,
        record: Record {
            format: FORMAT,
            name,
            folder: target.clone(),
            made: utc_now_iso(),
            papers: codes
                .into_iter()
                .map(|(paper, code)| (code, paper))
                .collect(),
            merged: BTreeMap::new(),
        },
    };
    if let Err(e) = copy.save() {
        // Without its record the copy could never be merged.
        let _ = std::fs::remove_dir_all(&target);
        return Err(e);
    }
    describe(&copy, program)
}

/// The pictures printed with the questions, where the key looks for them.
fn write_figures(course: &Course, folder: &Path, answers: &[Answer]) -> Done<()> {
    let load = course_images(course);
    let shown: BTreeSet<&str> = answers
        .iter()
        .flat_map(|answer| {
            let question = &answer.question;
            question.images.iter().chain(&question.answer_images)
        })
        .map(|image| image.src.as_str())
        .collect();
    for src in shown {
        // A missing one is missing on the printed page too.
        if crate::qa::media::image_path_error(src).is_none()
            && let Ok(bytes) = load(src)
        {
            write(&folder.join(src), bytes)?;
        }
    }
    Ok(())
}

// ----- Deleting -----

pub fn delete(course: &Course, assignment_id: &str, name: &str) -> Done<()> {
    find(course, assignment_id, name)?.delete().map(|_| ())
}

/// Delete every copy made from an assignment, and never anything else.
pub fn delete_all(course: &Course, assignment_id: &str) -> Done<CopiesDeleted> {
    assignments::source(course, assignment_id)?;
    let (mut deleted, mut freed, mut lines) = (0, 0, Vec::new());
    for copy in copies(course, assignment_id) {
        match copy.delete() {
            Ok(size) => {
                deleted += 1;
                freed += size;
            }
            Err(e) => lines.push(e.to_string()),
        }
    }
    let copies = if deleted == 1 { "copy" } else { "copies" };
    lines.insert(
        0,
        format!(
            "Deleted {deleted} {copies} of the assistant's work (freed {}).",
            format_size(freed)
        ),
    );
    Ok(CopiesDeleted {
        deleted,
        freed_bytes: freed,
        lines,
    })
}

// ----- Merging -----

/// What a copy has that the course does not.
struct Plan {
    work: AgentGrades,
    /// The task behind each grade and each reading, in the same order.
    grades: Vec<(String, SuggestedGrade)>,
    readings: Vec<(String, String)>,
    requests: usize,
    names: HashMap<i64, String>,
    /// Work for an answer that is no longer in the course.
    gone: usize,
}

fn plan(course: &Course, assignment_id: &str, copy: &Copy) -> Done<Plan> {
    let actor = format!("agent:{}", copy.record.name);
    let names = course
        .submissions(assignment_id)?
        .into_iter()
        .map(|paper| {
            let name = [paper.student_name, paper.student_id]
                .into_iter()
                .find(|name| !name.is_empty())
                .unwrap_or_else(|| format!("Paper {}", paper.id));
            (paper.id, name)
        })
        .collect();
    let mut plan = Plan {
        work: AgentGrades {
            actor,
            grades: Vec::new(),
            readings: Vec::new(),
        },
        grades: Vec::new(),
        readings: Vec::new(),
        requests: 0,
        names,
        gone: 0,
    };
    // In the order they were to grade, not of their codes.
    let tasks: Vec<Task> = copy.folder.tasks()?;
    let mut work = copy.folder.work();
    for task in tasks {
        let Some(done) = work.remove(&task.id) else {
            continue;
        };
        let merged = copy.record.merged.get(&task.id);
        let (code, question_id) = task.id.split_once('/').unwrap_or_default();
        let question_id = question_id.to_string();
        let grade = done
            .grade
            .filter(|new| merged.and_then(|taken| taken.grade.as_ref()) != Some(new));
        let reading = done
            .reading
            .filter(|new| merged.and_then(|taken| taken.reading.as_ref()) != Some(new));
        if grade.is_none() && reading.is_none() {
            continue;
        }
        let current = match copy.record.papers.get(code) {
            Some(&paper) => {
                match crate::submissions::answer(course, assignment_id, paper, &question_id) {
                    Ok(answer) => Some(answer),
                    Err(crate::submissions::SubmissionError::NotFound(_)) => None,
                    Err(e) => return Err(e.into()),
                }
            }
            None => None,
        };
        let Some(current) = current else {
            plan.gone += 1;
            continue;
        };
        let submission_id = current.submission_id;
        if let Some(text) = reading {
            plan.readings.push((task.id.clone(), text.clone()));
            plan.work.readings.push(AgentReading {
                submission_id,
                question_id: question_id.clone(),
                text,
            });
        }
        if let Some(grade) = grade {
            if is_graded(&current)
                && last_grader(course, assignment_id, submission_id, &question_id)?.as_ref()
                    != Some(&plan.work.actor)
            {
                plan.requests += 1;
            }
            plan.work.grades.push(AgentGrade {
                submission_id,
                question_id,
                rubric_labels: grade.rubric_labels.clone(),
                score_mode: ScoreMode::Rubric,
                points_awarded: None,
                analysis: grade.analysis(),
            });
            plan.grades.push((task.id, grade));
        }
    }
    Ok(plan)
}

/// "1 answer was", "3 answers were".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Plan {
    fn whose(&self, submission_id: i64) -> &str {
        self.names.get(&submission_id).map_or("", String::as_str)
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let filled = self.grades.len() - self.requests;
        if filled > 0 {
            lines.push(format!(
                "{} by the assistant will be saved as AI grades.",
                count(filled, "answer graded", "answers graded")
            ));
        }
        if self.requests > 0 {
            lines.push(format!(
                "{} graded here meanwhile: the assistant's grade becomes a change request for \
                 you to approve or dismiss.",
                count(self.requests, "answer was", "answers were")
            ));
        }
        if !self.readings.is_empty() {
            lines.push(format!(
                "{} by the assistant will be kept where the answer has no text yet or was only \
                 read roughly. What a person typed is never replaced.",
                count(self.readings.len(), "reading", "readings")
            ));
        }
        if self.grades.is_empty() && self.readings.is_empty() {
            lines.push("Nothing to merge: the course has everything in this copy.".into());
        }
        if self.gone > 0 {
            lines.push(format!(
                "{} no longer in this assignment.",
                count(
                    self.gone,
                    "answer in the copy is",
                    "answers in the copy are"
                )
            ));
        }
        for grade in self.work.grades.iter().take(MOST_LISTED) {
            lines.push(format!(
                "  {} · {}: {}",
                self.whose(grade.submission_id),
                grade.question_id,
                grade.rubric_labels.join(", ")
            ));
        }
        if let Some(more) = self
            .grades
            .len()
            .checked_sub(MOST_LISTED)
            .filter(|n| *n > 0)
        {
            lines.push(format!("  and {more} more"));
        }
        lines
    }

    /// What merging did.
    fn done(&self, result: &AgentGradesResult) -> Vec<String> {
        let graded = |outcome| {
            result
                .outcomes
                .iter()
                .filter(|o| o.outcome == outcome)
                .count()
        };
        let read = |outcome| {
            result
                .readings
                .iter()
                .filter(|o| o.outcome == outcome)
                .count()
        };
        let mut lines = Vec::new();
        if !result.readings.is_empty() {
            let saved = read(ReadingOutcome::Saved);
            lines.push(format!("Saved {}.", count(saved, "reading", "readings")));
        }
        if read(ReadingOutcome::Kept) > 0 {
            lines.push(format!(
                "{} not needed: the answer already had text from a person or another AI.",
                count(read(ReadingOutcome::Kept), "reading was", "readings were")
            ));
        }
        if !result.outcomes.is_empty() || result.readings.is_empty() {
            let saved = graded(GradeOutcome::Saved);
            lines.push(format!("Saved {}.", count(saved, "AI grade", "AI grades")));
        }
        if graded(GradeOutcome::Requested) > 0 {
            lines.push(format!(
                "{} already graded, so the assistant's grade waits as a change request.",
                count(
                    graded(GradeOutcome::Requested),
                    "answer was",
                    "answers were"
                )
            ));
        }
        let changed = graded(GradeOutcome::Changed) + read(ReadingOutcome::Changed);
        if changed > 0 {
            lines.push(format!(
                "{} while merging. Merge again for the rest.",
                count(changed, "answer changed", "answers changed")
            ));
        }
        for one in &result.outcomes {
            if matches!(one.outcome, GradeOutcome::Refused | GradeOutcome::Missing) {
                lines.push(format!(
                    "Not saved, {} · {}: {}",
                    self.whose(one.submission_id),
                    one.question_id,
                    one.message
                ));
            }
        }
        lines
    }
}

/// What merging a copy would do; nothing is written.
pub fn merge_preview(course: &Course, assignment_id: &str, name: &str) -> Done<Lines> {
    let plan = plan(course, assignment_id, &find(course, assignment_id, name)?)?;
    Ok(Lines {
        grades: plan.grades.len(),
        requests: plan.requests,
        readings: plan.readings.len(),
        ..Lines::say(plan.lines())
    })
}

/// Take a copy's readings and grades into the course. A copy with nothing
/// left in it is then deleted.
pub fn merge(course: &Course, assignment_id: &str, name: &str) -> Done<Lines> {
    let mut copy = find(course, assignment_id, name)?;
    let plan = plan(course, assignment_id, &copy)?;
    let result = merge_agent_work(course, assignment_id, &plan.work)?;
    let mut settled = true;
    for ((task, text), done) in plan.readings.iter().zip(&result.readings) {
        if done.outcome == ReadingOutcome::Changed {
            settled = false;
        } else {
            let taken = copy.record.merged.entry(task.clone()).or_default();
            taken.reading = Some(text.clone());
        }
    }
    for ((task, grade), done) in plan.grades.iter().zip(&result.outcomes) {
        if matches!(done.outcome, GradeOutcome::Changed | GradeOutcome::Refused) {
            settled = false;
        } else {
            let taken = copy.record.merged.entry(task.clone()).or_default();
            taken.grade = Some(grade.clone());
        }
    }
    let mut lines = plan.done(&result);
    let grades = |outcome| {
        result
            .outcomes
            .iter()
            .filter(|o| o.outcome == outcome)
            .count()
    };
    let (saved, requests) = (grades(GradeOutcome::Saved), grades(GradeOutcome::Requested));
    let readings = result.readings.iter();
    let readings = readings
        .filter(|one| one.outcome == ReadingOutcome::Saved)
        .count();
    copy.save()?;
    let mut freed = None;
    if settled && copy.folder.finished(&copy.folder.tasks()?) {
        // What was merged is safe; a copy that stays can be deleted later.
        freed = copy.delete().ok();
    }
    if let Some(size) = freed {
        let size = format_size(size);
        lines.push(format!("The assistant's copy was deleted (freed {size})."));
    }
    Ok(Lines {
        lines,
        grades: saved,
        requests,
        readings,
        copy_deleted: freed.is_some(),
        freed_bytes: freed.unwrap_or_default(),
    })
}

// ----- Suggestions -----

pub fn suggestions(course: &Course, assignment_id: &str, name: &str) -> Done<Vec<Suggestion>> {
    Ok(find(course, assignment_id, name)?.folder.suggestions())
}

/// Put a suggested fix in the answer key.
pub fn accept(course: &Course, assignment_id: &str, name: &str, id: &str) -> Done<Lines> {
    let copy = find(course, assignment_id, name)?;
    let done = copy.folder.accept(course, assignment_id, id)?;
    Ok(Lines::say(vec![done]))
}

pub fn dismiss(course: &Course, assignment_id: &str, name: &str, id: &str) -> Done<Lines> {
    find(course, assignment_id, name)?.folder.dismiss(id)?;
    Ok(Lines::say(vec![format!("{id} dismissed.")]))
}
