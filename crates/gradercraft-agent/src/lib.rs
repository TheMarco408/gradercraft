//! `gradercraft agent …`: what an AI assistant runs in the folder made for
//! it, and the same as MCP tools ([`mcp`]). The command-line program and the
//! desktop app both answer to it, so an assistant can use whichever the
//! teacher has.
//!
//! The rules live in `gradercraft_core::assistant`. Nothing here opens a
//! course.

pub mod mcp;

use anyhow::{Context, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use gradercraft_core::assistant::folder::{DEFAULT_CONFIDENCE, Folder, Task, TaskStatus};
use gradercraft_core::assistant::new_assignment::{Cut, Transcription};
use gradercraft_core::assistant::suggestions::{Fix, PartialCredit, SuggestionKind};
use gradercraft_core::qa::{KeyCheck, check_answer_key, format_g};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Args)]
pub struct AgentArgs {
    #[command(subcommand)]
    command: AgentCommand,
}

#[derive(Debug, Subcommand)]
enum AgentCommand {
    /// How much is still to grade.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// The answers still to grade, question by question.
    Tasks {
        #[arg(long)]
        json: bool,
        /// Only this question, for example q2.
        #[arg(long)]
        question: Option<String>,
        /// Also what is graded already.
        #[arg(long)]
        all: bool,
    },
    /// One task.
    Show {
        task: String,
        #[arg(long)]
        json: bool,
    },
    /// Record exactly what the student wrote.
    Transcribe {
        task: String,
        #[arg(long)]
        text: String,
    },
    /// Suggest a grade by the labels of rubric options.
    Grade {
        task: String,
        /// A label as the task lists it; repeat it for several.
        #[arg(long, required = true)]
        rubric: Vec<String>,
        /// How sure you are, from 0 to 1.
        #[arg(long, default_value_t = DEFAULT_CONFIDENCE)]
        confidence: f64,
        /// One short sentence for the teacher: why.
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        comment: String,
        /// Your model's name.
        #[arg(long, default_value = "")]
        model: String,
    },
    /// Record results written to a file, one JSON object a line ("-" reads
    /// what is piped in).
    Record {
        file: PathBuf,
        #[arg(long, default_value = "")]
        model: String,
    },
    /// What is wrong with an answer key, or probably wrong.
    CheckKey {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Tell the teacher something about the answer key is wrong.
    Suggest {
        question: String,
        #[arg(long, value_enum)]
        kind: Kind,
        #[arg(long, allow_hyphen_values = true)]
        message: String,
        /// For an answer key with versions.
        #[arg(long, default_value = "")]
        version: String,
        /// An answer the key should accept; repeat it for several.
        #[arg(long, allow_hyphen_values = true)]
        correct: Vec<String>,
        /// A mistake worth part of the points, as "label=points"; repeat it.
        #[arg(long, value_parser = partial, allow_hyphen_values = true)]
        partial: Vec<PartialCredit>,
    },
    /// What was suggested, and what the teacher decided.
    Suggestions {
        #[arg(long)]
        json: bool,
    },
    /// Draw a page of assignment.pdf as a picture to look at (only in a
    /// folder for copying a PDF).
    ShowPage {
        /// Counted from 1.
        page: usize,
    },
    /// Cut a picture out of a page of assignment.pdf (only in a folder for
    /// copying a PDF). The numbers are shares of the page, from 0 to 1.
    // A negative number is taken as a number, not as an unknown option, so
    // that the message says what is wrong with it.
    #[command(allow_negative_numbers = true)]
    CutPicture {
        /// Counted from 1.
        page: usize,
        /// The left edge.
        x: f64,
        /// The top edge.
        y: f64,
        width: f64,
        height: f64,
        /// Letters, digits, - and _, for example q3-graph.
        name: String,
    },
    /// Offer the same as tools to an app that speaks MCP.
    Mcp {
        /// The assistant's folder.
        #[arg(long)]
        folder: PathBuf,
    },
}

fn partial(text: &str) -> Result<PartialCredit, String> {
    text.parse()
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Kind {
    Answer,
    Rubric,
    Question,
    Other,
}

impl From<Kind> for SuggestionKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Answer => Self::Answer,
            Kind::Rubric => Self::Rubric,
            Kind::Question => Self::Question,
            Kind::Other => Self::Other,
        }
    }
}

/// Answer `gradercraft agent …` when the program was started that way, for a
/// program whose own work is something else; `None` when it was not.
pub fn from_command_line() -> Option<std::process::ExitCode> {
    #[derive(Parser)]
    #[command(name = "gradercraft", version)]
    enum Cli {
        /// What an AI assistant runs in its folder.
        Agent(AgentArgs),
    }
    if std::env::args_os().nth(1)? != "agent" {
        return None;
    }
    let Cli::Agent(args) = Cli::parse();
    Some(match run(args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e:#}");
            std::process::ExitCode::FAILURE
        }
    })
}

/// Run one command in the current folder.
pub fn run(args: AgentArgs) -> anyhow::Result<()> {
    if let AgentCommand::Mcp { folder } = &args.command {
        let folder = Folder::open(folder)?;
        return Ok(mcp::serve(
            folder,
            std::io::stdin().lock(),
            std::io::stdout().lock(),
        )?);
    }
    let here = std::env::current_dir().context("no current folder")?;
    let mut out = std::io::stdout().lock();
    match run_in(&here, args.command, &mut out) {
        // Cut short by the reader, as in `tasks | head`.
        Err(e) if broken_pipe(&e) => Ok(()),
        done => done,
    }
}

fn broken_pipe(e: &anyhow::Error) -> bool {
    e.downcast_ref::<std::io::Error>()
        .is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe)
}

fn run_in(here: &Path, command: AgentCommand, out: &mut impl Write) -> anyhow::Result<()> {
    let folder = || Folder::around(here);
    match command {
        AgentCommand::Status { json } => {
            let progress = folder()?.progress()?;
            if json {
                return print_json(out, &serde_json::to_value(progress)?);
            }
            writeln!(out, "Students: {}", progress.students)?;
            writeln!(out, "Still to grade: {}", progress.open)?;
            writeln!(out, "Suggested by you: {}", progress.suggested)?;
            let teacher = progress.graded_by_teacher;
            writeln!(out, "Graded before: {teacher}")?;
        }
        AgentCommand::Tasks {
            json,
            question,
            all,
        } => {
            let tasks = listed(&folder()?, question.as_deref(), all)?;
            if json {
                let tasks: Vec<Value> = tasks.iter().map(Task::to_json).collect();
                return print_json(out, &Value::Array(tasks));
            }
            if tasks.is_empty() {
                writeln!(out, "Nothing is left to grade.")?;
            }
            for task in tasks {
                let text = task.text.lines().next().unwrap_or("(no text yet)");
                writeln!(out, "{}  {}", task.id, text)?;
            }
        }
        AgentCommand::Show { task, json } => {
            let task = folder()?.task(&task)?;
            if json {
                return print_json(out, &task.to_json());
            }
            show(out, &task)?;
        }
        AgentCommand::Transcribe { task, text } => {
            folder()?.transcribe(&task, &text)?;
            writeln!(out, "Recorded what {task} says.")?;
        }
        AgentCommand::Grade {
            task,
            rubric,
            confidence,
            comment,
            model,
        } => {
            let grade = folder()?.grade(&task, &rubric, confidence, &comment, &model)?;
            let labels = grade.rubric_labels.join(", ");
            let points = format_g(grade.points);
            writeln!(
                out,
                "{task}: {labels} ({points} points), for the teacher to check."
            )?;
        }
        AgentCommand::Record { file, model } => {
            let mut results = String::new();
            if file == Path::new("-") {
                std::io::stdin().read_to_string(&mut results)?;
            } else {
                results = std::fs::read_to_string(here.join(&file))
                    .with_context(|| format!("{} could not be read", file.display()))?;
            }
            let done = folder()?.record(&results, &model);
            let failed = done.iter().filter(|one| one.done.is_err()).count();
            for one in &done {
                match &one.done {
                    Ok(what) => writeln!(out, "Line {}: {}: {what}", one.line, one.task)?,
                    Err(why) => writeln!(out, "Line {}: not recorded: {why}", one.line)?,
                }
            }
            if failed > 0 {
                bail!("{failed} of {} lines were not recorded", done.len());
            }
        }
        AgentCommand::CheckKey { file, json } => {
            let text = std::fs::read_to_string(here.join(&file))
                .with_context(|| format!("{} could not be read", file.display()))?;
            let KeyCheck {
                errors, warnings, ..
            } = match Transcription::find(here) {
                // There the pictures the key shows are checked too.
                Some(folder) => folder.check_key(&text),
                None => check_answer_key(&text),
            };
            if json {
                print_json(out, &json!({ "errors": errors, "warnings": warnings }))?;
            } else {
                for error in &errors {
                    writeln!(out, "Error: {error}")?;
                }
                for warning in &warnings {
                    writeln!(out, "Warning: {warning}")?;
                }
                if errors.is_empty() && warnings.is_empty() {
                    writeln!(out, "Nothing wrong was found.")?;
                }
            }
            if !errors.is_empty() {
                bail!("the key cannot be used yet");
            }
        }
        AgentCommand::Suggest {
            question,
            kind,
            message,
            version,
            correct,
            partial,
        } => {
            let made = folder()?.suggest(Fix {
                kind: kind.into(),
                question,
                version,
                message,
                correct,
                partial,
            })?;
            writeln!(out, "Suggested as {}. The teacher decides.", made.id)?;
        }
        AgentCommand::Suggestions { json } => {
            let made = folder()?.suggestions();
            if json {
                return print_json(out, &serde_json::to_value(made)?);
            }
            for one in &made {
                let decision = match one.decision.as_str() {
                    "" => "waiting",
                    decision => decision,
                };
                writeln!(
                    out,
                    "{}  {}  {decision}: {}",
                    one.id, one.question, one.message
                )?;
                if one.fixable {
                    writeln!(out, "    {}", one.fix)?;
                }
            }
            if made.is_empty() {
                writeln!(out, "Nothing was suggested yet.")?;
            }
        }
        AgentCommand::ShowPage { page } => {
            let path = Transcription::around(here)?.show_page(page)?;
            writeln!(out, "{}", path.display())?;
        }
        AgentCommand::CutPicture {
            page,
            x,
            y,
            width,
            height,
            name,
        } => {
            let cut = Cut {
                x,
                y,
                width,
                height,
            };
            let picture = Transcription::around(here)?.cut_picture(page, cut, &name)?;
            // As it stands under a question, whose lines start with "- ".
            writeln!(out, "  - **Image**\n    - {picture}")?;
        }
        AgentCommand::Mcp { .. } => unreachable!("answered by `run`"),
    }
    Ok(())
}

/// The tasks to show: the open ones, or all.
fn listed(
    folder: &Folder,
    question: Option<&str>,
    all: bool,
) -> Result<Vec<Task>, gradercraft_core::assistant::AssistantError> {
    let mut tasks = folder.tasks()?;
    tasks.retain(|task| {
        (all || task.status == TaskStatus::Open) && question.is_none_or(|q| task.question.id == q)
    });
    Ok(tasks)
}

fn print_json(out: &mut impl Write, value: &Value) -> anyhow::Result<()> {
    serde_json::to_writer_pretty(&mut *out, value)?;
    writeln!(out)?;
    Ok(())
}

fn show(out: &mut impl Write, task: &Task) -> std::io::Result<()> {
    let question = &task.question;
    let points = format_g(question.possible_points);
    writeln!(
        out,
        "{} ({points} points)\n\n{}\n",
        task.id, question.prompt
    )?;
    if !question.expected_answers.is_empty() {
        writeln!(out, "Correct: {}", question.expected_answers.join(" | "))?;
    }
    for option in &question.rubric {
        let points = option.points_delta;
        let sign = if points < 0.0 { "" } else { "+" };
        // Said on each criterion, since the group is only part of its label.
        let rule = match &option.group {
            Some(group) if option.pick_one => format!(", only one of {group}"),
            _ => String::new(),
        };
        writeln!(out, "- {} ({sign}{}{rule})", option.label, format_g(points))?;
    }
    match &task.picture {
        Some(picture) => writeln!(out, "\nThe answer's picture: {picture}")?,
        None => writeln!(out, "\nThere is no picture of this answer.")?,
    }
    if !task.text.is_empty() {
        writeln!(out, "Its text:\n{}", task.text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
