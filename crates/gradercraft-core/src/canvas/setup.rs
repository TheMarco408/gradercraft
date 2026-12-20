//! This computer's connection to Canvas. The address is in `canvas.json` in
//! the server folder; the access token is only ever in the system's password
//! store, filed under the Canvas host, so another address never gets it.

use super::client::{CanvasClient, CanvasError, CanvasWeb, canvas_address, host_of};
use crate::key_store::KeyStore;
use crate::settings::write_private;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const SETTINGS_FILE: &str = "canvas.json";
const FILE_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    version: u32,
    base_url: String,
}

/// The contract's `CanvasStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CanvasStatus {
    /// Empty until Canvas was connected once.
    pub base_url: String,
    pub token_saved: bool,
    /// Whether the person asking may change the connection.
    pub can_configure: bool,
}

/// Where Canvas is, and the token for it.
#[derive(Clone)]
pub struct Connection {
    pub address: String,
    token: String,
}

impl Connection {
    pub fn host(&self) -> &str {
        host_of(&self.address)
    }
}

pub struct CanvasSetup {
    file: PathBuf,
    keys: Arc<dyn KeyStore>,
    web: Box<dyn CanvasWeb>,
    /// Held while the address and token change together.
    changing: Mutex<()>,
}

fn account(address: &str) -> String {
    format!("canvas:{}", host_of(address))
}

fn wait(time: Duration) -> bool {
    std::thread::sleep(time);
    true
}

impl CanvasSetup {
    pub fn new(home: &Path, keys: Arc<dyn KeyStore>, web: Box<dyn CanvasWeb>) -> Self {
        Self {
            file: home.join(SETTINGS_FILE),
            keys,
            web,
            changing: Mutex::new(()),
        }
    }

    /// The saved address; empty when there is none that can be used.
    pub fn address(&self) -> String {
        std::fs::read(&self.file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
            .and_then(|saved| canvas_address(&saved.base_url).ok())
            .unwrap_or_default()
    }

    /// The host grades are recorded as sent to.
    pub fn host(&self) -> String {
        host_of(&self.address()).to_string()
    }

    pub fn status(&self, can_configure: bool) -> CanvasStatus {
        let base_url = self.address();
        CanvasStatus {
            token_saved: !base_url.is_empty()
                && matches!(self.keys.get(&account(&base_url)), Ok(Some(_))),
            base_url,
            can_configure,
        }
    }

    /// Check a token with Canvas, then keep it and the address: the name of
    /// the account it belongs to.
    pub fn connect(&self, entered: &str, token: &str) -> Result<String, CanvasError> {
        let address = canvas_address(entered)?;
        let token = token.trim();
        if token.is_empty() || !token.chars().all(|c| c.is_ascii_graphic()) {
            return Err(CanvasError::Invalid(
                "This is not an access token. Copy it from Canvas again.".into(),
            ));
        }
        let name = CanvasClient::new(self.web.as_ref(), &address, token, &wait).account()?;
        let _changing = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let before = self.address();
        self.keys
            .set(&account(&address), "GraderCraft Canvas token", token)
            .map_err(|e| CanvasError::Refused(format!("The token could not be saved: {e}")))?;
        write_private(
            &self.file,
            &Saved {
                version: FILE_VERSION,
                base_url: address.clone(),
            },
        )
        .map_err(|e| CanvasError::Refused(e.to_string()))?;
        // Another address leaves no old token behind. If the password store
        // refuses, the new connection still stands.
        if !before.is_empty() && before != address {
            let _ = self.keys.remove(&account(&before));
        }
        Ok(name)
    }

    /// Forget the token. The address stays, to connect again.
    pub fn disconnect(&self) -> Result<(), CanvasError> {
        let _changing = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let address = self.address();
        if address.is_empty() {
            return Ok(());
        }
        self.keys
            .remove(&account(&address))
            .map_err(|e| CanvasError::Refused(format!("The token could not be removed: {e}")))
    }

    /// The saved connection, or what is missing.
    pub fn connection(&self) -> Result<Connection, CanvasError> {
        let address = self.address();
        if address.is_empty() {
            return Err(CanvasError::Refused(
                "Canvas isn't set up yet: add your school's Canvas address and an access token."
                    .into(),
            ));
        }
        match self.keys.get(&account(&address)) {
            Ok(Some(token)) => Ok(Connection { address, token }),
            Ok(None) => Err(CanvasError::Refused(format!(
                "No Canvas access token is saved for {address}."
            ))),
            Err(e) => Err(CanvasError::Refused(format!(
                "The Canvas access token could not be read: {e}"
            ))),
        }
    }

    /// A client for `connection` that waits with `pause` when Canvas is busy.
    pub fn client<'a>(
        &'a self,
        connection: &Connection,
        pause: &'a (dyn Fn(Duration) -> bool + Sync),
    ) -> CanvasClient<'a> {
        CanvasClient::new(
            self.web.as_ref(),
            &connection.address,
            &connection.token,
            pause,
        )
    }

    /// Ask the saved Canvas something that takes a moment.
    pub fn ask<T>(
        &self,
        question: impl FnOnce(&CanvasClient<'_>) -> Result<T, CanvasError>,
    ) -> Result<T, CanvasError> {
        question(&self.client(&self.connection()?, &wait))
    }
}

#[cfg(test)]
mod tests {
    use super::super::client::CanvasReply;
    use super::super::client::tests::{Scripted, reply};
    use super::*;
    use crate::key_store::MemoryStore;

    #[test]
    fn the_token_is_checked_then_kept_in_the_password_store_only() {
        let home = tempfile::tempdir().unwrap();
        let keys: Arc<dyn KeyStore> = Arc::new(MemoryStore::default());
        let ada = || reply(200, r#"{"name": "Ada"}"#);
        let setup = |replies: Vec<CanvasReply>| {
            CanvasSetup::new(home.path(), keys.clone(), Box::new(Scripted::new(replies)))
        };
        let canvas = setup(vec![reply(401, ""), ada(), ada()]);
        assert!(canvas.connection().is_err());
        assert!(canvas.connect("one.test", "bad").is_err());
        assert_eq!(canvas.status(true).base_url, "");
        assert!(canvas.connect("one.test", "two words").is_err());

        assert_eq!(canvas.connect("one.test", "tok-1").unwrap(), "Ada");
        assert!(canvas.status(true).token_saved);
        let saved = std::fs::read_to_string(home.path().join(SETTINGS_FILE)).unwrap();
        assert!(saved.contains("https://one.test") && !saved.contains("tok-1"));

        // Another school: the first one's token goes.
        canvas.connect("two.test", "tok-2").unwrap();
        assert_eq!(keys.get("canvas:one.test").unwrap(), None);
        // Kept for the next start.
        let again = setup(vec![]);
        assert_eq!(again.connection().unwrap().token, "tok-2");
        again.disconnect().unwrap();
        let status = again.status(false);
        assert_eq!(
            (status.base_url.as_str(), status.token_saved),
            ("https://two.test", false)
        );
    }
}
