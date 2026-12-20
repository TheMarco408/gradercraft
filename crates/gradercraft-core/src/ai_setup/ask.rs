//! Asking the model a question whose answer is JSON of a given shape, the
//! same way for every service.

use super::services::{self, Dialect, Service};
use super::web::{Asked, Reply};
use super::{AiError, AiSetup, handwriting, redacted};
use base64::Engine;
use serde_json::{Value, json};
use std::time::Duration;

/// How long to wait before each new try of a request that failed for a
/// passing reason.
const PAUSES: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(6),
    Duration::from_secs(15),
];

/// One question. Each stands alone: the model is told nothing of the others.
pub struct Question<'a> {
    pub system: &'a str,
    pub prompt: &'a str,
    /// A PNG.
    pub picture: Option<&'a [u8]>,
    /// The JSON schema of the answer. Every property is required and no
    /// others are allowed: all services accept that form.
    pub schema: Value,
    /// Room for the answer and for what a model thinks first.
    pub max_tokens: u32,
    /// Copying needs little thought; judging needs more.
    pub judge: bool,
}

/// The model's answer, and what it took.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub value: Value,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AskError {
    /// This question was not answered; another may be.
    #[error("{0}")]
    This(String),
    /// Nothing more can be asked now: no credit, no connection, consent
    /// taken back.
    #[error("{0}")]
    All(String),
    /// The person stopped the work.
    #[error("Stopped.")]
    Stopped,
}

/// The AI in use, checked: it may read and grade handwriting.
pub struct ReadyAi<'a> {
    setup: &'a AiSetup,
    service: &'static Service,
    key: String,
}

impl AiSetup {
    /// The AI for reading and grading handwriting, or why there is none.
    pub fn ready(&self) -> Result<ReadyAi<'_>, AiError> {
        let choices = self.choices()?;
        let service = choices.in_use();
        let key = self.key(service).map(|(key, _)| key);
        let problems = self.problems(&choices, service, key.is_some());
        if !problems.is_empty() {
            return Err(AiError::Refused(format!(
                "AI isn't ready on this server. {}",
                problems.join(" ")
            )));
        }
        let (available, _, reason) = handwriting(&choices, service, true);
        if !available {
            return Err(AiError::Refused(format!("{reason}.")));
        }
        Ok(ReadyAi {
            setup: self,
            service,
            key: key.unwrap_or_default(),
        })
    }
}

impl ReadyAi<'_> {
    pub fn cloud(&self) -> bool {
        self.service.cloud()
    }

    pub fn name(&self) -> &'static str {
        self.service.name
    }

    pub fn label(&self) -> &'static str {
        self.service.label
    }

    pub fn model(&self) -> &'static str {
        self.service.model
    }

    pub fn hostname(&self) -> &'static str {
        self.service.hostname()
    }

    /// What the teacher is told before work is sent; `None` when it stays on
    /// this computer. The counts are of what the work may send at most.
    pub fn confirm(&self, pictures: usize, texts: usize, students: usize) -> Option<String> {
        if !self.cloud() {
            return None;
        }
        let count = |n: usize, one: &str| {
            (n > 0).then(|| format!("{n} {one}{}", if n == 1 { "" } else { "s" }))
        };
        let parts: Vec<String> = [
            count(pictures, "answer picture"),
            count(texts, "grading request"),
        ]
        .into_iter()
        .flatten()
        .collect();
        Some(format!(
            "{} from {} will be sent to {}.\n\n{}",
            parts.join(" and "),
            count(students, "student").unwrap_or_default(),
            self.hostname(),
            super::statement(self.service, true),
        ))
    }

    /// Whether it may still be used: the teacher can take back consent or
    /// choose another AI while work is running.
    fn still_allowed(&self) -> Result<(), AskError> {
        let choices = self
            .setup
            .choices()
            .map_err(|e| AskError::All(e.to_string()))?;
        let same = choices.in_use().name == self.service.name;
        if same && self.setup.problems(&choices, self.service, true).is_empty() {
            Ok(())
        } else {
            Err(AskError::All(
                "The AI setup changed, so nothing more was sent.".into(),
            ))
        }
    }

    /// Ask, trying again when the service is busy. `pause` waits that long,
    /// or says the work was stopped (`false`).
    pub fn ask(
        &self,
        question: &Question<'_>,
        pause: &dyn Fn(Duration) -> bool,
    ) -> Result<Told, AskError> {
        let mut waits = PAUSES.iter();
        loop {
            self.still_allowed()?;
            let (passing, why) =
                match self
                    .setup
                    .web
                    .ask(request(self.service, &self.key, question))
                {
                    Ok(reply) if reply.status == 200 => return answer(self.service, &reply.body),
                    Ok(reply) => {
                        let said = redacted(&services::message(&reply), &self.key);
                        let why = services::explain(self.service, reply.status, &said).join(" ");
                        if refuses_everything(&reply, &said) {
                            return Err(AskError::All(why));
                        }
                        let passing = matches!(reply.status, 408 | 409 | 429 | 500..);
                        if !passing {
                            return Err(AskError::This(why));
                        }
                        (passing, why)
                    }
                    Err(e) => {
                        let said = redacted(&e.0, &self.key);
                        (
                            self.service.cloud(),
                            services::unreachable(self.service, &said).join(" "),
                        )
                    }
                };
            match waits.next() {
                Some(wait) if passing => {
                    if !pause(*wait) {
                        return Err(AskError::Stopped);
                    }
                }
                _ => return Err(AskError::All(why)),
            }
        }
    }
}

/// Whether every other request would be refused for the same reason.
fn refuses_everything(reply: &Reply, said: &str) -> bool {
    let said = said.to_lowercase();
    matches!(reply.status, 401..=404)
        || ["credit balance", "billing", "insufficient_quota", "api key"]
            .iter()
            .any(|words| said.contains(words))
}

fn request(service: &Service, key: &str, question: &Question<'_>) -> Asked {
    let picture = question
        .picture
        .map(|png| base64::engine::general_purpose::STANDARD.encode(png));
    let (path, headers, body) = match service.dialect {
        Dialect::Ollama => {
            let mut user = json!({"role": "user", "content": question.prompt});
            if let Some(picture) = picture {
                user["images"] = json!([picture]);
            }
            (
                "/api/chat",
                Vec::new(),
                json!({
                    "model": service.model,
                    "messages": [{"role": "system", "content": question.system}, user],
                    "stream": false,
                    "think": false,
                    "format": question.schema,
                    "options": {"temperature": 0, "num_predict": question.max_tokens},
                }),
            )
        }
        Dialect::AnthropicMessages => {
            let mut content = Vec::new();
            if let Some(picture) = picture {
                content.push(json!({"type": "image", "source": {
                    "type": "base64", "media_type": "image/png", "data": picture,
                }}));
            }
            content.push(json!({"type": "text", "text": question.prompt}));
            (
                "/messages",
                vec![
                    ("x-api-key", key.to_string()),
                    ("anthropic-version", "2023-06-01".to_string()),
                ],
                json!({
                    "model": service.model,
                    "max_tokens": question.max_tokens,
                    "system": question.system,
                    "messages": [{"role": "user", "content": content}],
                    "output_config": {
                        "effort": if question.judge { "medium" } else { "low" },
                        "format": {"type": "json_schema", "schema": question.schema},
                    },
                }),
            )
        }
        Dialect::OpenAiChat => {
            let mut content = vec![json!({"type": "text", "text": question.prompt})];
            if let Some(picture) = picture {
                content.push(json!({"type": "image_url", "image_url": {
                    "url": format!("data:image/png;base64,{picture}"),
                }}));
            }
            (
                "/chat/completions",
                vec![("authorization", format!("Bearer {key}"))],
                json!({
                    "model": service.model,
                    "messages": [
                        {"role": "system", "content": question.system},
                        {"role": "user", "content": content},
                    ],
                    "max_completion_tokens": question.max_tokens,
                    "response_format": {"type": "json_schema", "json_schema": {
                        "name": "answer", "strict": true, "schema": question.schema,
                    }},
                }),
            )
        }
    };
    Asked {
        url: format!("{}{path}", service.host),
        headers,
        body: Some(body),
        limit: Duration::from_secs(if service.cloud() { 120 } else { 300 }),
    }
}

/// The answer in a successful reply.
fn answer(service: &Service, body: &Value) -> Result<Told, AskError> {
    let (text, ended, usage) = match service.dialect {
        Dialect::Ollama => (
            body["message"]["content"].as_str().map(str::to_string),
            &body["done_reason"],
            [&body["prompt_eval_count"], &body["eval_count"]],
        ),
        Dialect::AnthropicMessages => (
            // Thinking may come before the text.
            body["content"].as_array().map(|blocks| {
                blocks
                    .iter()
                    .filter(|block| block["type"] == "text")
                    .filter_map(|block| block["text"].as_str())
                    .collect()
            }),
            &body["stop_reason"],
            [
                &body["usage"]["input_tokens"],
                &body["usage"]["output_tokens"],
            ],
        ),
        Dialect::OpenAiChat => (
            body["choices"][0]["message"]["content"]
                .as_str()
                .map(str::to_string),
            &body["choices"][0]["finish_reason"],
            [
                &body["usage"]["prompt_tokens"],
                &body["usage"]["completion_tokens"],
            ],
        ),
    };
    match ended.as_str().unwrap_or_default() {
        "max_tokens" | "length" => {
            return Err(AskError::This(format!(
                "{} did not finish its answer.",
                service.label
            )));
        }
        "refusal" | "content_filter" => {
            return Err(AskError::This(format!(
                "{} declined to answer.",
                service.label
            )));
        }
        _ => {}
    }
    let value = text.as_deref().and_then(object_in).ok_or_else(|| {
        AskError::This(format!(
            "{} answered in a form GraderCraft cannot read.",
            service.label
        ))
    })?;
    Ok(Told {
        value,
        input_tokens: usage[0].as_u64(),
        output_tokens: usage[1].as_u64(),
    })
}

/// The JSON object in a text: some models put words or a fence around it.
fn object_in(text: &str) -> Option<Value> {
    let parsed = |text: &str| {
        serde_json::from_str::<Value>(text)
            .ok()
            .filter(Value::is_object)
    };
    parsed(text.trim()).or_else(|| parsed(text.get(text.find('{')?..=text.rfind('}')?)?))
}

#[cfg(test)]
mod tests {
    use super::super::services::{LOCAL, SERVICES};
    use super::*;

    fn question() -> Question<'static> {
        Question {
            system: "Copy.",
            prompt: "Read it.",
            picture: Some(b"png"),
            schema: json!({"type": "object"}),
            max_tokens: 100,
            judge: false,
        }
    }

    #[test]
    fn each_service_gets_the_picture_the_schema_and_its_key() {
        let body = |service: &Service| request(service, "k", &question()).body.unwrap();
        let claude = body(&SERVICES[0]);
        assert_eq!(
            claude["messages"][0]["content"][0]["source"]["data"],
            "cG5n"
        );
        assert_eq!(
            claude["output_config"]["format"]["schema"]["type"],
            "object"
        );
        // Not accepted by current Claude models.
        assert!(claude.get("temperature").is_none());
        let gpt = body(&SERVICES[2]);
        assert_eq!(
            gpt["messages"][1]["content"][1]["image_url"]["url"],
            "data:image/png;base64,cG5n"
        );
        assert_eq!(gpt["response_format"]["json_schema"]["strict"], true);
        let local = request(&LOCAL, "", &question());
        assert!(local.headers.is_empty());
        assert_eq!(local.body.unwrap()["messages"][1]["images"][0], "cG5n");
    }

    #[test]
    fn answers_are_found_by_kind_and_cut_ones_are_refused() {
        let claude = &SERVICES[0];
        let told = answer(
            claude,
            &json!({
                "content": [{"type": "thinking", "thinking": ""},
                            {"type": "text", "text": "{\"text\": \"5\"}"}],
                "stop_reason": "end_turn",
                "usage": {"input_tokens": 9, "output_tokens": 3},
            }),
        )
        .unwrap();
        assert_eq!(told.value["text"], "5");
        assert_eq!((told.input_tokens, told.output_tokens), (Some(9), Some(3)));
        for (reason, words) in [("max_tokens", "finish"), ("refusal", "declined")] {
            let cut = json!({"content": [{"type": "text", "text": "{}"}], "stop_reason": reason});
            let refused = answer(claude, &cut).unwrap_err().to_string();
            assert!(refused.contains(words), "{refused}");
        }
        assert_eq!(
            object_in("Here:\n```json\n{\"a\": 1}\n```").unwrap()["a"],
            1
        );
        assert!(object_in("} no {").is_none());
        assert!(object_in("[1]").is_none());
    }
}
