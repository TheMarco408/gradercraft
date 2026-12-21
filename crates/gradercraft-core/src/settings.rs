//! Sign-in settings.
//!
//! Who may sign in is decided by each course's staff list; these settings
//! only say whether sign-in is on, which ways of signing in are offered, and,
//! optionally, which email domains are allowed at all (a school that wants
//! school accounts only).
//!
//! They live in the server home, never in a `.env` file:
//!
//! - `sign-in.json`: the ordinary settings, edited by the owner on the Setup
//!   page.
//! - `secrets.json`: the session key (made on first start) and the OAuth
//!   client secrets, readable only by the account running GraderCraft.
//!
//! `GRADERCRAFT_*` environment variables override both, for scripted setups.
//! Secrets are kept out of `Debug` output so they never reach a log.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The prefix of every setting's environment variable.
pub const PREFIX: &str = "GRADERCRAFT_";

/// The sign-in settings file, in the server home.
pub const SIGN_IN_FILE: &str = "sign-in.json";

/// The secrets file, in the server home.
pub const SECRETS_FILE: &str = "secrets.json";

/// The layout of both files this version writes; a newer one is refused.
pub const FILE_VERSION: u32 = 1;

/// Bytes of randomness in a generated session key.
const SESSION_KEY_BYTES: usize = 32;

/// `sign-in.json`. Sign-in is on unless the file (or
/// `GRADERCRAFT_AUTH_ENABLED`) turns it off, also for a new server home with
/// no file: the person at the server's own computer is the owner either way
///.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignInFile {
    pub version: u32,
    pub enabled: bool,
    /// Lower-case domains; empty means any email address may be invited.
    pub allowed_domains: BTreeSet<String>,
    /// Lower-case emails of the server's admins (instructors on every
    /// course). The person at the server's own computer always is one.
    pub admins: BTreeSet<String>,
    /// Send the session cookie over HTTPS only (behind a TLS proxy).
    pub secure_cookie: bool,
    /// The address graders reach this server at (`https://grading.example`),
    /// put in invite links. Empty: the address the inviting browser is at.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub public_address: String,
    pub google: ProviderFile,
    pub microsoft: ProviderFile,
}

impl Default for SignInFile {
    fn default() -> Self {
        Self {
            version: 0,
            enabled: true,
            allowed_domains: BTreeSet::new(),
            admins: BTreeSet::new(),
            secure_cookie: false,
            public_address: String::new(),
            google: ProviderFile::default(),
            microsoft: ProviderFile::default(),
        }
    }
}

/// A single-sign-on provider's public part.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderFile {
    /// Empty: this provider is not offered.
    pub client_id: String,
    /// Microsoft only: the directory (tenant) id, or `organizations`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tenant: String,
}

/// `secrets.json`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SecretsFile {
    pub version: u32,
    /// Hex; signs session cookies.
    pub session_key: String,
    pub google_client_secret: String,
    pub microsoft_client_secret: String,
}

impl std::fmt::Debug for SecretsFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretsFile")
            .field("version", &self.version)
            .field("session_key", &hidden(&self.session_key))
            .field("google_client_secret", &hidden(&self.google_client_secret))
            .field(
                "microsoft_client_secret",
                &hidden(&self.microsoft_client_secret),
            )
            .finish()
    }
}

fn hidden(secret: &str) -> &'static str {
    if secret.is_empty() { "" } else { "**********" }
}

/// An OAuth client GraderCraft signs in with.
#[derive(Clone, PartialEq, Eq)]
pub struct OAuthClient {
    pub client_id: String,
    pub client_secret: String,
    /// Microsoft only.
    pub tenant: String,
}

impl std::fmt::Debug for OAuthClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthClient")
            .field("client_id", &self.client_id)
            .field("client_secret", &hidden(&self.client_secret))
            .field("tenant", &self.tenant)
            .finish()
    }
}

/// The settings in force: the files with the environment's overrides.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ServerSettings {
    pub auth_enabled: bool,
    /// Lower case; empty means any domain.
    pub allowed_domains: BTreeSet<String>,
    /// Lower-case emails of the server's admins.
    pub admins: BTreeSet<String>,
    pub secure_cookie: bool,
    /// For invite links, without a closing slash.
    pub public_address: Option<String>,
    pub google: Option<OAuthClient>,
    pub microsoft: Option<OAuthClient>,
    /// Signs session cookies. Empty only in settings not loaded from a
    /// server home (sign-in off).
    pub session_key: String,
}

impl std::fmt::Debug for ServerSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerSettings")
            .field("auth_enabled", &self.auth_enabled)
            .field("allowed_domains", &self.allowed_domains)
            .field("admins", &self.admins)
            .field("secure_cookie", &self.secure_cookie)
            .field("public_address", &self.public_address)
            .field("google", &self.google)
            .field("microsoft", &self.microsoft)
            .field("session_key", &hidden(&self.session_key))
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct SettingsError(pub String);

impl ServerSettings {
    /// The settings for the server whose home is `home`, from its files and
    /// this process's environment. Makes the secrets file with a new session
    /// key when there is none.
    pub fn load(home: &Path) -> Result<Self, SettingsError> {
        let file: SignInFile = read_file(&home.join(SIGN_IN_FILE))?.unwrap_or_default();
        let secrets_path = home.join(SECRETS_FILE);
        let mut secrets: SecretsFile = read_file(&secrets_path)?.unwrap_or_default();
        if secrets.session_key.is_empty() {
            secrets.session_key = new_session_key()?;
            secrets.version = FILE_VERSION;
            write_private(&secrets_path, &secrets)?;
        }
        Self::from_parts(&file, &secrets, |name| std::env::var(name).ok())
    }

    /// The settings from the two files, with `lookup` (which gets the full
    /// variable name, `GRADERCRAFT_AUTH_ENABLED`, ...) overriding them.
    pub fn from_parts(
        file: &SignInFile,
        secrets: &SecretsFile,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, SettingsError> {
        let get = |name: &str| lookup(&format!("{PREFIX}{name}")).map(|v| v.trim().to_string());
        if get("GOOGLE_DOMAIN").is_some() {
            return Err(SettingsError(format!(
                "{PREFIX}GOOGLE_DOMAIN was replaced by {PREFIX}ALLOWED_DOMAINS \
                 (a comma-separated list; leave it empty to allow any domain)."
            )));
        }
        let flag = |name: &str, default: bool| -> Result<bool, SettingsError> {
            match get(name).map(|v| v.to_lowercase()).as_deref() {
                None | Some("") => Ok(default),
                Some("1" | "true" | "yes" | "on" | "t" | "y") => Ok(true),
                Some("0" | "false" | "no" | "off" | "f" | "n") => Ok(false),
                Some(_) => Err(SettingsError(format!(
                    "{PREFIX}{name} must be true or false."
                ))),
            }
        };
        let list = |name: &str, default: &BTreeSet<String>| match get(name) {
            None => lowered(default.iter().map(String::as_str)),
            Some(value) => lowered(value.split(',')),
        };
        let text =
            |name: &str, default: &str| get(name).unwrap_or_else(|| default.trim().to_string());
        let client = |prefix: &str, public: &ProviderFile, secret: &str| OAuthClient {
            client_id: text(&format!("{prefix}_CLIENT_ID"), &public.client_id),
            client_secret: text(&format!("{prefix}_CLIENT_SECRET"), secret),
            tenant: text(&format!("{prefix}_TENANT"), &public.tenant),
        };
        if file.version > FILE_VERSION || secrets.version > FILE_VERSION {
            return Err(SettingsError(
                "The sign-in settings were written by a newer version of GraderCraft. Update and try again."
                    .into(),
            ));
        }
        let google = client("GOOGLE", &file.google, &secrets.google_client_secret);
        let microsoft = client(
            "MICROSOFT",
            &file.microsoft,
            &secrets.microsoft_client_secret,
        );
        let settings = Self {
            auth_enabled: flag("AUTH_ENABLED", file.enabled)?,
            allowed_domains: list("ALLOWED_DOMAINS", &file.allowed_domains),
            admins: list("ADMINS", &file.admins),
            secure_cookie: flag("SECURE_COOKIE", file.secure_cookie)?,
            public_address: Some(text("PUBLIC_ADDRESS", &file.public_address))
                .map(|address| address.trim_end_matches('/').to_string())
                .filter(|address| !address.is_empty()),
            google: offered("Google", "GOOGLE", google)?,
            microsoft: offered("Microsoft", "MICROSOFT", microsoft)?,
            session_key: text("SESSION_SECRET", &secrets.session_key),
        };
        settings.validate()?;
        Ok(settings)
    }

    fn validate(&self) -> Result<(), SettingsError> {
        if let Some(bad) = self.allowed_domains.iter().find(|d| !is_domain(d)) {
            return Err(SettingsError(format!(
                "{bad} is not a domain. Write domains like school.edu."
            )));
        }
        let outside: Vec<&str> = self
            .admins
            .iter()
            .filter(|email| !self.allows(email))
            .map(String::as_str)
            .collect();
        if !outside.is_empty() {
            return Err(SettingsError(format!(
                "These admins are not addresses sign-in allows ({}): {}",
                self.domains_text(),
                outside.join(", ")
            )));
        }
        if let Some(address) = &self.public_address
            && !is_web_address(address)
        {
            return Err(SettingsError(format!(
                "{address} is not a web address. Write it like https://grading.school.edu."
            )));
        }
        if self.auth_enabled && self.session_key.len() < 32 {
            return Err(SettingsError(format!(
                "{PREFIX}SESSION_SECRET must be at least 32 characters."
            )));
        }
        Ok(())
    }

    /// Whether `email` (lower case) may sign in or be invited at all: a
    /// plain address, on an allowed domain when any are set. Whether the
    /// person gets into a course is the staff list's decision.
    pub fn allows(&self, email: &str) -> bool {
        let Some((_, domain)) = email.rsplit_once('@') else {
            return false;
        };
        on_domain(email, domain)
            && is_domain(domain)
            && (self.allowed_domains.is_empty() || self.allowed_domains.contains(domain))
    }

    /// The allowed domains for a message: `@a.edu or @b.edu`, or `any domain`.
    pub fn domains_text(&self) -> String {
        if self.allowed_domains.is_empty() {
            return "any domain".to_string();
        }
        self.allowed_domains
            .iter()
            .map(|d| format!("@{d}"))
            .collect::<Vec<_>>()
            .join(" or ")
    }

    /// The person a provider's verified ID token claims name, if sign-in
    /// allows their address.
    pub fn user_from_claims(&self, claims: &serde_json::Value) -> Result<AuthUser, SettingsError> {
        let text = |key: &str| match claims.get(key) {
            Some(serde_json::Value::String(s)) => s.trim().to_string(),
            _ => String::new(),
        };
        let (sub, email) = (text("sub"), text("email").to_lowercase());
        let verified = claims.get("email_verified") == Some(&serde_json::Value::Bool(true));
        if !verified || sub.is_empty() || !self.allows(&email) {
            let which = if self.allowed_domains.is_empty() {
                "a verified email address".to_string()
            } else {
                format!("a verified {} account", self.domains_text())
            };
            return Err(SettingsError(format!("Sign in with {which}.")));
        }
        let name = Some(text("name"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| email.clone());
        Ok(AuthUser {
            id: sub,
            email,
            name,
        })
    }
}

/// A provider is offered when it has a client id; then it needs its secret.
fn offered(
    name: &str,
    prefix: &str,
    client: OAuthClient,
) -> Result<Option<OAuthClient>, SettingsError> {
    match (client.client_id.is_empty(), client.client_secret.is_empty()) {
        (true, true) => Ok(None),
        (false, false) => Ok(Some(client)),
        _ => Err(SettingsError(format!(
            "{name} sign-in needs both its client id and its client secret \
             ({PREFIX}{prefix}_CLIENT_ID and {PREFIX}{prefix}_CLIENT_SECRET)."
        ))),
    }
}

fn lowered<'a>(items: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    items
        .map(|item| item.trim().trim_start_matches('@').to_lowercase())
        .filter(|item| !item.is_empty())
        .collect()
}

/// A lower-case domain name: dot-separated labels of `a-z 0-9 -`, at least
/// two of them, none starting or ending with `-`.
fn is_domain(domain: &str) -> bool {
    let labels: Vec<&str> = domain.split('.').collect();
    domain.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// Whether `email` is a plain address on exactly `domain`: a local part of 1
/// to 64 characters from `a-z 0-9 . _ ' + -`, then `@domain`.
pub fn on_domain(email: &str, domain: &str) -> bool {
    let Some((local, at)) = email.rsplit_once('@') else {
        return false;
    };
    at == domain
        && (1..=64).contains(&local.chars().count())
        && local
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._'+-".contains(c))
}

/// A new random session key, as hex.
fn new_session_key() -> Result<String, SettingsError> {
    let mut bytes = [0u8; SESSION_KEY_BYTES];
    getrandom::fill(&mut bytes)
        .map_err(|e| SettingsError(format!("could not make a session key: {e}")))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn read_file<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, SettingsError> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| SettingsError(format!("{} could not be read: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(SettingsError(format!(
            "{} could not be read: {e}",
            path.display()
        ))),
    }
}

/// Write the sign-in settings file (the Setup page will call this).
pub fn save_sign_in(home: &Path, file: &SignInFile) -> Result<(), SettingsError> {
    let mut file = file.clone();
    file.version = FILE_VERSION;
    write_private(&home.join(SIGN_IN_FILE), &file)
}

/// Write the secrets file.
pub fn save_secrets(home: &Path, secrets: &SecretsFile) -> Result<(), SettingsError> {
    let mut secrets = secrets.clone();
    secrets.version = FILE_VERSION;
    write_private(&home.join(SECRETS_FILE), &secrets)
}

/// Write `value` as JSON to `path` readable only by this account: into a
/// new file beside it first, then renamed over it, so a crash never leaves
/// half a file.
pub(crate) fn write_private<T: Serialize>(path: &Path, value: &T) -> Result<(), SettingsError> {
    let fail =
        |e: std::io::Error| SettingsError(format!("{} could not be saved: {e}", path.display()));
    let folder = path.parent().unwrap_or(Path::new("."));
    create_private_dir(folder).map_err(fail)?;
    let temporary: PathBuf = folder.join(format!(
        ".{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        uuid::Uuid::new_v4().simple()
    ));
    let mut text = serde_json::to_vec_pretty(value).map_err(|e| fail(std::io::Error::other(e)))?;
    text.push(b'\n');
    let written = create_private(&temporary)
        .and_then(|mut f| {
            use std::io::Write;
            f.write_all(&text)?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(fail(e));
    }
    Ok(())
}

#[cfg(unix)]
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

/// On Windows, what keeps other accounts out of the server folder is where it
/// is: the user's profile folder (`C:\\Users\\name`), whose access list lets
/// in only that account, administrators and the system, and which new folders
/// inside it inherit. Setting an access list of GraderCraft's own would take
/// a Windows API call through `unsafe` code or a C library, which this
/// project does not use. A server folder chosen outside the profile
/// (`GRADERCRAFT_SERVER_HOME`) gets that place's access list instead.
#[cfg(not(unix))]
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

#[cfg(unix)]
pub(crate) fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
pub(crate) fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    // The file inherits the folder's access list: in the user's profile,
    // other accounts cannot read it (see `create_private_dir`).
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// A signed-in person.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AuthUser {
    pub id: String,
    pub email: String,
    pub name: String,
}

/// `http://` or `https://` with a host and perhaps a port, nothing after.
fn is_web_address(address: &str) -> bool {
    let host = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"));
    host.is_some_and(|host| {
        !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn with_env(
        file: &SignInFile,
        pairs: &[(&str, &str)],
    ) -> Result<ServerSettings, SettingsError> {
        let env: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (format!("{PREFIX}{k}"), v.to_string()))
            .collect();
        let secrets = SecretsFile {
            session_key: KEY.into(),
            ..SecretsFile::default()
        };
        ServerSettings::from_parts(file, &secrets, |name| env.get(name).cloned())
    }

    fn env(pairs: &[(&str, &str)]) -> Result<ServerSettings, SettingsError> {
        with_env(&SignInFile::default(), pairs)
    }

    #[test]
    fn sign_in_is_on_by_default_and_allows_any_domain() {
        let found = env(&[]).unwrap();
        assert!(found.auth_enabled);
        // A file that does not say keeps it on; turning it off is explicit.
        let file: SignInFile = serde_json::from_str(r#"{"version": 1}"#).unwrap();
        assert!(with_env(&file, &[]).unwrap().auth_enabled);
        assert!(!env(&[("AUTH_ENABLED", "false")]).unwrap().auth_enabled);
        assert!(found.allowed_domains.is_empty());
        assert!(found.google.is_none() && found.microsoft.is_none());
        assert!(found.allows("ann@example.com"));
        assert!(found.allows("ann+tag@school.edu"));
        assert!(!found.allows("Ann@example.com"));
        assert!(!found.allows("ann@localhost"));
        assert!(!found.allows("not an email"));
    }

    #[test]
    fn allowed_domains_restrict_addresses_and_admins() {
        let found = env(&[
            ("AUTH_ENABLED", "true"),
            ("ALLOWED_DOMAINS", " EXAMPLE.edu, @student.example.edu ,"),
            ("ADMINS", "Ann@example.edu"),
        ])
        .unwrap();
        assert_eq!(
            found.allowed_domains.iter().collect::<Vec<_>>(),
            ["example.edu", "student.example.edu"]
        );
        assert!(found.allows("bob@student.example.edu"));
        assert!(!found.allows("bob@evil.example.edu"));
        assert!(!found.allows("bob@example.com"));
        assert_eq!(found.domains_text(), "@example.edu or @student.example.edu");
        let error = env(&[
            ("ALLOWED_DOMAINS", "example.edu"),
            ("ADMINS", "ann@example.com"),
        ])
        .unwrap_err();
        assert_eq!(
            error.0,
            "These admins are not addresses sign-in allows (@example.edu): ann@example.com"
        );
        assert!(env(&[("ALLOWED_DOMAINS", "not a domain")]).is_err());
    }

    #[test]
    fn the_environment_overrides_the_file() {
        let file = SignInFile {
            enabled: true,
            allowed_domains: ["school.edu".to_string()].into(),
            admins: ["ann@school.edu".to_string()].into(),
            ..SignInFile::default()
        };
        let found = with_env(&file, &[]).unwrap();
        assert!(found.auth_enabled);
        assert!(found.admins.contains("ann@school.edu"));
        let found = with_env(&file, &[("AUTH_ENABLED", "off"), ("ALLOWED_DOMAINS", "")]).unwrap();
        assert!(!found.auth_enabled);
        assert!(found.allowed_domains.is_empty());
        assert!(with_env(&file, &[("AUTH_ENABLED", "maybe")]).is_err());
    }

    #[test]
    fn the_address_for_invite_links_is_a_plain_web_address() {
        let found = env(&[("PUBLIC_ADDRESS", "https://grading.school.edu:8443/")]).unwrap();
        let address = found.public_address.as_deref();
        assert_eq!(address, Some("https://grading.school.edu:8443"));
        assert_eq!(env(&[]).unwrap().public_address, None);
        for bad in [
            "grading.school.edu",
            "ftp://a.edu",
            "https://",
            "https://a.edu/x",
            "https://boss@a.edu",
            "https://a.edu#x",
        ] {
            assert!(env(&[("PUBLIC_ADDRESS", bad)]).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_old_domain_setting_is_refused_not_ignored() {
        let error = env(&[("GOOGLE_DOMAIN", "example.edu")]).unwrap_err();
        assert!(error.0.contains("GRADERCRAFT_ALLOWED_DOMAINS"), "{error}");
    }

    #[test]
    fn a_provider_needs_its_id_and_secret() {
        let error = env(&[("GOOGLE_CLIENT_ID", "id")]).unwrap_err();
        assert!(error.0.starts_with("Google sign-in needs both"), "{error}");
        let found = env(&[
            ("MICROSOFT_CLIENT_ID", "id"),
            ("MICROSOFT_CLIENT_SECRET", "secret"),
            ("MICROSOFT_TENANT", "organizations"),
        ])
        .unwrap();
        let microsoft = found.microsoft.unwrap();
        assert_eq!(microsoft.tenant, "organizations");
        assert!(found.google.is_none());
    }

    #[test]
    fn a_short_session_secret_is_refused_when_sign_in_is_on() {
        let error = env(&[("AUTH_ENABLED", "1"), ("SESSION_SECRET", "short")]).unwrap_err();
        assert!(error.0.contains("at least 32"));
        assert!(env(&[("SESSION_SECRET", "short")]).is_err());
        assert!(env(&[("AUTH_ENABLED", "0"), ("SESSION_SECRET", "short")]).is_ok());
    }

    #[test]
    fn secrets_never_show_in_debug_output() {
        let found = env(&[
            ("GOOGLE_CLIENT_ID", "id"),
            ("GOOGLE_CLIENT_SECRET", "very-secret"),
        ])
        .unwrap();
        let shown = format!("{found:?}");
        assert!(
            !shown.contains("very-secret") && !shown.contains(KEY),
            "{shown}"
        );
        let secrets = SecretsFile {
            session_key: KEY.into(),
            ..SecretsFile::default()
        };
        assert!(!format!("{secrets:?}").contains(KEY));
    }

    #[test]
    fn loading_makes_a_private_session_key_once_and_keeps_it() {
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("home");
        let first = ServerSettings::load(&dir).unwrap();
        assert_eq!(first.session_key.len(), SESSION_KEY_BYTES * 2);
        assert!(!&dir.join(SIGN_IN_FILE).exists());
        let second = ServerSettings::load(&dir).unwrap();
        assert_eq!(first.session_key, second.session_key);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&dir.join(SECRETS_FILE)), 0o600);
            // A server home made here is private too.
            assert_eq!(mode(&dir), 0o700);
        }
        // No temporary files are left behind.
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from(SECRETS_FILE)]);
    }

    #[test]
    fn saved_settings_load_back_and_newer_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = SignInFile {
            enabled: true,
            allowed_domains: ["school.edu".to_string()].into(),
            google: ProviderFile {
                client_id: "id".into(),
                tenant: String::new(),
            },
            ..SignInFile::default()
        };
        save_sign_in(dir.path(), &file).unwrap();
        save_secrets(
            dir.path(),
            &SecretsFile {
                session_key: KEY.into(),
                google_client_secret: "secret".into(),
                ..SecretsFile::default()
            },
        )
        .unwrap();
        let found = ServerSettings::load(dir.path()).unwrap();
        assert!(found.auth_enabled);
        assert_eq!(found.google.unwrap().client_secret, "secret");
        assert_eq!(found.session_key, KEY);

        std::fs::write(dir.path().join(SIGN_IN_FILE), br#"{"version": 2}"#).unwrap();
        let error = ServerSettings::load(dir.path()).unwrap_err();
        assert!(error.0.contains("newer version"));
        std::fs::write(dir.path().join(SIGN_IN_FILE), b"{not json").unwrap();
        assert!(
            ServerSettings::load(dir.path())
                .unwrap_err()
                .0
                .contains("could not be read")
        );
    }

    #[test]
    fn only_verified_allowed_accounts_sign_in() {
        let any = env(&[]).unwrap();
        let good = json!({"sub": "123", "email": "Ann@Example.com", "email_verified": true, "name": "Ann"});
        assert_eq!(
            any.user_from_claims(&good).unwrap(),
            AuthUser {
                id: "123".into(),
                email: "ann@example.com".into(),
                name: "Ann".into()
            }
        );
        for (key, value) in [("email_verified", json!("true")), ("sub", json!(""))] {
            let mut claims = good.clone();
            claims[key] = value;
            assert_eq!(
                any.user_from_claims(&claims).unwrap_err().0,
                "Sign in with a verified email address.",
                "{key}"
            );
        }
        let school = env(&[("ALLOWED_DOMAINS", "school.edu")]).unwrap();
        assert_eq!(
            school.user_from_claims(&good).unwrap_err().0,
            "Sign in with a verified @school.edu account."
        );
        let mut unnamed = json!({"sub": "1", "email": "bo@school.edu", "email_verified": true});
        assert_eq!(
            school.user_from_claims(&unnamed).unwrap().name,
            "bo@school.edu"
        );
        unnamed["email"] = json!("bo@sub.school.edu");
        assert!(school.user_from_claims(&unnamed).is_err());
    }

    #[test]
    fn domain_names_and_addresses() {
        assert!(on_domain("ann.o'neil-2@example.edu", "example.edu"));
        for email in [
            "Ann@example.edu",
            "ann@evil.example.edu",
            "@example.edu",
            "a b@example.edu",
        ] {
            assert!(!on_domain(email, "example.edu"), "{email}");
        }
        for good in ["example.edu", "student.example.edu", "a-b.co"] {
            assert!(is_domain(good), "{good}");
        }
        for bad in [
            "localhost",
            "-a.edu",
            "a..edu",
            "Example.edu",
            "a b.edu",
            "",
        ] {
            assert!(!is_domain(bad), "{bad}");
        }
    }
}
