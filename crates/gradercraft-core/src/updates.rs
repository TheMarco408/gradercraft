//! Whether a newer GraderCraft has been published, for the This computer
//! page. It only finds out and says where the installer is: installing is the
//! person's, or `update_install`'s in the desktop app.
//!
//! The question goes to GitHub, where the installers are published, and
//! carries nothing about the person, their courses or this version.

use crate::ai_setup::{Asked, Web};
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Where GraderCraft is published, from the workspace's `Cargo.toml`.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// How long an answer is remembered, so that automatic checks ask at most
/// once a day while the program runs.
const REMEMBERED_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// The longest wait for GitHub, so an offline computer is told soon.
const LIMIT: Duration = Duration::from_secs(10);

/// The contract's `UpdateCheck`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest_version: String,
    /// Whether the published version is newer than the running one.
    pub newer: bool,
    /// This system's installer; none when the release has none for it.
    pub download_url: Option<String>,
    /// The release's page, which says what changed.
    pub release_url: String,
}

/// Why the check could not be made, in words for the person.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("Could not reach GitHub. Check your internet connection and try again.")]
    Unreachable,
    #[error("GitHub is not answering checks right now. Try again in an hour.")]
    Busy,
    #[error(
        "GitHub's answer could not be read. Look for a new version on GraderCraft's GitHub page."
    )]
    Unreadable,
}

/// Checks for updates, and remembers the last answer while the program runs.
pub struct Updates {
    web: Box<dyn Web>,
    last: Mutex<Option<(Instant, UpdateCheck)>>,
}

impl Updates {
    pub fn new(web: Box<dyn Web>) -> Self {
        Self {
            web,
            last: Mutex::new(None),
        }
    }

    /// The last answer, if there is one from the past day. Asks nothing.
    pub fn remembered(&self) -> Option<UpdateCheck> {
        let last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        last.as_ref()
            .filter(|(when, _)| when.elapsed() < REMEMBERED_FOR)
            .map(|(_, found)| found.clone())
    }

    /// Ask GitHub now. It waits for the network: call it off the async
    /// threads. A failed check keeps the earlier answer.
    pub fn check(&self) -> Result<UpdateCheck, UpdateError> {
        let reply = self
            .web
            .ask(Asked {
                // GitHub's "latest" leaves out drafts and test releases.
                url: format!(
                    "{}/releases/latest",
                    REPOSITORY.replacen("https://github.com/", "https://api.github.com/repos/", 1)
                ),
                headers: vec![("accept", "application/vnd.github+json".into())],
                body: None,
                limit: LIMIT,
            })
            .map_err(|_| UpdateError::Unreachable)?;
        let found = match reply.status {
            200 => read_release(&reply.body, crate::VERSION, std::env::consts::OS)
                .ok_or(UpdateError::Unreadable)?,
            // GitHub allows each network a limited number of checks an hour.
            403 | 429 => return Err(UpdateError::Busy),
            _ => return Err(UpdateError::Unreadable),
        };
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((Instant::now(), found.clone()));
        Ok(found)
    }
}

/// The three numbers of a version such as `v0.2.0` or `0.2.0`; none for
/// anything else.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let parts: Result<Vec<u64>, _> = version
        .strip_prefix('v')
        .unwrap_or(version)
        .split('.')
        .map(str::parse)
        .collect();
    parts.ok()?.try_into().ok()
}

/// What GitHub's description of a release means for a program of version
/// `current` on the system `os`.
fn read_release(release: &Value, current: &str, os: &str) -> Option<UpdateCheck> {
    let latest = numbers(release["tag_name"].as_str()?)?;
    let [major, minor, patch] = latest;
    let latest_version = format!("{major}.{minor}.{patch}");
    // The names the installers workflow publishes.
    let installer = match os {
        "macos" => Some("GraderCraft-Mac.dmg"),
        "windows" => Some("GraderCraft-Windows-Setup.exe"),
        _ => None,
    };
    let published = |name: &&str| {
        release["assets"]
            .as_array()
            .is_some_and(|assets| assets.iter().any(|asset| asset["name"] == **name))
    };
    Some(UpdateCheck {
        newer: latest > numbers(current)?,
        current_version: current.into(),
        // The links are built here, never copied from the answer, so they
        // can only lead to GraderCraft's own releases.
        download_url: installer
            .filter(published)
            .map(|name| format!("{REPOSITORY}/releases/download/v{latest_version}/{name}")),
        release_url: format!("{REPOSITORY}/releases/tag/v{latest_version}"),
        latest_version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_setup::{Reply, WebError};
    use serde_json::json;

    /// Answers in turn with these statuses and bodies; none means offline.
    struct Answers(Mutex<Vec<Option<(u16, Value)>>>);

    impl Web for Answers {
        fn ask(&self, asked: Asked) -> Result<Reply, WebError> {
            assert_eq!(
                asked.url,
                "https://api.github.com/repos/TheMarco408/gradercraft/releases/latest"
            );
            assert!(asked.body.is_none());
            match self.0.lock().unwrap().remove(0) {
                Some((status, body)) => Ok(Reply { status, body }),
                None => Err(WebError("offline".into())),
            }
        }
    }

    fn release(tag: &str) -> Value {
        json!({
            "tag_name": tag,
            "html_url": "https://example.com/elsewhere",
            "assets": [
                {"name": "GraderCraft-Mac.dmg", "browser_download_url": "https://example.com/bad"},
                {"name": "GraderCraft-Windows-Setup.exe"},
            ],
        })
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let newer = |tag, current| read_release(&release(tag), current, "macos").unwrap().newer;
        assert!(newer("v0.10.0", "0.9.0"));
        assert!(newer("v1.0.0", "0.99.99"));
        assert!(!newer("v0.2.0", "0.2.0"));
        // A build made ahead of its release.
        assert!(!newer("v0.2.0", "0.3.0"));
        for odd in ["latest", "v1.0", "v1.0.0-beta", "v1.0.0/../x", ""] {
            assert!(
                read_release(&release(odd), "0.2.0", "macos").is_none(),
                "{odd}"
            );
        }
    }

    #[test]
    fn links_lead_to_this_systems_installer_on_our_own_page() {
        let url = |release: &Value, os| read_release(release, "0.2.0", os).unwrap().download_url;
        let base = "https://github.com/TheMarco408/gradercraft/releases/download/v0.3.0";
        let published = release("v0.3.0");
        assert_eq!(
            url(&published, "macos").unwrap(),
            format!("{base}/GraderCraft-Mac.dmg")
        );
        assert_eq!(
            url(&published, "windows").unwrap(),
            format!("{base}/GraderCraft-Windows-Setup.exe")
        );
        assert_eq!(url(&published, "linux"), None);
        // Published before its installers were added.
        assert_eq!(url(&json!({"tag_name": "v0.3.0"}), "macos"), None);
    }

    #[test]
    fn an_answer_is_remembered_and_a_failed_check_keeps_it() {
        let updates = Updates::new(Box::new(Answers(Mutex::new(vec![
            None,
            Some((200, release("v999.0.0"))),
            Some((403, Value::Null)),
            Some((200, Value::Null)),
        ]))));
        assert!(matches!(updates.check(), Err(UpdateError::Unreachable)));
        assert_eq!(updates.remembered(), None);
        let found = updates.check().unwrap();
        assert!(found.newer);
        assert!(matches!(updates.check(), Err(UpdateError::Busy)));
        assert!(matches!(updates.check(), Err(UpdateError::Unreadable)));
        assert_eq!(updates.remembered(), Some(found));
    }
}
