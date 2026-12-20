//! Which AI GraderCraft may use, and on what terms: the Setup page's rules.
//!
//! - A local model runs in Ollama on this computer; nothing leaves it.
//! - A cloud service needs a key, kept in the system's password store (or an
//!   environment variable), and the teacher's consent to send student work
//!   there. Consent is for one service at one address: if where the data
//!   goes changes, it is asked again.
//! - `GRADERCRAFT_AI_ALLOW_CLOUD=0` turns cloud services off for the whole
//!   computer, whatever a person chose.
//!
//! The choices are in `ai.json` in the server folder. A key is never written
//! to a file and never in a message.

mod ask;
mod services;
mod web;

pub use ask::{AskError, Question, ReadyAi, Told};
pub(crate) use web::https_agent;
pub use web::{Asked, Reply, SystemWeb, Web, WebError};

use crate::key_store::KeyStore;
use crate::registry::utc_now_iso;
use crate::settings::write_private;
use serde::{Deserialize, Serialize};
use services::{LOCAL, SERVICES, Service};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const SETTINGS_FILE: &str = "ai.json";
pub const ALLOW_CLOUD_ENV: &str = "GRADERCRAFT_AI_ALLOW_CLOUD";
const FILE_VERSION: u32 = 1;
/// Raise it when the consent's wording changes in substance: everyone is
/// asked again.
const CONSENT_VERSION: u32 = 1;

/// Why something in the AI setup was refused, in words for the teacher.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AiError {
    /// There is no such service or provider.
    #[error("{0}")]
    NotFound(String),
    /// It cannot be done now: the message says what is needed first.
    #[error("{0}")]
    Refused(String),
}

/// The teacher's agreement to send student work to one service.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Consent {
    provider: String,
    /// Where the data goes and how, hashed: it stops counting when that
    /// changes.
    fingerprint: String,
    version: u32,
    granted_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Choices {
    version: u32,
    provider: String,
    /// The cloud services added on this computer.
    #[serde(default)]
    services: Vec<String>,
    #[serde(default)]
    consents: Vec<Consent>,
    #[serde(default)]
    local_model_for_handwriting: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            provider: LOCAL.name.into(),
            services: Vec::new(),
            consents: Vec::new(),
            local_model_for_handwriting: false,
        }
    }
}

impl Choices {
    /// The provider in use; the local one when the chosen service is gone.
    fn in_use(&self) -> &'static Service {
        self.providers()
            .find(|s| s.name == self.provider)
            .unwrap_or(&LOCAL)
    }

    /// The local provider, then each added service.
    fn providers(&self) -> impl Iterator<Item = &'static Service> {
        std::iter::once(&LOCAL).chain(
            SERVICES
                .iter()
                .filter(|s| self.services.iter().any(|name| name == s.name)),
        )
    }

    fn provider(&self, name: &str) -> Result<&'static Service, AiError> {
        self.providers()
            .find(|s| s.name == name)
            .ok_or_else(|| AiError::NotFound(format!("There is no AI provider called \"{name}\".")))
    }

    fn consented(&self, service: &Service) -> bool {
        self.consents.iter().any(|c| {
            c.provider == service.name
                && c.version == CONSENT_VERSION
                && c.fingerprint == fingerprint(service)
        })
    }
}

fn fingerprint(service: &Service) -> String {
    let parts = serde_json::json!([
        service.name,
        service.host,
        service.dialect.name(),
        service.key_env
    ]);
    Sha256::digest(parts.to_string())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The contract's `ConsentInfo`.
#[derive(Debug, Clone, Serialize)]
pub struct ConsentInfo {
    pub title: String,
    pub paragraphs: Vec<String>,
    pub leaves_machine: Vec<String>,
    pub accept_label: String,
}

/// The contract's `ProviderInfo`.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderInfo {
    pub name: String,
    pub label: String,
    pub summary: String,
    pub host: String,
    pub cloud: bool,
    pub status: String,
    pub in_use: bool,
    pub needs_key: bool,
    /// `environment`, `keystore` or empty (no key).
    pub key_source: String,
    pub removable: bool,
    /// Always false: no provider signs in by running a command.
    pub credential_command: bool,
    pub consent: Option<ConsentInfo>,
}

/// The contract's `ServiceChoice`.
#[derive(Debug, Clone, Serialize)]
pub struct ServiceChoice {
    pub name: String,
    pub label: String,
    pub summary: String,
    pub setup_hint: String,
    pub host: String,
    pub key_url: String,
    pub needs_key: bool,
    pub installed: bool,
    pub unavailable: String,
}

/// The contract's `AISetup`.
#[derive(Debug, Clone, Serialize)]
pub struct AiSetupInfo {
    pub provider: String,
    pub label: String,
    pub cloud: bool,
    pub host: String,
    pub problems: Vec<String>,
    pub consent: Option<ConsentInfo>,
    pub consent_given: bool,
    pub cloud_allowed: bool,
    pub statement: String,
    pub providers: Vec<ProviderInfo>,
    pub services: Vec<ServiceChoice>,
    pub keystore_available: bool,
    pub keystore_name: String,
    pub keystore_reason: String,
    pub can_configure: bool,
    pub handwriting_ai: bool,
    pub handwriting_ai_kind: String,
    pub handwriting_ai_reason: String,
    pub local_model_for_handwriting: bool,
}

/// The contract's `TestResult`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TestResult {
    pub ok: bool,
    pub lines: Vec<String>,
}

/// What Ollama on this computer answered.
pub enum LocalModels {
    NotRunning,
    Running(Vec<String>),
}

/// Reads an environment variable.
type Environment = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The AI setup of one server.
pub struct AiSetup {
    file: PathBuf,
    keys: std::sync::Arc<dyn KeyStore>,
    web: Box<dyn Web>,
    cloud_allowed: bool,
    environment: Environment,
    /// Held while the choices are read, changed and written back.
    changing: Mutex<()>,
}

impl AiSetup {
    /// The setup kept in `home`.
    pub fn new(
        home: &std::path::Path,
        keys: std::sync::Arc<dyn KeyStore>,
        web: Box<dyn Web>,
        environment: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        let cloud_allowed = !environment(ALLOW_CLOUD_ENV).is_some_and(|value| {
            ["0", "false", "no", "off"].contains(&value.trim().to_lowercase().as_str())
        });
        Self {
            file: home.join(SETTINGS_FILE),
            keys,
            web,
            cloud_allowed,
            environment: Box::new(environment),
            changing: Mutex::new(()),
        }
    }

    fn choices(&self) -> Result<Choices, AiError> {
        let broken = |why: String| {
            AiError::Refused(format!(
                "The AI setup in {} could not be read: {why}. Fix or delete that file.",
                self.file.display()
            ))
        };
        let text = match std::fs::read(&self.file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Choices::default()),
            Err(e) => return Err(broken(e.to_string())),
        };
        let choices: Choices = serde_json::from_slice(&text).map_err(|e| broken(e.to_string()))?;
        if choices.version > FILE_VERSION {
            return Err(broken("a newer GraderCraft wrote it".into()));
        }
        Ok(choices)
    }

    fn change(
        &self,
        change: impl FnOnce(&mut Choices) -> Result<(), AiError>,
    ) -> Result<(), AiError> {
        let _changing = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let mut choices = self.choices()?;
        change(&mut choices)?;
        choices.version = FILE_VERSION;
        write_private(&self.file, &choices)
            .map_err(|e| AiError::Refused(format!("The AI setup could not be saved: {e}")))
    }

    /// A key is filed under the service and the host it is sent to, so a
    /// changed address does not inherit it.
    fn account(service: &Service) -> String {
        format!("{}|{}", service.name, service.hostname())
    }

    /// The key and where it is from. A store that cannot be read is "no key".
    fn key(&self, service: &Service) -> Option<(String, &'static str)> {
        if service.key_env.is_empty() {
            return None;
        }
        if let Some(key) = (self.environment)(service.key_env)
            .map(|key| key.trim().to_string())
            .filter(|key| !key.is_empty())
        {
            return Some((key, "environment"));
        }
        let kept = self.keys.get(&Self::account(service)).ok()??;
        Some((kept, "keystore"))
    }

    /// What stops a provider from being used now.
    fn problems(&self, choices: &Choices, service: &Service, has_key: bool) -> Vec<String> {
        if !service.cloud() {
            return Vec::new();
        }
        if !self.cloud_allowed {
            return vec![format!(
                "{ALLOW_CLOUD_ENV} is off on this computer, so cloud AI services cannot be used."
            )];
        }
        let mut found = Vec::new();
        if !has_key {
            found.push(format!("{} has no key yet. Add one below.", service.label));
        }
        if !choices.consented(service) {
            found.push(format!(
                "You have not agreed to send student work to {}.",
                service.hostname()
            ));
        }
        found
    }

    /// Everything the Setup page shows about the AI. Asks Ollama on this
    /// computer what it has; never contacts a cloud service.
    pub fn info(&self, can_configure: bool) -> Result<AiSetupInfo, AiError> {
        let choices = self.choices()?;
        let used = choices.in_use();
        let mut has_key = false;
        let providers = choices
            .providers()
            .map(|service| {
                let key_source = self.key(service).map_or("", |(_, from)| from);
                let in_use = service.name == used.name;
                if in_use {
                    has_key = !key_source.is_empty();
                }
                let status = match (service.cloud(), key_source) {
                    (false, _) => match self.local_models() {
                        LocalModels::NotRunning => "not running".into(),
                        LocalModels::Running(models) if models.is_empty() => {
                            "running, no models installed yet".into()
                        }
                        LocalModels::Running(models) => format!(
                            "{} model{} installed",
                            models.len(),
                            if models.len() == 1 { "" } else { "s" }
                        ),
                    },
                    (true, "keystore") => "key saved".into(),
                    (true, "environment") => format!("key set in {}", service.key_env),
                    (true, _) => "no key yet".into(),
                };
                ProviderInfo {
                    name: service.name.into(),
                    label: service.label.into(),
                    summary: service.summary.into(),
                    host: service.host.into(),
                    cloud: service.cloud(),
                    status,
                    in_use,
                    needs_key: !service.key_env.is_empty(),
                    key_source: key_source.into(),
                    removable: service.cloud(),
                    credential_command: false,
                    consent: self.consent_needed(&choices, service),
                }
            })
            .collect();
        let problems = self.problems(&choices, used, has_key);
        let consented = used.cloud() && choices.consented(used);
        let (handwriting_ai, kind, reason) = handwriting(&choices, used, problems.is_empty());
        let store = self.keys.unavailable();
        Ok(AiSetupInfo {
            provider: used.name.into(),
            label: used.label.into(),
            cloud: used.cloud(),
            host: used.host.into(),
            consent: self.consent_needed(&choices, used),
            consent_given: consented,
            cloud_allowed: self.cloud_allowed,
            statement: statement(used, consented),
            problems,
            providers,
            services: SERVICES
                .iter()
                .map(|service| ServiceChoice {
                    name: service.name.into(),
                    label: service.label.into(),
                    summary: service.summary.into(),
                    setup_hint: String::new(),
                    host: service.host.into(),
                    key_url: service.key_url.into(),
                    needs_key: true,
                    installed: choices.services.iter().any(|name| name == service.name),
                    unavailable: if self.cloud_allowed {
                        String::new()
                    } else {
                        format!(
                            "Cloud AI services are turned off on this computer ({ALLOW_CLOUD_ENV})."
                        )
                    },
                })
                .collect(),
            keystore_available: store.is_none(),
            keystore_name: self.keys.name().into(),
            keystore_reason: store.unwrap_or_default(),
            can_configure,
            handwriting_ai,
            handwriting_ai_kind: kind.into(),
            handwriting_ai_reason: reason.into(),
            local_model_for_handwriting: choices.local_model_for_handwriting,
        })
    }

    fn consent_needed(&self, choices: &Choices, service: &Service) -> Option<ConsentInfo> {
        (service.cloud() && self.cloud_allowed && !choices.consented(service))
            .then(|| consent_text(service))
    }

    /// Use a provider. A cloud service needs `accepted`: the person read
    /// what is sent there and agreed.
    pub fn choose(&self, name: &str, accepted: bool) -> Result<(), AiError> {
        self.change(|choices| {
            let service = choices.provider(name)?;
            if service.cloud() && !self.cloud_allowed {
                return Err(AiError::Refused(
                    self.problems(choices, service, true).join(" "),
                ));
            }
            if service.cloud() && !choices.consented(service) {
                if !accepted {
                    return Err(AiError::Refused(
                        "Read and accept what is sent to this service first.".into(),
                    ));
                }
                choices.consents.retain(|c| c.provider != service.name);
                choices.consents.push(Consent {
                    provider: service.name.into(),
                    fingerprint: fingerprint(service),
                    version: CONSENT_VERSION,
                    granted_at: utc_now_iso(),
                });
            }
            choices.provider = service.name.into();
            Ok(())
        })
    }

    /// Whether the teacher accepts a local model, weaker for handwriting.
    pub fn choose_handwriting(&self, local_model: bool) -> Result<(), AiError> {
        self.change(|choices| {
            choices.local_model_for_handwriting = local_model;
            Ok(())
        })
    }

    /// Take back the consent for the service in use. It stays chosen, and
    /// nothing is sent until the teacher agrees again.
    pub fn withdraw_consent(&self) -> Result<(), AiError> {
        self.change(|choices| {
            let used = choices.in_use().name;
            choices.consents.retain(|c| c.provider != used);
            Ok(())
        })
    }

    /// Add a service, keep its key (if one is given) and test it.
    pub fn add(&self, name: &str, key: &str) -> Result<TestResult, AiError> {
        let service = SERVICES.iter().find(|s| s.name == name).ok_or_else(|| {
            AiError::NotFound(format!("There is no service called \"{name}\" to add."))
        })?;
        if !self.cloud_allowed {
            return Err(AiError::Refused(format!(
                "Cloud AI services are turned off on this computer ({ALLOW_CLOUD_ENV})."
            )));
        }
        // The key first: a service without one is of no use in the list.
        let key = key.trim();
        if !key.is_empty() {
            let label = format!("GraderCraft: {} API key", service.label);
            self.keys
                .set(&Self::account(service), &label, key)
                .map_err(|e| AiError::Refused(format!("The key was not saved: {e}")))?;
        } else if self.key(service).is_none() {
            return Err(AiError::Refused(format!(
                "Paste a key for {} first.",
                service.label
            )));
        }
        self.change(|choices| {
            if !choices.services.iter().any(|s| s == service.name) {
                choices.services.push(service.name.into());
            }
            Ok(())
        })?;
        Ok(self.probe(service))
    }

    /// Test a provider with a short prompt that holds no student data. A
    /// cloud one needs `confirmed`.
    pub fn test(&self, name: &str, confirmed: bool) -> Result<TestResult, AiError> {
        let service = self.choices()?.provider(name)?;
        if service.cloud() {
            if !self.cloud_allowed {
                return Err(AiError::Refused(format!(
                    "Cloud AI services are turned off on this computer ({ALLOW_CLOUD_ENV})."
                )));
            }
            if !confirmed {
                return Err(AiError::Refused(format!(
                    "Testing sends one short prompt, with no student data in it, to {}. Confirm to send it.",
                    service.host
                )));
            }
        }
        Ok(self.probe(service))
    }

    /// Delete a service's key from the password store.
    pub fn forget_key(&self, name: &str) -> Result<(), AiError> {
        let service = self.choices()?.provider(name)?;
        self.keys
            .remove(&Self::account(service))
            .map_err(|e| AiError::Refused(format!("The key was not removed: {e}")))
    }

    /// Take a service off this computer: its key, its consent and, when it
    /// is in use, the choice (back to the local model).
    pub fn remove(&self, name: &str) -> Result<(), AiError> {
        let service = self.choices()?.provider(name)?;
        if !service.cloud() {
            return Err(AiError::Refused(format!(
                "{} is built in and cannot be removed.",
                service.label
            )));
        }
        self.forget_key(name)?;
        self.change(|choices| {
            choices.services.retain(|s| s != service.name);
            choices.consents.retain(|c| c.provider != service.name);
            if choices.provider == service.name {
                choices.provider = LOCAL.name.into();
            }
            Ok(())
        })
    }

    /// The models Ollama has on this computer. It answers at once or is not
    /// there, so it is not waited for.
    pub fn local_models(&self) -> LocalModels {
        let asked = Asked {
            url: format!("{}/api/tags", LOCAL.host),
            headers: Vec::new(),
            body: None,
            limit: Duration::from_secs(2),
        };
        let Ok(reply) = self.web.ask(asked) else {
            return LocalModels::NotRunning;
        };
        let Some(models) = reply.body["models"]
            .as_array()
            .filter(|_| reply.status == 200)
        else {
            return LocalModels::NotRunning;
        };
        LocalModels::Running(
            models
                .iter()
                .filter_map(|m| m["name"].as_str().map(str::to_string))
                .collect(),
        )
    }

    fn probe(&self, service: &Service) -> TestResult {
        let failed = |lines: Vec<String>| TestResult { ok: false, lines };
        let key = self.key(service).map(|(key, _)| key);
        if service.cloud() && key.is_none() {
            return failed(vec![format!("{} has no key yet.", service.label)]);
        }
        let key = key.unwrap_or_default();
        let started = Instant::now();
        let reply = match self.web.ask(service.test_request(&key)) {
            Ok(reply) => reply,
            Err(e) => return failed(services::unreachable(service, &redacted(&e.0, &key))),
        };
        if reply.status == 200 && service.answered(&reply.body) {
            return TestResult {
                ok: true,
                lines: vec![
                    format!("{} is reachable and answering.", service.label),
                    format!(
                        "{} answered in {:.1} s.",
                        service.model,
                        started.elapsed().as_secs_f64()
                    ),
                ],
            };
        }
        let said = redacted(&services::message(&reply), &key);
        failed(services::explain(service, reply.status, &said))
    }

    /// The checks of the Setup page that are about the AI: what is in use,
    /// and nothing about what the teacher does not use.
    pub fn checks(&self) -> Vec<HealthCheck> {
        let choices = match self.choices() {
            Ok(choices) => choices,
            Err(e) => {
                return vec![HealthCheck {
                    name: "AI setup".into(),
                    status: Status::Broken,
                    detail: e.to_string(),
                    impact: "The built-in AI can’t be used or set up.".into(),
                    fix: String::new(),
                }];
            }
        };
        let used = choices.in_use();
        if used.cloud() {
            let problems = self.problems(&choices, used, self.key(used).is_some());
            let ready = problems.is_empty();
            return vec![HealthCheck {
                name: format!("AI service: {}", used.label),
                status: if ready {
                    Status::Ready
                } else {
                    Status::Degraded
                },
                detail: if ready {
                    format!("Set up, with {}.", used.model)
                } else {
                    problems.join(" ")
                },
                impact: "The built-in AI can’t be used until this is done, above on this page."
                    .into(),
                fix: String::new(),
            }];
        }
        // Not chosen for anything: nothing to install or start.
        if !choices.local_model_for_handwriting {
            return Vec::new();
        }
        let models = self.local_models();
        let impact = "The local model can’t be used. Grading yourself does not need it.";
        let (status, detail, fix) = match models {
            LocalModels::NotRunning => (
                Status::Degraded,
                "Not running on this computer.".to_string(),
                "Install Ollama from https://ollama.com/download and open it.".to_string(),
            ),
            LocalModels::Running(models) if !models.iter().any(|m| m == used.model) => (
                Status::Degraded,
                format!(
                    "Running, without the model GraderCraft uses ({}).",
                    used.model
                ),
                format!("ollama pull {}", used.model),
            ),
            LocalModels::Running(_) => (
                Status::Ready,
                format!("Running, with {}.", used.model),
                String::new(),
            ),
        };
        vec![HealthCheck {
            name: "Local AI (Ollama)".into(),
            status,
            detail,
            impact: impact.into(),
            fix,
        }]
    }
}

/// One thing Setup checked (the contract's `HealthCheck`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HealthCheck {
    pub name: String,
    pub status: Status,
    pub detail: String,
    /// What does not work because of it; shown when it is not ready.
    pub impact: String,
    /// What to do about it; empty when there is nothing to run or read.
    pub fix: String,
}

/// From best to worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ready,
    Degraded,
    Broken,
}

/// No key in anything shown.
fn redacted(text: &str, key: &str) -> String {
    if key.is_empty() {
        text.to_string()
    } else {
        text.replace(key, "[key]")
    }
}

/// Whether the built-in AI may read and grade handwriting, its kind, and the
/// one line to show when it may not.
fn handwriting(
    choices: &Choices,
    used: &Service,
    usable: bool,
) -> (bool, &'static str, &'static str) {
    if !usable {
        (
            false,
            "none",
            "Finish the AI setup to read and grade handwriting",
        )
    } else if used.cloud() || choices.local_model_for_handwriting {
        (true, if used.cloud() { "cloud" } else { "local" }, "")
    } else {
        (false, "none", "Set up AI to read and grade handwriting")
    }
}

/// The one sentence that says where AI work goes.
fn statement(service: &Service, consented: bool) -> String {
    if !service.cloud() {
        return "AI runs on this computer; no student work leaves it.".into();
    }
    format!(
        "Student work (answer pictures, handwriting, text read from them, rubrics) is sent to {}, \
         a cloud service{}; names and IDs stay on this computer.",
        service.hostname(),
        if consented {
            ""
        } else {
            ", only after you agree"
        }
    )
}

fn consent_text(service: &Service) -> ConsentInfo {
    let host = service.hostname();
    ConsentInfo {
        title: format!("Send student work to {host}?"),
        paragraphs: vec![
            format!(
                "{} is a cloud service. Using it sends student work from this computer to {host}, \
                 which is run by a third party, not by GraderCraft.",
                service.label
            ),
            "Once sent, GraderCraft cannot recall it or control how long the service keeps it, \
             who can read its logs, or whether it is used for training. Check your institution’s \
             rules before continuing."
                .into(),
            "Student names and student IDs are never sent, under any setting: GraderCraft reads \
             those on this computer, and leaves a field blank for you when it can’t."
                .into(),
            "You will be asked again if where the work is sent changes.".into(),
        ],
        leaves_machine: vec![
            "Pictures of students’ answers, including their handwriting".into(),
            "Text read from those answers".into(),
            "Your rubric and answer-key text, when the AI suggests grades".into(),
        ],
        accept_label: format!("Send student work to {host}"),
    }
}

#[cfg(test)]
mod tests;
