//! Secrets in the system's own password store: an AI service's key, the
//! passphrase of a course copy. GraderCraft never writes one to a file.
//!
//! - macOS: the login Keychain, through `/usr/bin/security`.
//! - Linux: the Secret Service (GNOME Keyring, KWallet), through
//!   `secret-tool`.
//! - Windows: not supported yet; a key can be set as an environment variable.
//!
//! The secret reaches the tool on its standard input, never as an argument:
//! other accounts can read a running program's arguments.

use crate::tool::{self, Answer};
use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

const SERVICE: &str = "GraderCraft";
/// A locked keychain asks for a password in a window, which someone may have
/// to find first.
const LIMIT: Duration = Duration::from_secs(60);

/// A secret could not be kept, read or removed. The message never holds it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct KeyStoreError(pub String);

pub trait KeyStore: Send + Sync {
    /// What to call it, for example "the macOS Keychain".
    fn name(&self) -> &'static str;
    /// Why it cannot be used here, and what to do; `None` when it can.
    fn unavailable(&self) -> Option<String>;
    fn get(&self, account: &str) -> Result<Option<String>, KeyStoreError>;
    /// Keep `secret`, replacing an earlier one for `account`.
    fn set(&self, account: &str, label: &str, secret: &str) -> Result<(), KeyStoreError>;
    /// Forget it; nothing to forget is not an error.
    fn remove(&self, account: &str) -> Result<(), KeyStoreError>;
}

/// This computer's password store.
pub fn system() -> Box<dyn KeyStore> {
    if cfg!(target_os = "macos") {
        Box::new(MacKeychain::default())
    } else if cfg!(target_os = "linux") {
        Box::new(SecretService)
    } else {
        Box::new(Unsupported)
    }
}

/// A one-line secret of plain characters: what every store keeps unchanged.
fn check(secret: &str) -> Result<(), KeyStoreError> {
    if secret.is_empty() || secret != secret.trim() || secret.contains(char::is_control) {
        return Err(KeyStoreError(
            "it starts or ends with a space, or holds a character that cannot be kept.".into(),
        ));
    }
    Ok(())
}

fn run(program: &str, args: &[&str], input: Option<&str>) -> Result<Answer, KeyStoreError> {
    let mut command = Command::new(program);
    command.args(args);
    match tool::run(command, input, LIMIT) {
        Ok(Some(answer)) => Ok(answer),
        Ok(None) => Err(KeyStoreError(format!(
            "{program} did not answer. It may be waiting for a password window behind this one."
        ))),
        Err(e) => Err(KeyStoreError(format!("{program} could not start: {e}"))),
    }
}

/// The first line of what went wrong.
fn reason(program: &str, answer: &Answer) -> KeyStoreError {
    let said = answer.stderr.lines().map(str::trim).find(|l| !l.is_empty());
    KeyStoreError(match said {
        Some(line) => line.chars().take(200).collect(),
        None => format!("{program} failed."),
    })
}

const SECURITY: &str = "/usr/bin/security";
/// How `security` ends when there is no such entry.
const NOT_FOUND: Option<i32> = Some(44);

#[derive(Default)]
struct MacKeychain {
    /// Another keychain file than the person's own, for tests.
    file: Option<String>,
}

impl MacKeychain {
    fn ask(&self, verb: &str, account: &str, more: &[&str]) -> Result<Answer, KeyStoreError> {
        let mut args = vec![verb, "-s", SERVICE, "-a", account];
        args.extend(more);
        args.extend(self.file.as_deref());
        run(SECURITY, &args, None)
    }
}

/// `text` as one word of a `security -i` command line.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

impl KeyStore for MacKeychain {
    fn name(&self) -> &'static str {
        "the macOS Keychain"
    }

    fn unavailable(&self) -> Option<String> {
        (!std::path::Path::new(SECURITY).exists())
            .then(|| format!("{SECURITY} is missing, so the Keychain cannot be reached."))
    }

    fn get(&self, account: &str) -> Result<Option<String>, KeyStoreError> {
        // `-g` prints the secret on standard error, quoted, with its bytes in
        // hexadecimal first when it is not plain ASCII; `-w` would print such
        // a secret as bare hexadecimal, which a real one could also be.
        let answer = self.ask("find-generic-password", account, &["-g"])?;
        if answer.code == NOT_FOUND {
            return Ok(None);
        }
        if !answer.ok {
            return Err(reason("security", &answer));
        }
        let secret = answer
            .stderr
            .lines()
            .find_map(|line| line.strip_prefix("password: "))
            .and_then(printed_secret);
        Ok(secret)
    }

    fn set(&self, account: &str, label: &str, secret: &str) -> Result<(), KeyStoreError> {
        check(secret)?;
        let mut line = format!(
            "add-generic-password -U -s {} -a {} -l {} -w {}",
            quoted(SERVICE),
            quoted(account),
            quoted(label),
            quoted(secret)
        );
        if let Some(file) = &self.file {
            line.push(' ');
            line.push_str(&quoted(file));
        }
        line.push('\n');
        let answer = run(SECURITY, &["-i"], Some(&line))?;
        // It ends well even when the command failed: only reading the secret
        // back proves it was kept.
        if self.get(account)?.as_deref() == Some(secret) {
            return Ok(());
        }
        // What it printed may repeat the command, secret included.
        let said = reason("security", &answer).0;
        Err(KeyStoreError(if said.contains(secret) {
            "the Keychain did not keep it.".into()
        } else {
            said
        }))
    }

    fn remove(&self, account: &str) -> Result<(), KeyStoreError> {
        let answer = self.ask("delete-generic-password", account, &[])?;
        if answer.ok || answer.code == NOT_FOUND {
            Ok(())
        } else {
            Err(reason("security", &answer))
        }
    }
}

/// The secret in `"text"` or `0x68C3A9  "h\303\251"`.
fn printed_secret(text: &str) -> Option<String> {
    if let Some(hex) = text.strip_prefix("0x") {
        let hex = hex.split_whitespace().next()?;
        let bytes: Option<Vec<u8>> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
            .collect();
        return String::from_utf8(bytes?).ok();
    }
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.is_empty()).then(|| inner.to_string())
}

struct SecretService;

impl SecretService {
    fn ask(
        verb: &str,
        more: &[&str],
        account: &str,
        input: Option<&str>,
    ) -> Result<Answer, KeyStoreError> {
        let mut args = vec![verb];
        args.extend(more);
        args.extend(["service", "gradercraft", "account", account]);
        run("secret-tool", &args, input)
    }
}

impl KeyStore for SecretService {
    fn name(&self) -> &'static str {
        "the system keyring"
    }

    fn unavailable(&self) -> Option<String> {
        let found = std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|folder| folder.join("secret-tool").is_file())
        });
        if !found {
            return Some(
                "The secret-tool program is not installed. Install it with `sudo apt install \
                 libsecret-tools` (Debian, Ubuntu), `sudo dnf install libsecret` (Fedora) or \
                 `sudo pacman -S libsecret` (Arch), then try again."
                    .into(),
            );
        }
        std::env::var_os("DBUS_SESSION_BUS_ADDRESS")
            .is_none()
            .then(|| {
                "No desktop keyring is running, so there is nowhere safe to keep a key.".into()
            })
    }

    fn get(&self, account: &str) -> Result<Option<String>, KeyStoreError> {
        let answer = Self::ask("lookup", &[], account, None)?;
        if answer.ok {
            let secret = answer.stdout.trim_end_matches(['\r', '\n']);
            return Ok((!secret.is_empty()).then(|| secret.to_string()));
        }
        // It fails the same way for "nothing found", but then says nothing.
        if answer.stderr.trim().is_empty() {
            Ok(None)
        } else {
            Err(reason("secret-tool", &answer))
        }
    }

    fn set(&self, account: &str, label: &str, secret: &str) -> Result<(), KeyStoreError> {
        check(secret)?;
        let label = format!("--label={label}");
        let answer = Self::ask("store", &[&label], account, Some(secret))?;
        if !answer.ok {
            return Err(reason("secret-tool", &answer));
        }
        if self.get(account)?.as_deref() != Some(secret) {
            return Err(KeyStoreError("the keyring did not keep it.".into()));
        }
        Ok(())
    }

    fn remove(&self, account: &str) -> Result<(), KeyStoreError> {
        if self.get(account)?.is_none() {
            return Ok(());
        }
        let answer = Self::ask("clear", &[], account, None)?;
        if answer.ok {
            Ok(())
        } else {
            Err(reason("secret-tool", &answer))
        }
    }
}

struct Unsupported;

const UNSUPPORTED: &str = "Keeping a key in this system's password store is not supported yet. \
                           Set the key as an environment variable instead.";

impl KeyStore for Unsupported {
    fn name(&self) -> &'static str {
        "the system's password store"
    }

    fn unavailable(&self) -> Option<String> {
        Some(UNSUPPORTED.into())
    }

    fn get(&self, _: &str) -> Result<Option<String>, KeyStoreError> {
        Ok(None)
    }

    fn set(&self, _: &str, _: &str, _: &str) -> Result<(), KeyStoreError> {
        Err(KeyStoreError(UNSUPPORTED.into()))
    }

    fn remove(&self, _: &str) -> Result<(), KeyStoreError> {
        Ok(())
    }
}

/// Keeps secrets only as long as the program runs, so tests never touch the
/// person's own password store.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl KeyStore for MemoryStore {
    fn name(&self) -> &'static str {
        "this program's memory"
    }

    fn unavailable(&self) -> Option<String> {
        None
    }

    fn get(&self, account: &str) -> Result<Option<String>, KeyStoreError> {
        let kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        Ok(kept.get(account).cloned())
    }

    fn set(&self, account: &str, _: &str, secret: &str) -> Result<(), KeyStoreError> {
        check(secret)?;
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        kept.insert(account.into(), secret.into());
        Ok(())
    }

    fn remove(&self, account: &str) -> Result<(), KeyStoreError> {
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        kept.remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printed_secrets_are_read_back() {
        assert_eq!(printed_secret("\"sk-a\"b\\c\"").unwrap(), "sk-a\"b\\c");
        assert_eq!(printed_secret("0x68C3A9  \"h\\303\\251\"").unwrap(), "hé");
        assert_eq!(printed_secret("\"0x41\"").unwrap(), "0x41");
        assert_eq!(printed_secret(""), None);
    }

    #[test]
    fn a_secret_a_store_would_change_is_refused() {
        for secret in ["", " a", "a ", "a\nb"] {
            assert!(check(secret).is_err(), "{secret:?}");
        }
        assert!(check("correct horse é \"\\").is_ok());
    }

    /// Run by hand (`-- --ignored`): it makes a keychain file of its own and
    /// deletes it, and never touches the login Keychain.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "uses the macOS security program"]
    fn a_keychain_keeps_replaces_and_forgets() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.keychain-db");
        let file = file.to_str().unwrap().to_string();
        assert!(
            run(SECURITY, &["create-keychain", "-p", "x", &file], None)
                .unwrap()
                .ok
        );
        let store = MacKeychain {
            file: Some(file.clone()),
        };
        let result = std::panic::catch_unwind(|| {
            assert_eq!(store.get("a|b").unwrap(), None);
            for secret in [
                "sk-1234",
                "a \"quoted\" \\ one",
                "passphrase é 你",
                "deadbeef",
                "0x41",
            ] {
                store.set("a|b", "GraderCraft test", secret).unwrap();
                assert_eq!(store.get("a|b").unwrap().as_deref(), Some(secret));
            }
            store.remove("a|b").unwrap();
            store.remove("a|b").unwrap();
            assert_eq!(store.get("a|b").unwrap(), None);
        });
        run(SECURITY, &["delete-keychain", &file], None).unwrap();
        result.unwrap();
    }
}
