//! The AI services Setup offers, how each is asked one short question, and
//! what went wrong in plain words.

use super::web::{Asked, Reply};
use serde_json::{Value, json};
use std::time::Duration;

/// How a service is spoken to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Ollama,
    AnthropicMessages,
    /// OpenAI's chat completions, which Gemini also answers.
    OpenAiChat,
}

impl Dialect {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::AnthropicMessages => "anthropic-messages",
            Self::OpenAiChat => "openai-chat",
        }
    }
}

#[derive(Debug)]
pub struct Service {
    pub name: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub dialect: Dialect,
    /// The address its requests start with.
    pub host: &'static str,
    /// Reads pictures and text. Each service's small, low-cost model.
    pub model: &'static str,
    /// The environment variable that may hold its key; empty without a key.
    pub key_env: &'static str,
    pub key_url: &'static str,
}

/// Ollama on this computer: always there to choose, and the default.
pub const LOCAL: Service = Service {
    name: "ollama",
    label: "Ollama",
    summary: "A local model: free, and nothing leaves this computer.",
    dialect: Dialect::Ollama,
    host: "http://127.0.0.1:11434",
    model: "qwen3.5:9b",
    key_env: "",
    key_url: "",
};

pub const SERVICES: [Service; 3] = [
    Service {
        name: "anthropic",
        label: "Anthropic (Claude)",
        summary: "Claude models over Anthropic’s API, pay per use.",
        dialect: Dialect::AnthropicMessages,
        host: "https://api.anthropic.com/v1",
        model: "claude-haiku-5-5",
        key_env: "ANTHROPIC_API_KEY",
        key_url: "https://console.anthropic.com/settings/keys",
    },
    Service {
        name: "gemini",
        label: "Google (Gemini)",
        summary: "Gemini models over Google’s Gemini API, pay per use.",
        dialect: Dialect::OpenAiChat,
        host: "https://generativelanguage.googleapis.com/v1beta/openai",
        model: "gemini-3.5-flash-lite",
        key_env: "GEMINI_API_KEY",
        key_url: "https://aistudio.google.com/apikey",
    },
    Service {
        name: "openai",
        label: "OpenAI (GPT)",
        summary: "GPT models over OpenAI’s API, pay per use.",
        dialect: Dialect::OpenAiChat,
        host: "https://api.openai.com/v1",
        model: "gpt-6-luna",
        key_env: "OPENAI_API_KEY",
        key_url: "https://platform.openai.com/api-keys",
    },
];

const TEST_PROMPT: &str = "Reply with the single word: ready";
/// Room for a model that thinks before it answers.
const TEST_TOKENS: u32 = 512;

impl Service {
    pub fn cloud(&self) -> bool {
        self.dialect != Dialect::Ollama
    }

    /// The host name a person recognises.
    pub fn hostname(&self) -> &'static str {
        let after = self.host.split("://").nth(1).unwrap_or(self.host);
        after.split(['/', ':']).next().unwrap_or(after)
    }

    /// The request that tests it, with no student data.
    pub fn test_request(&self, key: &str) -> Asked {
        let messages = json!([{"role": "user", "content": TEST_PROMPT}]);
        let (path, headers, body) = match self.dialect {
            Dialect::Ollama => (
                "/api/chat",
                Vec::new(),
                json!({"model": self.model, "messages": messages, "stream": false,
                       "options": {"num_predict": TEST_TOKENS}}),
            ),
            Dialect::AnthropicMessages => (
                "/messages",
                vec![
                    ("x-api-key", key.to_string()),
                    ("anthropic-version", "2023-06-01".to_string()),
                ],
                json!({"model": self.model, "messages": messages, "max_tokens": TEST_TOKENS}),
            ),
            Dialect::OpenAiChat => (
                "/chat/completions",
                vec![("authorization", format!("Bearer {key}"))],
                json!({"model": self.model, "messages": messages,
                       "max_completion_tokens": TEST_TOKENS}),
            ),
        };
        Asked {
            url: format!("{}{path}", self.host),
            headers,
            body: Some(body),
            // A local model is first read from disk.
            limit: Duration::from_secs(if self.cloud() { 45 } else { 180 }),
        }
    }

    /// Whether a successful reply has the shape of an answer.
    pub fn answered(&self, body: &Value) -> bool {
        match self.dialect {
            Dialect::Ollama => body["message"].is_object(),
            Dialect::AnthropicMessages => body["content"].is_array(),
            Dialect::OpenAiChat => body["choices"].as_array().is_some_and(|c| !c.is_empty()),
        }
    }
}

/// What the service itself said went wrong, on one short line.
pub fn message(reply: &Reply) -> String {
    // Gemini wraps its error in a list.
    let body = reply.body.get(0).unwrap_or(&reply.body);
    let said = body["error"]["message"]
        .as_str()
        .or_else(|| body["error"].as_str())
        .unwrap_or_default();
    let line = said.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(300).collect()
}

/// Why a provider did not answer, most useful line first.
pub fn unreachable(service: &Service, why: &str) -> Vec<String> {
    let plain = if service.cloud() {
        format!(
            "GraderCraft could not reach {}. Check that this computer is online, then try again.",
            service.hostname()
        )
    } else {
        "Ollama is not running on this computer. Install it from https://ollama.com/download, \
         open it, then try again."
            .into()
    };
    vec![plain, why.to_string()]
}

/// Why a provider refused, in plain words, then what it said itself.
pub fn explain(service: &Service, status: u16, said: &str) -> Vec<String> {
    let lowered = said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lowered.contains(w));
    let plain = if !service.cloud() {
        if status == 404 {
            format!(
                "Ollama is running, but the model {} is not installed. In a terminal, run: ollama pull {}",
                service.model, service.model
            )
        } else {
            "Ollama answered with an error.".into()
        }
    // Money first: a service without credit may answer with any status.
    } else if status == 402 || has(&["credit balance", "billing", "quota", "payment"]) {
        "The key was read, but the account behind it has no credit left or has reached its limit. \
         Add credit on the service’s billing page, then try again."
            .into()
    } else if status == 401 || has(&["valid api key", "api key not valid", "incorrect api key"]) {
        "The service did not accept the key. Copy it again from the key page, all of it, and paste \
         it here."
            .into()
    } else {
        match status {
            403 => "The key is real, but it is not allowed to do this. Check on the service’s \
                    site that the key may use its models."
                .into(),
            404 => format!(
                "The service answered, but does not offer the model GraderCraft asks for ({}).",
                service.model
            ),
            429 => "The service is getting too many requests from this account. Wait a minute, \
                    then try again."
                .into(),
            500.. => "The service has a problem of its own. Try again in a few minutes.".into(),
            _ => "The service answered in a way GraderCraft did not expect.".into(),
        }
    };
    let mut lines = vec![plain];
    if said.is_empty() {
        lines.push(format!("{} answered with status {status}.", service.label));
    } else {
        lines.push(format!("{} said: {said}", service.label));
    }
    lines
}
