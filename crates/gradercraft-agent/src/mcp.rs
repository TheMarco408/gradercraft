//! An assistant's folder as an MCP server (modelcontextprotocol.io), for apps
//! that cannot run commands: one JSON-RPC message a line, in and out.
//!
//! It is also the strictest way to hand work over. An assistant that only has
//! these tools has no file access at all, and none of them reaches outside
//! the folder.

use crate::listed;
use base64::Engine;
use gradercraft_core::assistant::folder::{DEFAULT_CONFIDENCE, Folder, Task};
use gradercraft_core::assistant::suggestions::Fix;
use gradercraft_core::assistant::{AssistantError, TOOLS_GUIDE};
use gradercraft_core::qa::check_answer_key;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::io::{BufRead, Write};

/// Newest first. A client that asks for another gets the newest.
const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
    })
}

fn tools() -> Vec<Value> {
    let task = json!({"type": "string", "description": "A task id, like og-1a2b3c4d/q2."});
    let texts = json!({"type": "array", "items": {"type": "string"}});
    vec![
        tool(
            "status",
            "How many answers are still to grade, suggested by you, or graded before.",
            json!({}),
            &[],
        ),
        tool(
            "list_tasks",
            "The answers still to grade, question by question: prompt, correct answers, rubric \
             options, and the text if it was read. Call show_task to see what the student wrote.",
            json!({
                "question": {"type": "string", "description": "Only this question, like q2."},
                "include_graded": {"type": "boolean", "description": "Also what is graded already."},
                "limit": {"type": "integer", "minimum": 1},
            }),
            &[],
        ),
        tool(
            "show_task",
            "One task, with the picture of the student's answer. Grade from the picture: the \
             text is often wrong for handwriting.",
            json!({"task": task}),
            &["task"],
        ),
        tool(
            "transcribe",
            "Record exactly what the student wrote, read from the picture, when the text is \
             wrong or empty.",
            json!({"task": task, "text": {"type": "string"}}),
            &["task", "text"],
        ),
        tool(
            "grade",
            "Suggest a grade by rubric option labels, exactly as listed. GraderCraft works out \
             the points, and the teacher checks every suggestion.",
            json!({
                "task": task,
                "rubric": {"type": "array", "items": {"type": "string"}, "minItems": 1},
                "confidence": {"type": "number", "minimum": 0, "maximum": 1},
                "comment": {"type": "string", "description": "One short sentence for the teacher: why."},
            }),
            &["task", "rubric", "confidence", "comment"],
        ),
        tool(
            "check_answer_key",
            "What GraderCraft itself finds wrong in the answer key. Read it before grading.",
            json!({}),
            &[],
        ),
        tool(
            "suggest_fix",
            "Tell the teacher something in the answer key is wrong, instead of grading around \
             it. Kind \"answer\" with \"correct\" proposes the answers to accept; kind \"rubric\" \
             with \"partial\" proposes a complete set of partial credit, either all awards or all \
             deductions. The teacher accepts or dismisses it.",
            json!({
                "question": {"type": "string"},
                "kind": {"type": "string", "enum": ["answer", "rubric", "question", "other"]},
                "message": {"type": "string"},
                "version": {"type": "string", "description": "Only for a key with versions."},
                "correct": texts,
                "partial": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {"label": {"type": "string"}, "points": {"type": "number"}},
                        "required": ["label", "points"],
                    },
                },
            }),
            &["question", "kind", "message"],
        ),
        tool(
            "list_suggestions",
            "The fixes you suggested, and what the teacher decided.",
            json!({}),
            &[],
        ),
    ]
}

/// Answer messages until the app closes the connection.
pub fn serve(folder: Folder, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    let mut server = Server::new(folder);
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str(&line) {
            Ok(message) => server.handle(&message),
            Err(_) => Some(error(&Value::Null, PARSE_ERROR, "not JSON")),
        };
        if let Some(reply) = reply {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

struct Server {
    folder: Folder,
    /// The app, named with the grades it gives.
    client: String,
}

fn result(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn text(text: impl Into<String>) -> Value {
    json!({"type": "text", "text": text.into()})
}

/// What a tool gives back: its content, or why it did not work.
type Told = Result<Vec<Value>, String>;

fn told(value: &Value) -> Told {
    Ok(vec![text(
        serde_json::to_string_pretty(value).unwrap_or_default(),
    )])
}

fn arguments<T: DeserializeOwned>(given: &Value) -> Result<T, String> {
    let given = if given.is_null() {
        json!({})
    } else {
        given.clone()
    };
    serde_json::from_value(given).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct OneTask {
    task: String,
}

#[derive(Deserialize)]
struct Listing {
    question: Option<String>,
    #[serde(default)]
    include_graded: bool,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct Transcript {
    task: String,
    text: String,
}

#[derive(Deserialize)]
struct Grade {
    task: String,
    rubric: Vec<String>,
    confidence: Option<f64>,
    #[serde(default)]
    comment: String,
}

impl Server {
    fn new(folder: Folder) -> Self {
        Self {
            folder,
            client: String::new(),
        }
    }

    /// One message in, its reply out; nothing for a notification.
    fn handle(&mut self, message: &Value) -> Option<Value> {
        if let Value::Array(batch) = message {
            let replies: Vec<Value> = batch.iter().filter_map(|one| self.handle(one)).collect();
            return (!replies.is_empty()).then_some(Value::Array(replies));
        }
        let id = message.get("id");
        let method = message["method"].as_str();
        let (Some(method), Some("2.0")) = (method, message["jsonrpc"].as_str()) else {
            let id = id.unwrap_or(&Value::Null);
            return Some(error(id, INVALID_REQUEST, "not a JSON-RPC 2.0 request"));
        };
        let id = id?;
        let params = &message["params"];
        Some(match method {
            "initialize" => {
                let name = params["clientInfo"]["name"].as_str();
                self.client = name.unwrap_or_default().to_string();
                let asked = params["protocolVersion"].as_str().unwrap_or_default();
                let known = PROTOCOLS.iter().find(|protocol| **protocol == asked);
                let version = env!("CARGO_PKG_VERSION");
                result(
                    id,
                    json!({
                        "protocolVersion": known.unwrap_or(&PROTOCOLS[0]),
                        "capabilities": {"tools": {"listChanged": false}},
                        "serverInfo": {"name": "gradercraft", "version": version},
                        "instructions": TOOLS_GUIDE,
                    }),
                )
            }
            "ping" => result(id, json!({})),
            "tools/list" => result(id, json!({ "tools": tools() })),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                match self.call(name, &params["arguments"]) {
                    // What went wrong goes to the model, which can correct
                    // its call.
                    Some(Ok(content)) => result(id, json!({"content": content, "isError": false})),
                    Some(Err(why)) => result(id, json!({"content": [text(why)], "isError": true})),
                    None => error(id, INVALID_PARAMS, &format!("no tool {name:?}")),
                }
            }
            _ => error(id, METHOD_NOT_FOUND, &format!("no method {method}")),
        })
    }

    fn call(&self, name: &str, given: &Value) -> Option<Told> {
        Some(match name {
            "status" => self.status(),
            "list_tasks" => arguments(given).and_then(|asked| self.list(&asked)),
            "show_task" => arguments(given).and_then(|asked: OneTask| self.show(&asked.task)),
            "transcribe" => arguments(given).and_then(|asked: Transcript| {
                self.folder
                    .transcribe(&asked.task, &asked.text)
                    .map_err(why)?;
                told(&json!({"saved": true}))
            }),
            "grade" => arguments(given).and_then(|asked| self.grade(&asked)),
            "check_answer_key" => self.folder.key_text().map_err(why).and_then(|key| {
                let check = check_answer_key(&key);
                told(&json!({"errors": check.errors, "warnings": check.warnings}))
            }),
            "suggest_fix" => arguments(given).and_then(|fix: Fix| {
                let made = self.folder.suggest(fix).map_err(why)?;
                told(&json!({"id": made.id, "recorded": true}))
            }),
            "list_suggestions" => told(&json!(self.folder.suggestions())),
            _ => return None,
        })
    }

    fn status(&self) -> Told {
        let progress = self.folder.progress().map_err(why)?;
        told(&json!({
            "students": progress.students,
            "to_grade": progress.open,
            "suggested_by_you": progress.suggested,
            "graded_before": progress.graded_by_teacher,
        }))
    }

    /// A task without paths: the assistant cannot open them.
    fn row(task: &Task) -> Value {
        let mut row = task.to_json();
        if let Some(fields) = row.as_object_mut() {
            fields.remove("response_image");
            fields.remove("figures");
            fields.insert("has_image".into(), json!(task.picture.is_some()));
        }
        row
    }

    fn list(&self, asked: &Listing) -> Told {
        let question = asked.question.as_deref().filter(|q| !q.is_empty());
        let tasks = listed(&self.folder, question, asked.include_graded).map_err(why)?;
        let most = asked.limit.unwrap_or(usize::MAX);
        let rows: Vec<Value> = tasks.iter().take(most).map(Self::row).collect();
        told(&Value::Array(rows))
    }

    fn show(&self, task: &str) -> Told {
        let task = self.folder.task(task).map_err(why)?;
        let mut content = told(&Self::row(&task))?;
        for figure in task.figures() {
            if let Some(picture) = self.picture(figure) {
                content.push(text("Printed with the question or its correct answer:"));
                content.push(picture);
            }
        }
        match task.picture.as_deref().and_then(|path| self.picture(path)) {
            Some(picture) => content.extend([text("The student's answer:"), picture]),
            None => content.push(text(
                "There is no picture of this answer: grade from the text, or leave it for the \
                 teacher.",
            )),
        }
        Ok(content)
    }

    fn picture(&self, path: &str) -> Option<Value> {
        let kind = match path.rsplit('.').next()?.to_lowercase().as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            _ => return None,
        };
        let bytes = self.folder.file(path)?;
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        Some(json!({"type": "image", "data": data, "mimeType": kind}))
    }

    fn grade(&self, asked: &Grade) -> Told {
        let confidence = asked.confidence.unwrap_or(DEFAULT_CONFIDENCE);
        let made = self
            .folder
            .grade(
                &asked.task,
                &asked.rubric,
                confidence,
                &asked.comment,
                &self.client,
            )
            .map_err(why)?;
        told(&json!({"points": made.points, "rubric": made.rubric_labels}))
    }
}

fn why(e: AssistantError) -> String {
    e.to_string()
}
