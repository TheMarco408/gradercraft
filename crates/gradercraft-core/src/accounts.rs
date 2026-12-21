//! Local accounts: invite links, passwords and sessions.
//!
//! An admin invites an email address; GraderCraft makes a one-time link the
//! admin sends to that person, who sets a password with it. After that the
//! person signs in with email and password and gets a session cookie.
//! Whether a signed-in person sees a course is still the course's staff list
//! (or the admin list): an account alone gives access to nothing.
//!
//! Where things are kept, in the server's `registry.sqlite3` (readable only
//! by the account running GraderCraft):
//!
//! - `accounts`: one row per lower-case email, with the Argon2id hash of the
//!   password (a PHC string) and a session *generation*. Every session
//!   cookie names the generation it was made in; setting a new password or
//!   signing out moves the generation on, which ends every session of that
//!   account at once.
//! - `invites`: the SHA-256 of each unused invite token, never the token.
//!   Accepting an invite deletes its row in the same transaction that sets
//!   the password, so a link works once.
//!
//! Sessions are not stored: the cookie carries the email, the generation and
//! the expiry, signed with HMAC-SHA256 under the session key from
//! `secrets.json`.
//!
//! Secrets (tokens, passwords, hashes, cookie values) never appear in an
//! error message or in `Debug` output.

use crate::registry::{Registry, RegistryError};
use crate::settings::ServerSettings;
use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// How long an invite link works.
pub const INVITE_LIFETIME_SECS: u64 = 7 * 24 * 60 * 60;

/// How long a session lasts.
pub const SESSION_LIFETIME_SECS: u64 = 12 * 60 * 60;

/// The shortest password accepted, in characters.
pub const MIN_PASSWORD_CHARS: usize = 10;

/// The longest password accepted, in bytes: hashing is slow on purpose, so
/// the input is bounded.
pub const MAX_PASSWORD_BYTES: usize = 1024;

/// Random bytes in an invite token (256 bits).
const TOKEN_BYTES: usize = 32;

/// The session cookie's name.
pub const SESSION_COOKIE: &str = "gradercraft_session";

/// The longest cookie value read; anything longer is not a session.
const MAX_COOKIE_CHARS: usize = 2048;

/// Separates what a session MAC covers from any other use of the key.
const SESSION_CONTEXT: &[u8] = b"gradercraft-session-v1\n";

const INVITE_INVALID: &str = "This invite link has expired or was already used. Ask for a new one.";

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    /// The request cannot be met as asked: the message says why (an address
    /// sign-in does not allow, a password too short).
    #[error("{0}")]
    Refused(String),
    /// The invite token is unknown, used or expired. Which one is not said.
    #[error("{INVITE_INVALID}")]
    InviteInvalid,
    #[error("could not make a random token: {0}")]
    Random(String),
    #[error("could not hash the password")]
    Hash,
    #[error(transparent)]
    Registry(#[from] RegistryError),
}

impl From<rusqlite::Error> for AccountError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Registry(RegistryError::Database(e))
    }
}

/// An email address as accounts are keyed: trimmed and lower case.
pub fn normalize_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// A new invite. `token` is the secret part of the link: it is shown once
/// and only its hash is kept.
#[derive(Clone, PartialEq, Eq)]
pub struct NewInvite {
    pub email: String,
    pub token: String,
    /// Unix seconds.
    pub expires_at: u64,
}

impl NewInvite {
    /// When the link stops working, as UTC ISO 8601.
    pub fn expires_iso(&self) -> String {
        crate::registry::iso_utc(std::time::Duration::from_secs(self.expires_at))
    }
}

impl std::fmt::Debug for NewInvite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewInvite")
            .field("email", &self.email)
            .field("token", &"**********")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// An account that proved who it is: by password or by accepting an invite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub email: String,
    /// The session generation a new session gets.
    pub generation: i64,
}

/// Whether `password` may be set.
pub fn check_new_password(password: &str) -> Result<(), AccountError> {
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(AccountError::Refused(format!(
            "Use a password of at most {MAX_PASSWORD_BYTES} characters."
        )));
    }
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(AccountError::Refused(format!(
            "Use a password of at least {MIN_PASSWORD_CHARS} characters."
        )));
    }
    Ok(())
}

/// The password hasher: Argon2id, version 19, with the crate's defaults
/// (19 MiB of memory, 2 passes, 1 lane: OWASP's recommended minimum).
fn hasher() -> Argon2<'static> {
    Argon2::default()
}

/// A PHC string for `password` with a new random salt.
fn hash_password(password: &str) -> Result<String, AccountError> {
    hasher()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|_| AccountError::Hash)
}

/// A hash of a random password nobody knows, checked against when there is
/// no account, so an unknown email takes as long as a wrong password.
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    let mut secret = [0u8; TOKEN_BYTES];
    let _ = getrandom::fill(&mut secret);
    hash_password(&hex(&secret)).unwrap_or_default()
});

/// Whether `password` matches the PHC string `hash`. The hash's own
/// parameters are used; the comparison is constant-time (`phc::Output`).
fn password_matches(password: &str, hash: &str) -> bool {
    hasher().verify_password(password.as_bytes(), hash).is_ok()
}

fn sha256_hex(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// An invite token's shape: 64 lower-case hex digits.
fn is_token(token: &str) -> bool {
    token.len() == TOKEN_BYTES * 2
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Registry {
    /// Make a one-time invite for `email`, replacing any earlier invite for
    /// it. `by` is who made it (the owner's account name or an admin's
    /// email), kept for the record. Expired invites are cleared here.
    pub fn create_invite(
        &self,
        settings: &ServerSettings,
        email: &str,
        by: &str,
        now: u64,
    ) -> Result<NewInvite, AccountError> {
        let email = normalize_email(email);
        if !settings.allows(&email) {
            return Err(AccountError::Refused(format!(
                "Enter one email address sign-in allows ({}).",
                settings.domains_text()
            )));
        }
        let mut secret = [0u8; TOKEN_BYTES];
        getrandom::fill(&mut secret).map_err(|e| AccountError::Random(e.to_string()))?;
        let token = hex(&secret);
        let expires_at = now + INVITE_LIFETIME_SECS;
        let mut db = self.connect()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM invites WHERE expires_at <= ?1 OR email = ?2",
            rusqlite::params![now as i64, email],
        )?;
        tx.execute(
            "INSERT INTO invites (token_hash, email, created_by, created_at, expires_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![sha256_hex(&token), email, by, now as i64, expires_at as i64],
        )?;
        tx.commit()?;
        Ok(NewInvite {
            email,
            token,
            expires_at,
        })
    }

    /// Set a password with an invite token, using the invite up. Returns the
    /// account, ready for a session. Earlier sessions of the account end.
    ///
    /// The password is checked first, then the token (cheaply, without
    /// using it), then the address against the allowed domains; only then is
    /// the slow hash made, and the invite deleted in the transaction that
    /// stores it, so two uses of one link cannot both succeed.
    pub fn accept_invite(
        &self,
        settings: &ServerSettings,
        token: &str,
        password: &str,
        now: u64,
    ) -> Result<Account, AccountError> {
        check_new_password(password)?;
        let token = token.trim();
        if !is_token(token) {
            return Err(AccountError::InviteInvalid);
        }
        let token_hash = sha256_hex(token);
        let email: Option<String> = self
            .connect()?
            .query_row(
                "SELECT email FROM invites WHERE token_hash = ?1 AND expires_at > ?2",
                rusqlite::params![token_hash, now as i64],
                |row| row.get(0),
            )
            .optional()?;
        let Some(email) = email else {
            return Err(AccountError::InviteInvalid);
        };
        if !settings.allows(&email) {
            return Err(AccountError::Refused(format!(
                "Sign-in allows only {} now. Ask for an invite to an address it allows.",
                settings.domains_text()
            )));
        }
        let hash = hash_password(password)?;
        let mut db = self.connect()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let used: Option<String> = tx
            .query_row(
                "DELETE FROM invites WHERE token_hash = ?1 AND expires_at > ?2 RETURNING email",
                rusqlite::params![token_hash, now as i64],
                |row| row.get(0),
            )
            .optional()?;
        if used.as_deref() != Some(email.as_str()) {
            return Err(AccountError::InviteInvalid);
        }
        let generation: i64 = tx.query_row(
            "INSERT INTO accounts (email, password_hash, generation, created_at, password_set_at) \
             VALUES (?1, ?2, 1, ?3, ?3) \
             ON CONFLICT (email) DO UPDATE SET password_hash = excluded.password_hash, \
             generation = accounts.generation + 1, password_set_at = excluded.password_set_at \
             RETURNING generation",
            rusqlite::params![email, hash, now as i64],
            |row| row.get(0),
        )?;
        tx.commit()?;
        Ok(Account { email, generation })
    }

    /// The account `email` names, if `password` is its password and sign-in
    /// allows the address. An unknown address, one without a password yet,
    /// and a wrong password all take one slow hash and all give `None`.
    pub fn check_password(
        &self,
        settings: &ServerSettings,
        email: &str,
        password: &str,
    ) -> Result<Option<Account>, AccountError> {
        let email = normalize_email(email);
        let found: Option<(String, i64)> = self
            .connect()?
            .query_row(
                "SELECT password_hash, generation FROM accounts \
                 WHERE email = ?1 AND password_hash IS NOT NULL",
                [&email],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let password = if password.len() > MAX_PASSWORD_BYTES {
            "" // Still hashed, so a long guess takes no longer than another.
        } else {
            password
        };
        let (hash, generation) = match &found {
            Some((hash, generation)) => (hash.as_str(), *generation),
            None => (DUMMY_HASH.as_str(), 0),
        };
        let matches = password_matches(password, hash);
        if found.is_none() || !matches || password.is_empty() || !settings.allows(&email) {
            return Ok(None);
        }
        Ok(Some(Account { email, generation }))
    }

    /// The current session generation of `email`'s account, if it has a
    /// password: a session from another generation is over.
    pub fn session_generation(&self, email: &str) -> Result<Option<i64>, AccountError> {
        Ok(self
            .connect()?
            .query_row(
                "SELECT generation FROM accounts WHERE email = ?1 AND password_hash IS NOT NULL",
                [email],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// End every session of `email`'s account (signing out).
    pub fn end_sessions(&self, email: &str) -> Result<(), AccountError> {
        self.connect()?.execute(
            "UPDATE accounts SET generation = generation + 1 WHERE email = ?1",
            [email],
        )?;
        Ok(())
    }
}

/// What a valid session cookie says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub email: String,
    pub generation: i64,
    /// Unix seconds.
    pub expires_at: u64,
}

type HmacSha256 = Hmac<Sha256>;

fn session_mac(key: &str) -> Option<HmacSha256> {
    // Settings refuse a key under 32 characters when sign-in is on; an
    // empty or short key (sign-in off) never makes or accepts a session.
    if key.len() < 32 {
        return None;
    }
    let mut mac = HmacSha256::new_from_slice(key.as_bytes()).ok()?;
    mac.update(SESSION_CONTEXT);
    Some(mac)
}

/// A session cookie value for `account`, valid for
/// [`SESSION_LIFETIME_SECS`] from `now`: `hex(payload).hex(HMAC-SHA256)`,
/// where the payload is `1|email|generation|expires_at`. `None` when there
/// is no usable session key.
pub fn seal_session(key: &str, account: &Account, now: u64) -> Option<String> {
    let payload = format!(
        "1|{}|{}|{}",
        account.email,
        account.generation,
        now + SESSION_LIFETIME_SECS
    );
    let mut mac = session_mac(key)?;
    mac.update(payload.as_bytes());
    let tag = mac.finalize().into_bytes();
    Some(format!("{}.{}", hex(payload.as_bytes()), hex(&tag)))
}

/// The session a cookie value carries, if its signature is right (checked
/// in constant time) and it has not expired.
pub fn open_session(key: &str, value: &str, now: u64) -> Option<Session> {
    if value.len() > MAX_COOKIE_CHARS {
        return None;
    }
    let (payload, tag) = value.split_once('.')?;
    let payload = unhex(payload)?;
    let tag = unhex(tag)?;
    let mut mac = session_mac(key)?;
    mac.update(&payload);
    mac.verify_slice(&tag).ok()?;
    let payload = String::from_utf8(payload).ok()?;
    let mut parts = payload.split('|');
    let (version, email, generation, expires_at) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if version != "1" || parts.next().is_some() {
        return None;
    }
    let expires_at: u64 = expires_at.parse().ok()?;
    if expires_at <= now || expires_at > now + SESSION_LIFETIME_SECS {
        return None;
    }
    Some(Session {
        email: email.to_string(),
        generation: generation.parse().ok()?,
        expires_at,
    })
}

/// The `Set-Cookie` value that stores a session: `HttpOnly`,
/// `SameSite=Lax`, the whole site, 12 hours, and `Secure` when the server
/// is reached over HTTPS.
pub fn session_cookie(value: &str, secure: bool) -> String {
    format!(
        "{SESSION_COOKIE}={value}; Path=/; Max-Age={SESSION_LIFETIME_SECS}; HttpOnly; SameSite=Lax{}",
        if secure { "; Secure" } else { "" }
    )
}

/// The `Set-Cookie` value that removes the session cookie.
pub fn cleared_session_cookie(secure: bool) -> String {
    format!(
        "{SESSION_COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax{}",
        if secure { "; Secure" } else { "" }
    )
}

/// The session cookie's value among `Cookie` header values.
pub fn session_cookie_value<'a>(headers: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    cookie_value(SESSION_COOKIE, headers)
}

/// The value of the cookie called `wanted` among `Cookie` header values
/// (`a=1; b=2`), or `None` when it is missing or empty.
pub fn cookie_value<'a>(
    wanted: &str,
    headers: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    headers
        .into_iter()
        .flat_map(|header| header.split(';'))
        .find_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            (name == wanted && !value.is_empty()).then_some(value)
        })
}

/// Where to go after signing in: `next` when it is a path on this server,
/// else the home page. Absolute addresses, `//host`, back-slashes and
/// control characters are refused, so a link cannot send someone elsewhere.
pub fn safe_next(next: Option<&str>) -> String {
    let Some(next) = next.map(str::trim) else {
        return "/".to_string();
    };
    let safe = next.starts_with('/')
        && !next.starts_with("//")
        && !next.starts_with("/auth/")
        && next.len() <= 2048
        && !next.chars().any(|c| c == '\\' || c.is_control());
    if safe {
        next.to_string()
    } else {
        "/".to_string()
    }
}

/// The slow-down of repeated wrong passwords, kept in memory (a restart
/// forgets it).
///
/// Failures are counted per account (the lower-case email, whether or not
/// it has an account, so the slow-down says nothing about which addresses
/// exist) and per client address. After [`ACCOUNT_FREE_TRIES`] failures for
/// an address, or [`CLIENT_FREE_TRIES`] from one client, each further try
/// must wait twice as long as the one before, from 1 second up to
/// [`MAX_WAIT_SECS`]; a try during the wait is refused without checking the
/// password. Failures are forgotten after [`FORGET_AFTER_SECS`] without
/// one, and an account's are cleared when it signs in.
///
/// Callers count each try with [`Throttle::failed`] *before* checking the
/// password, and give it back with [`Throttle::succeeded`] when it was
/// right: counted afterwards, a burst of tries sent at once would all pass
/// [`Throttle::wait`] while the first was still being checked.
#[derive(Default)]
pub struct Throttle {
    failures: Mutex<HashMap<String, Failures>>,
}

#[derive(Debug, Clone, Copy)]
struct Failures {
    count: u32,
    last: u64,
}

pub const ACCOUNT_FREE_TRIES: u32 = 5;
pub const CLIENT_FREE_TRIES: u32 = 20;
pub const MAX_WAIT_SECS: u64 = 15 * 60;
pub const FORGET_AFTER_SECS: u64 = 24 * 60 * 60;
/// The most addresses and clients remembered at once.
const MAX_ENTRIES: usize = 10_000;

fn wait_after(count: u32, free: u32) -> u64 {
    if count < free {
        return 0;
    }
    (1u64 << (count - free).min(20)).min(MAX_WAIT_SECS)
}

impl Throttle {
    fn keys(email: &str, client: &str) -> [(String, u32); 2] {
        [
            (
                format!("account:{}", normalize_email(email)),
                ACCOUNT_FREE_TRIES,
            ),
            (format!("client:{client}"), CLIENT_FREE_TRIES),
        ]
    }

    /// How many seconds `client` must wait before trying `email` again;
    /// `None` when it may try now.
    pub fn wait(&self, email: &str, client: &str, now: u64) -> Option<u64> {
        let failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        Self::keys(email, client)
            .iter()
            .filter_map(|(key, free)| {
                let entry = failures.get(key)?;
                if now.saturating_sub(entry.last) >= FORGET_AFTER_SECS {
                    return None;
                }
                let until = entry.last + wait_after(entry.count, *free);
                (until > now).then(|| until - now)
            })
            .max()
    }

    /// Count a try (see the type's note: before the password is checked).
    pub fn failed(&self, email: &str, client: &str, now: u64) {
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        if failures.len() >= MAX_ENTRIES {
            failures.retain(|_, entry| now.saturating_sub(entry.last) < FORGET_AFTER_SECS);
        }
        for (key, _) in Self::keys(email, client) {
            if failures.len() >= MAX_ENTRIES && !failures.contains_key(&key) {
                // Still full: forget the quietest entry.
                if let Some(oldest) = failures
                    .iter()
                    .min_by_key(|(_, entry)| entry.last)
                    .map(|(k, _)| k.clone())
                {
                    failures.remove(&oldest);
                }
            }
            let entry = failures.entry(key).or_insert(Failures {
                count: 0,
                last: now,
            });
            if now.saturating_sub(entry.last) >= FORGET_AFTER_SECS {
                entry.count = 0;
            }
            entry.count = entry.count.saturating_add(1);
            entry.last = now;
        }
    }

    /// The try counted for `email` from `client` was right: clear the
    /// account's failures, and take back only that one try from the client.
    /// The client's earlier failures stay: one good password must not buy
    /// more guesses at other accounts.
    pub fn succeeded(&self, email: &str, client: &str) {
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        failures.remove(&format!("account:{}", normalize_email(email)));
        let key = format!("client:{client}");
        if let Some(entry) = failures.get_mut(&key) {
            entry.count = entry.count.saturating_sub(1);
            if entry.count == 0 {
                failures.remove(&key);
            }
        }
    }
}

/// Now, in Unix seconds.
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{SecretsFile, SignInFile};

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const NOW: u64 = 1_797_499_800;
    const PASSWORD: &str = "correct horse battery";

    fn settings(domains: &[&str]) -> ServerSettings {
        let file = SignInFile {
            enabled: true,
            allowed_domains: domains.iter().map(|d| d.to_string()).collect(),
            ..SignInFile::default()
        };
        let secrets = SecretsFile {
            session_key: KEY.into(),
            ..SecretsFile::default()
        };
        ServerSettings::from_parts(&file, &secrets, |_| None).unwrap()
    }

    fn registry() -> (tempfile::TempDir, Registry) {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(dir.path()).unwrap();
        (dir, registry)
    }

    #[test]
    fn an_invite_sets_a_password_once_and_keeps_only_hashes() {
        let (_dir, registry) = registry();
        let any = settings(&[]);
        let invite = registry
            .create_invite(&any, "  Ann@School.EDU ", "owner", NOW)
            .unwrap();
        assert_eq!(invite.email, "ann@school.edu");
        assert_eq!(invite.expires_at, NOW + INVITE_LIFETIME_SECS);
        assert!(is_token(&invite.token), "256 bits as hex");
        assert!(!format!("{invite:?}").contains(&invite.token));

        // At rest: the token's hash, never the token.
        let db = registry.connect().unwrap();
        let stored: String = db
            .query_row("SELECT token_hash FROM invites", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stored, sha256_hex(&invite.token));
        assert_ne!(stored, invite.token);

        let account = registry
            .accept_invite(&any, &invite.token, PASSWORD, NOW + 60)
            .unwrap();
        assert_eq!(account.email, "ann@school.edu");
        assert_eq!(account.generation, 1);
        let hash: String = db
            .query_row("SELECT password_hash FROM accounts", [], |row| row.get(0))
            .unwrap();
        assert!(
            hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{hash}"
        );
        assert!(!hash.contains(PASSWORD));

        // Used up: a second try fails the same way an unknown token does.
        let again = registry.accept_invite(&any, &invite.token, PASSWORD, NOW + 61);
        assert!(matches!(again, Err(AccountError::InviteInvalid)));
        let unknown = registry.accept_invite(&any, &"ab".repeat(32), PASSWORD, NOW);
        assert!(matches!(unknown, Err(AccountError::InviteInvalid)));
        let malformed = registry.accept_invite(&any, "../etc", PASSWORD, NOW);
        assert!(matches!(malformed, Err(AccountError::InviteInvalid)));
        assert_eq!(
            AccountError::InviteInvalid.to_string(),
            "This invite link has expired or was already used. Ask for a new one."
        );
    }

    #[test]
    fn an_invite_expires_after_seven_days() {
        let (_dir, registry) = registry();
        let any = settings(&[]);
        let invite = registry
            .create_invite(&any, "bo@x.org", "owner", NOW)
            .unwrap();
        let late =
            registry.accept_invite(&any, &invite.token, PASSWORD, NOW + INVITE_LIFETIME_SECS);
        assert!(matches!(late, Err(AccountError::InviteInvalid)));
        let invite = registry
            .create_invite(&any, "bo@x.org", "owner", NOW)
            .unwrap();
        assert!(
            registry
                .accept_invite(
                    &any,
                    &invite.token,
                    PASSWORD,
                    NOW + INVITE_LIFETIME_SECS - 1
                )
                .is_ok()
        );
    }

    #[test]
    fn a_new_invite_replaces_the_old_one_for_that_address() {
        let (_dir, registry) = registry();
        let any = settings(&[]);
        let first = registry
            .create_invite(&any, "bo@x.org", "owner", NOW)
            .unwrap();
        let second = registry
            .create_invite(&any, "BO@x.org", "owner", NOW)
            .unwrap();
        assert_ne!(first.token, second.token);
        assert!(matches!(
            registry.accept_invite(&any, &first.token, PASSWORD, NOW),
            Err(AccountError::InviteInvalid)
        ));
        assert!(
            registry
                .accept_invite(&any, &second.token, PASSWORD, NOW)
                .is_ok()
        );
    }

    #[test]
    fn short_or_huge_passwords_are_refused_and_the_invite_kept() {
        let (_dir, registry) = registry();
        let any = settings(&[]);
        let invite = registry
            .create_invite(&any, "bo@x.org", "owner", NOW)
            .unwrap();
        let short = registry.accept_invite(&any, &invite.token, "123456789", NOW);
        assert_eq!(
            short.unwrap_err().to_string(),
            "Use a password of at least 10 characters."
        );
        let huge = "x".repeat(MAX_PASSWORD_BYTES + 1);
        assert!(matches!(
            registry.accept_invite(&any, &invite.token, &huge, NOW),
            Err(AccountError::Refused(_))
        ));
        // Ten characters, counted as characters, not bytes.
        assert!(
            registry
                .accept_invite(&any, &invite.token, "ééééééééé1", NOW)
                .is_ok()
        );
    }

    #[test]
    fn addresses_outside_the_allowed_domains_are_refused() {
        let (_dir, registry) = registry();
        let school = settings(&["school.edu"]);
        let error = registry
            .create_invite(&school, "bo@example.com", "owner", NOW)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Enter one email address sign-in allows (@school.edu)."
        );
        assert!(
            registry
                .create_invite(&school, "bo@sub.school.edu", "o", NOW)
                .is_err()
        );
        assert!(
            registry
                .create_invite(&school, "not an email", "o", NOW)
                .is_err()
        );

        // Invited while any domain was allowed, then the school restricted it:
        // the invite cannot be used, and a password set before no longer signs in.
        let any = settings(&[]);
        let invite = registry
            .create_invite(&any, "bo@example.com", "owner", NOW)
            .unwrap();
        assert!(matches!(
            registry.accept_invite(&school, &invite.token, PASSWORD, NOW),
            Err(AccountError::Refused(_))
        ));
        registry
            .accept_invite(&any, &invite.token, PASSWORD, NOW)
            .unwrap();
        assert!(
            registry
                .check_password(&any, "bo@example.com", PASSWORD)
                .unwrap()
                .is_some()
        );
        assert!(
            registry
                .check_password(&school, "bo@example.com", PASSWORD)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn passwords_are_checked_with_any_letter_case_in_the_email() {
        let (_dir, registry) = registry();
        let any = settings(&[]);
        let invite = registry
            .create_invite(&any, "ann@x.org", "owner", NOW)
            .unwrap();
        registry
            .accept_invite(&any, &invite.token, PASSWORD, NOW)
            .unwrap();
        let found = registry
            .check_password(&any, " ANN@X.org", PASSWORD)
            .unwrap();
        assert_eq!(found.unwrap().email, "ann@x.org");
        assert!(
            registry
                .check_password(&any, "ann@x.org", "wrong password")
                .unwrap()
                .is_none()
        );
        assert!(
            registry
                .check_password(&any, "nobody@x.org", PASSWORD)
                .unwrap()
                .is_none()
        );
        assert!(
            registry
                .check_password(&any, "ann@x.org", "")
                .unwrap()
                .is_none()
        );
        let huge = "x".repeat(MAX_PASSWORD_BYTES + 1);
        assert!(
            registry
                .check_password(&any, "ann@x.org", &huge)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_new_password_or_signing_out_ends_earlier_sessions() {
        let (_dir, registry) = registry();
        let any = settings(&[]);
        let invite = registry
            .create_invite(&any, "ann@x.org", "owner", NOW)
            .unwrap();
        let first = registry
            .accept_invite(&any, &invite.token, PASSWORD, NOW)
            .unwrap();
        assert_eq!(registry.session_generation("ann@x.org").unwrap(), Some(1));
        registry.end_sessions("ann@x.org").unwrap();
        assert_eq!(registry.session_generation("ann@x.org").unwrap(), Some(2));
        let invite = registry
            .create_invite(&any, "ann@x.org", "owner", NOW)
            .unwrap();
        let second = registry
            .accept_invite(&any, &invite.token, "another password", NOW)
            .unwrap();
        assert_eq!((first.generation, second.generation), (1, 3));
        assert!(
            registry
                .check_password(&any, "ann@x.org", PASSWORD)
                .unwrap()
                .is_none()
        );
        assert_eq!(registry.session_generation("nobody@x.org").unwrap(), None);
    }

    #[test]
    fn a_session_cookie_is_signed_and_expires() {
        let account = Account {
            email: "ann@x.org".into(),
            generation: 4,
        };
        let value = seal_session(KEY, &account, NOW).unwrap();
        let session = open_session(KEY, &value, NOW + 1).unwrap();
        assert_eq!(
            session,
            Session {
                email: "ann@x.org".into(),
                generation: 4,
                expires_at: NOW + SESSION_LIFETIME_SECS
            }
        );
        // Expired after 12 hours.
        assert!(open_session(KEY, &value, NOW + SESSION_LIFETIME_SECS).is_none());
        assert!(open_session(KEY, &value, NOW + SESSION_LIFETIME_SECS - 1).is_some());
        // Another key, a changed payload or tag, or junk: not a session.
        assert!(open_session("another key, at least 32 characters", &value, NOW).is_none());
        let (payload, tag) = value.split_once('.').unwrap();
        let forged = hex(format!("1|boss@x.org|4|{}", NOW + 100).as_bytes());
        assert!(open_session(KEY, &format!("{forged}.{tag}"), NOW).is_none());
        let mut bad_tag = tag.to_string();
        bad_tag.replace_range(0..2, if &tag[0..2] == "00" { "01" } else { "00" });
        assert!(open_session(KEY, &format!("{payload}.{bad_tag}"), NOW).is_none());
        for junk in ["", ".", "zz.zz", "abc", &format!("{payload}.")] {
            assert!(open_session(KEY, junk, NOW).is_none(), "{junk}");
        }
        // No key, no sessions.
        assert!(seal_session("", &account, NOW).is_none());
        assert!(open_session("", &value, NOW).is_none());
        // A signed expiry beyond the lifetime is refused as well.
        let far = seal_session(KEY, &account, NOW + 100).unwrap();
        assert!(open_session(KEY, &far, NOW - 1).is_none());
    }

    #[test]
    fn cookies_have_the_safe_flags_and_are_found_among_others() {
        let set = session_cookie("v", false);
        assert_eq!(
            set,
            "gradercraft_session=v; Path=/; Max-Age=43200; HttpOnly; SameSite=Lax"
        );
        assert!(session_cookie("v", true).ends_with("; Secure"));
        assert!(cleared_session_cookie(false).contains("Max-Age=0"));
        assert_eq!(
            session_cookie_value(["a=1; gradercraft_session=abc.def; b=2"]),
            Some("abc.def")
        );
        assert_eq!(
            session_cookie_value(["a=1", "gradercraft_session=x"]),
            Some("x")
        );
        assert_eq!(session_cookie_value(["gradercraft_session="]), None);
        assert_eq!(session_cookie_value(["xgradercraft_session=1"]), None);
    }

    #[test]
    fn only_local_paths_are_followed_after_sign_in() {
        assert_eq!(
            safe_next(Some("/courses/a/grade?x=1")),
            "/courses/a/grade?x=1"
        );
        for bad in [
            "https://evil.example/",
            "//evil.example",
            "/\\evil.example",
            "evil",
            "/auth/login",
            "/a\nb",
            "",
        ] {
            assert_eq!(safe_next(Some(bad)), "/", "{bad:?}");
        }
        assert_eq!(safe_next(None), "/");
    }

    #[test]
    fn a_right_password_gives_back_only_its_own_try() {
        let throttle = Throttle::default();
        // 19 wrong tries from one client at other accounts, then a right one
        // (counted first, given back): the client is one try from waiting.
        for i in 0..CLIENT_FREE_TRIES - 1 {
            throttle.failed(&format!("u{i}@x.org"), "c", NOW);
        }
        throttle.failed("ann@x.org", "c", NOW);
        throttle.succeeded("ann@x.org", "c");
        assert_eq!(throttle.wait("new@x.org", "c", NOW), None);
        throttle.failed("new@x.org", "c", NOW);
        assert_eq!(throttle.wait("other@x.org", "c", NOW), Some(1));
        // A client with no failures left is forgotten, not driven below zero.
        throttle.failed("bo@x.org", "d", NOW);
        throttle.succeeded("bo@x.org", "d");
        throttle.succeeded("bo@x.org", "d");
        assert_eq!(throttle.wait("bo@x.org", "d", NOW), None);
    }

    #[test]
    fn wrong_passwords_slow_down_per_account_and_per_client() {
        let throttle = Throttle::default();
        let mut now = NOW;
        for _ in 0..ACCOUNT_FREE_TRIES {
            assert_eq!(throttle.wait("ann@x.org", "1.2.3.4", now), None);
            throttle.failed("ann@x.org", "1.2.3.4", now);
        }
        // The sixth try waits 1 s, then 2 s, 4 s ...
        assert_eq!(throttle.wait("ANN@x.org", "5.6.7.8", now), Some(1));
        now += 1;
        assert_eq!(throttle.wait("ann@x.org", "5.6.7.8", now), None);
        throttle.failed("ann@x.org", "5.6.7.8", now);
        assert_eq!(throttle.wait("ann@x.org", "9.9.9.9", now), Some(2));
        // Another account from the same client is not slowed yet.
        assert_eq!(throttle.wait("bo@x.org", "1.2.3.4", now), None);
        // Signing in clears the account's failures.
        throttle.succeeded("Ann@x.org", "9.9.9.9");
        assert_eq!(throttle.wait("ann@x.org", "9.9.9.9", now), None);

        // One client guessing many accounts is slowed after 20 failures.
        let client = Throttle::default();
        for i in 0..CLIENT_FREE_TRIES {
            client.failed(&format!("u{i}@x.org"), "6.6.6.6", NOW);
        }
        assert_eq!(client.wait("new@x.org", "6.6.6.6", NOW), Some(1));
        assert_eq!(client.wait("new@x.org", "7.7.7.7", NOW), None);

        // The wait is capped at 15 minutes, and failures are forgotten after a day.
        let capped = Throttle::default();
        for _ in 0..40 {
            capped.failed("ann@x.org", "c", NOW);
        }
        assert_eq!(capped.wait("ann@x.org", "d", NOW), Some(MAX_WAIT_SECS));
        assert_eq!(capped.wait("ann@x.org", "d", NOW + FORGET_AFTER_SECS), None);
    }

    #[test]
    fn the_throttle_stays_bounded() {
        let throttle = Throttle::default();
        for i in 0..(MAX_ENTRIES + 10) {
            throttle.failed(&format!("u{i}@x.org"), "c", NOW + i as u64);
        }
        assert!(throttle.failures.lock().unwrap().len() <= MAX_ENTRIES);
        // The client's own count survived the pruning.
        assert!(
            throttle
                .wait("z@x.org", "c", NOW + MAX_ENTRIES as u64)
                .is_some()
        );
    }
}
