use super::*;
use crate::key_store::MemoryStore;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Arc;

type Sent = (String, Vec<(&'static str, String)>, Option<Value>);

/// What was asked, and what to answer: by default nothing is there.
#[derive(Default, Clone)]
struct Fake {
    asked: Arc<Mutex<Vec<Sent>>>,
    replies: Arc<Mutex<VecDeque<(u16, Value)>>>,
}

impl Web for Fake {
    fn ask(&self, asked: Asked) -> Result<Reply, WebError> {
        let mut log = self.asked.lock().unwrap();
        // Looking for Ollama is not what these tests are about.
        if asked.url.ends_with("/api/tags") && self.replies.lock().unwrap().is_empty() {
            return Err(WebError("refused".into()));
        }
        log.push((asked.url, asked.headers.clone(), asked.body));
        match self.replies.lock().unwrap().pop_front() {
            Some((status, body)) => Ok(Reply { status, body }),
            None => Err(WebError(format!("failed with {:?}", asked.headers))),
        }
    }
}

struct Place {
    dir: tempfile::TempDir,
    web: Fake,
    keys: Arc<MemoryStore>,
    setup: AiSetup,
}

fn place(environment: &'static [(&'static str, &'static str)]) -> Place {
    let dir = tempfile::tempdir().unwrap();
    let web = Fake::default();
    let keys = Arc::new(MemoryStore::default());
    let setup = AiSetup::new(
        dir.path(),
        keys.clone(),
        Box::new(web.clone()),
        move |name| {
            environment
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        },
    );
    Place {
        dir,
        web,
        keys,
        setup,
    }
}

impl Place {
    fn answers(&self, status: u16, body: Value) {
        self.web.replies.lock().unwrap().push_back((status, body));
    }

    fn file(&self) -> String {
        std::fs::read_to_string(self.dir.path().join(SETTINGS_FILE)).unwrap_or_default()
    }

    fn add_anthropic(&self) -> TestResult {
        self.answers(200, json!({"content": [{"type": "text", "text": "ready"}]}));
        self.setup.add("anthropic", " sk-secret \n").unwrap()
    }
}

#[test]
fn a_new_computer_uses_the_local_model_and_sends_nothing() {
    let place = place(&[]);
    let info = place.setup.info(true).unwrap();
    assert_eq!((info.provider.as_str(), info.cloud), ("ollama", false));
    assert!(info.problems.is_empty() && info.consent.is_none());
    assert_eq!(info.providers.len(), 1);
    assert_eq!(info.providers[0].status, "not running");
    assert_eq!(info.services.len(), 3);
    assert!(place.web.asked.lock().unwrap().is_empty());
    assert_eq!(place.file(), "");
}

#[test]
fn a_service_is_added_tested_agreed_to_and_removed() {
    let place = place(&[]);
    let result = place.add_anthropic();
    assert!(result.ok, "{result:?}");
    {
        let asked = place.web.asked.lock().unwrap();
        let (url, headers, body) = &asked[0];
        assert_eq!(url, "https://api.anthropic.com/v1/messages");
        assert!(headers.contains(&("x-api-key", "sk-secret".into())));
        assert_eq!(body.as_ref().unwrap()["model"], "claude-haiku-5-5");
    }
    assert!(!place.file().contains("sk-secret"));

    // Added is not chosen, and choosing needs the consent.
    assert_eq!(place.setup.info(true).unwrap().provider, "ollama");
    let refused = place.setup.choose("anthropic", false).unwrap_err();
    assert!(refused.to_string().contains("accept"), "{refused}");
    assert_eq!(place.setup.info(true).unwrap().provider, "ollama");
    place.setup.choose("anthropic", true).unwrap();
    let info = place.setup.info(true).unwrap();
    assert!(info.cloud && info.consent_given && info.problems.is_empty());
    assert!(info.consent.is_none());
    assert_eq!(info.providers[1].key_source, "keystore");

    place.setup.withdraw_consent().unwrap();
    let info = place.setup.info(true).unwrap();
    assert!(!info.consent_given && info.consent.is_some());
    assert_eq!(info.problems.len(), 1);

    place.setup.remove("anthropic").unwrap();
    let info = place.setup.info(true).unwrap();
    assert_eq!(
        (info.provider.as_str(), info.providers.len()),
        ("ollama", 1)
    );
    let account = "anthropic|api.anthropic.com";
    assert_eq!(place.keys.get(account).unwrap(), None);
}

#[test]
fn consent_is_for_the_address_it_was_given_for() {
    let place = place(&[]);
    place.add_anthropic();
    place.setup.choose("anthropic", true).unwrap();
    let file = place.dir.path().join(SETTINGS_FILE);
    let mut saved: Value = serde_json::from_str(&place.file()).unwrap();
    saved["consents"][0]["fingerprint"] = "elsewhere".into();
    std::fs::write(&file, saved.to_string()).unwrap();
    assert!(!place.setup.info(true).unwrap().consent_given);
}

#[test]
fn a_computer_that_forbids_the_cloud_is_never_overruled() {
    let place = place(&[(ALLOW_CLOUD_ENV, "Off"), ("OPENAI_API_KEY", "sk-env")]);
    std::fs::write(
        place.dir.path().join(SETTINGS_FILE),
        json!({"version": 1, "provider": "openai", "services": ["openai"]}).to_string(),
    )
    .unwrap();
    let info = place.setup.info(true).unwrap();
    assert!(!info.cloud_allowed && info.consent.is_none());
    assert_eq!(info.problems.len(), 1);
    for refused in [
        place.setup.choose("openai", true).map(|_| ()),
        place.setup.add("openai", "sk").map(|_| ()),
        place.setup.test("openai", true).map(|_| ()),
    ] {
        assert!(matches!(refused, Err(AiError::Refused(_))));
    }
    assert!(place.web.asked.lock().unwrap().is_empty());
}

#[test]
fn a_cloud_test_is_confirmed_first_and_a_key_is_never_shown() {
    let place = place(&[("OPENAI_API_KEY", "sk-env")]);
    place.answers(
        401,
        json!({"error": {"message": "Incorrect API key provided: sk-env."}}),
    );
    let result = place.setup.add("openai", "").unwrap();
    assert!(!result.ok);
    assert!(result.lines[0].contains("did not accept the key"));
    assert!(result.lines[1].contains("[key]"), "{result:?}");
    assert!(matches!(
        place.setup.test("openai", false),
        Err(AiError::Refused(_))
    ));
    assert_eq!(place.web.asked.lock().unwrap().len(), 1);
    // The network's own error names the headers here.
    let result = place.setup.test("openai", true).unwrap();
    assert!(
        !result.ok && !format!("{result:?}").contains("sk-env"),
        "{result:?}"
    );
    assert_eq!(
        place.setup.info(true).unwrap().providers[1].status,
        "key set in OPENAI_API_KEY"
    );
}

#[test]
fn unknown_names_missing_keys_and_the_local_model_are_refused() {
    let place = place(&[]);
    assert!(matches!(
        place.setup.add("other", "k"),
        Err(AiError::NotFound(_))
    ));
    assert!(matches!(
        place.setup.choose("openai", true),
        Err(AiError::NotFound(_))
    ));
    assert!(matches!(
        place.setup.add("openai", " "),
        Err(AiError::Refused(_))
    ));
    assert!(matches!(
        place.setup.remove("ollama"),
        Err(AiError::Refused(_))
    ));
    assert_eq!(place.setup.info(true).unwrap().providers.len(), 1);
}

#[test]
fn failures_are_explained() {
    let openai = &SERVICES[2];
    let first = |status, said| explain_first(openai, status, said);
    assert!(first(429, "You exceeded your current quota").contains("credit"));
    assert!(first(429, "Slow down").contains("too many"));
    assert!(first(400, "API key not valid. Pass a valid key").contains("accept the key"));
    assert!(first(404, "").contains("gpt-6-luna"));
    assert!(first(503, "").contains("problem of its own"));
    assert!(explain_first(&LOCAL, 404, "").contains("ollama pull"));
    let wrapped = Reply {
        status: 400,
        body: json!([{"error": {"message": "API key\nnot valid"}}]),
    };
    assert_eq!(services::message(&wrapped), "API key not valid");
}

fn explain_first(service: &Service, status: u16, said: &str) -> String {
    services::explain(service, status, said).remove(0)
}

#[test]
fn the_checks_speak_only_of_what_is_used() {
    let place = place(&[]);
    // Ollama is there for something else: no model to download.
    place.answers(200, json!({"models": [{"name": "other:1b"}]}));
    assert!(place.setup.checks().is_empty());
    place.web.replies.lock().unwrap().clear();
    place.setup.choose_handwriting(true).unwrap();
    assert_eq!(place.setup.checks()[0].status, Status::Degraded);
    place.answers(200, json!({"models": [{"name": "other:1b"}]}));
    assert_eq!(place.setup.checks()[0].fix, "ollama pull qwen3.5:9b");
    place.answers(200, json!({"models": [{"name": "qwen3.5:9b"}]}));
    assert_eq!(place.setup.checks()[0].status, Status::Ready);
}

#[test]
fn a_damaged_or_newer_file_is_reported_and_kept() {
    let place = place(&[]);
    let file = place.dir.path().join(SETTINGS_FILE);
    for text in ["{", r#"{"version": 2, "provider": "ollama"}"#] {
        std::fs::write(&file, text).unwrap();
        assert!(place.setup.info(true).is_err());
        assert!(place.setup.choose_handwriting(true).is_err());
        assert_eq!(place.file(), text);
        assert_eq!(place.setup.checks()[0].status, Status::Broken);
    }
}

/// Run by hand (`-- --ignored`): it asks each service without a real key,
/// which proves the addresses, the certificates and the refusals.
#[test]
#[ignore = "uses the network"]
fn each_service_refuses_a_made_up_key() {
    for service in &SERVICES {
        let reply = SystemWeb::default()
            .ask(service.test_request("made-up"))
            .unwrap();
        let said = services::message(&reply);
        let lines = services::explain(service, reply.status, &said);
        assert!(lines[0].contains("did not accept the key"), "{lines:?}");
    }
}
