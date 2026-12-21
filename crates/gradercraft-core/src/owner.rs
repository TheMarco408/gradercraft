//! How the person who runs GraderCraft proves they are its owner.
//!
//! Connecting from this computer is not enough on its own: another account
//! on the same computer, or a proxy that passes on people from elsewhere,
//! connects from here too. The owner is a local connection that also carries
//! the *owner cookie*.
//!
//! - The owner cookie is a *signed cookie*: a value with a signature that
//!   only someone holding the session key in the server home (`secrets.json`,
//!   readable by the owner's account only) can make. The browser stores it
//!   and sends it back; the server checks the signature, the expiry and the
//!   *run id* inside it.
//! - The run id is a random value each server run makes when it starts and
//!   keeps in memory only ([`OwnerRun`]). A cookie from another run is
//!   refused, so the owner cookie ends when the server stops. That matters
//!   because browsers send a cookie for `127.0.0.1` to every port of that
//!   address: whatever answers on GraderCraft's port while GraderCraft is
//!   closed may receive the cookie, and it must be useless by then. Signing
//!   out as the owner replaces the run id, which ends every owner cookie of
//!   the run at once.
//! - The browser gets the cookie through a link with a *one-time code*: a
//!   long random value, signed with the same key, that works once and for one
//!   minute on the run that was running when it was made. The desktop app
//!   makes a code itself when it opens its window, and `gradercraft serve`
//!   prints a link with one. Whoever can read the key can make a code, which
//!   is the point: that is the owner's account.
//! - Before the desktop app sends a code to a server it did not start, the
//!   server must *prove* it holds the key: the app sends a random value and
//!   the server signs it ([`prove_key`]). Something else answering on the
//!   port cannot, so it never gets a code.
//!
//! Each kind of signature is made under a *purpose* of its own (a fixed text
//! put in front of what is signed), so a session cookie can never pass as the
//! owner cookie, nor a code or a proof as either of them, even though one key
//! signs them all.
//!
//! Nothing here keeps out a program running in the owner's own account, or an
//! administrator: both can read the key.

use crate::accounts::{hex, unhex};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

/// The start of the owner cookie's name. The full name adds the port the
/// browser reached the server on (see [`owner_cookie_name`]).
pub const OWNER_COOKIE_PREFIX: &str = "gradercraft_owner";

/// The longest an owner cookie is taken, even within one run: 30 days.
/// A run normally ends long before.
pub const OWNER_LIFETIME_SECS: u64 = 30 * 24 * 60 * 60;

/// How long a one-time code works, in milliseconds: one minute.
pub const LINK_LIFETIME_MS: u64 = 60 * 1000;

/// The page a one-time link opens; it sets the cookie and moves on to `/`.
pub const LINK_PATH: &str = "/auth/owner";

/// The purpose an owner cookie is signed under. The version changed when the
/// run id was added, so a cookie of the earlier form never passes.
const COOKIE_PURPOSE: &[u8] = b"gradercraft-owner-cookie-v2\n";

/// The purpose a one-time code is signed under.
const LINK_PURPOSE: &[u8] = b"gradercraft-owner-link-v1\n";

/// The purpose a proof of the key is signed under (see [`prove_key`]).
const PROOF_PURPOSE: &[u8] = b"gradercraft-key-proof-v1\n";

/// Random bytes in a code (256 bits): too many to guess.
const NONCE_BYTES: usize = 32;

/// Random bytes in the value a server is asked to sign to prove it holds the
/// key: as many as in a code.
pub const PROOF_NONCE_BYTES: usize = 32;

/// Random bytes in a run id (128 bits).
const RUN_ID_BYTES: usize = 16;

/// Bytes in a code before it is written as hex: the random part, the time it
/// was made (8 bytes) and the signature (32 bytes).
const CODE_BYTES: usize = NONCE_BYTES + 8 + 32;

/// The longest cookie value read; anything longer is not an owner cookie.
const MAX_COOKIE_CHARS: usize = 512;

/// A code made a little later than the server's clock says it is now is
/// still taken, in milliseconds: the desktop app and the server read the
/// same clock, but not at the same instant.
const CLOCK_SLACK_MS: u64 = 5 * 1000;

/// The most used codes remembered at once. Codes are forgotten a minute
/// after they were made, so this is only reached by a flood; then no code
/// works until the minute has passed.
const MAX_USED: usize = 10_000;

type HmacSha256 = Hmac<Sha256>;

/// A signer for `purpose` with the session key; `None` when the key is too
/// short to trust (under 32 characters), so nothing can be signed with it.
fn signer(key: &str, purpose: &[u8]) -> Option<HmacSha256> {
    if key.len() < 32 {
        return None;
    }
    let mut mac = HmacSha256::new_from_slice(key.as_bytes()).ok()?;
    mac.update(purpose);
    Some(mac)
}

/// `N` bytes from the system's secure random source.
fn random<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes)
}

// ----- The owner cookie -----

/// The owner cookies of one server run.
///
/// Each run makes a new random run id at start and keeps it in memory only,
/// so a cookie made on an earlier run, or by a server for another home, is
/// refused. [`OwnerRun::revoke`] replaces it, which ends every owner cookie
/// made so far on this run.
pub struct OwnerRun {
    id: Mutex<[u8; RUN_ID_BYTES]>,
}

impl OwnerRun {
    /// A new run, with a run id from the system's secure random source.
    ///
    /// # Panics
    ///
    /// When the system has no secure random source, which only a broken
    /// system lacks; a server without it could not make codes either.
    pub fn new() -> Self {
        Self {
            id: Mutex::new(random().expect("the system's secure random source")),
        }
    }

    fn current(&self) -> [u8; RUN_ID_BYTES] {
        *self.id.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An owner cookie value for this run, valid for at most
    /// [`OWNER_LIFETIME_SECS`] from `now` (Unix seconds):
    /// `hex(payload).hex(signature)`, where the payload is
    /// `owner|run id|expires_at`. `None` when there is no usable key.
    pub fn seal(&self, key: &str, now: u64) -> Option<String> {
        let payload = format!(
            "owner|{}|{}",
            hex(&self.current()),
            now + OWNER_LIFETIME_SECS
        );
        let mut mac = signer(key, COOKIE_PURPOSE)?;
        mac.update(payload.as_bytes());
        let tag = mac.finalize().into_bytes();
        Some(format!("{}.{}", hex(payload.as_bytes()), hex(&tag)))
    }

    /// Whether `value` is an owner cookie this key signed (checked in
    /// constant time, so the time taken tells nothing about a near miss), for
    /// this run's current id, that has not expired at `now` (Unix seconds).
    pub fn is_valid(&self, key: &str, value: &str, now: u64) -> bool {
        let check = || -> Option<()> {
            if value.len() > MAX_COOKIE_CHARS {
                return None;
            }
            let (payload, tag) = value.split_once('.')?;
            let (payload, tag) = (unhex(payload)?, unhex(tag)?);
            let mut mac = signer(key, COOKIE_PURPOSE)?;
            mac.update(&payload);
            mac.verify_slice(&tag).ok()?;
            let payload = String::from_utf8(payload).ok()?;
            let mut parts = payload.strip_prefix("owner|")?.split('|');
            let (run, expires_at) = (parts.next()?, parts.next()?);
            if parts.next().is_some() || unhex(run)? != self.current() {
                return None;
            }
            let expires_at: u64 = expires_at.parse().ok()?;
            // An expiry further away than a new cookie's is not one this
            // server made, whatever its signature.
            (expires_at > now && expires_at <= now + OWNER_LIFETIME_SECS).then_some(())
        };
        check().is_some()
    }

    /// End every owner cookie made so far on this run: the run id is
    /// replaced by a new random one. A browser then needs a new link. The
    /// old id is kept when no random bytes can be had, so this never fails
    /// open; the caller learns it from the result.
    pub fn revoke(&self) -> bool {
        let Some(fresh) = random() else {
            return false;
        };
        *self.id.lock().unwrap_or_else(|e| e.into_inner()) = fresh;
        true
    }
}

impl Default for OwnerRun {
    fn default() -> Self {
        Self::new()
    }
}

/// The owner cookie's name for a server reached at `host` (the `Host`
/// header, such as `127.0.0.1:8100`): `gradercraft_owner_8100`, or the
/// bare prefix when the host names no port.
///
/// Browsers keep cookies per host name, not per port, and send them to
/// every port of it. With the port in the name, a second server on this
/// computer (a scratch one for a test, say) sets a cookie of its own instead
/// of replacing the real server's, and each server reads only its own. The
/// name is not a defence: the run id and the signature are.
pub fn owner_cookie_name(host: Option<&str>) -> String {
    let port = host.and_then(|host| {
        let after_name = match host.strip_prefix('[') {
            // An IPv6 address in brackets: `[::1]:8100`.
            Some(rest) => rest.split_once(']')?.1.strip_prefix(':')?,
            // A name or an IPv4 address: one colon at most, before the port.
            None => {
                host.split_once(':')
                    .filter(|(_, port)| !port.contains(':'))?
                    .1
            }
        };
        after_name.parse::<u16>().ok()
    });
    match port {
        Some(port) => format!("{OWNER_COOKIE_PREFIX}_{port}"),
        None => OWNER_COOKIE_PREFIX.to_string(),
    }
}

/// The `Set-Cookie` value that stores the owner cookie `name`: `HttpOnly`
/// (the page's scripts cannot read it), `SameSite=Strict` (the browser never
/// sends it with a request another site starts), the whole site.
///
/// It has no `Max-Age`, so it is a *session cookie*: the browser keeps it in
/// memory and forgets it when it closes, instead of writing it to its cookie
/// file. The server refuses it after the run anyway, and a cookie never
/// written to disk cannot be read from there. It has no `Secure` flag: the
/// owner reaches GraderCraft over plain HTTP on this computer only.
pub fn owner_cookie(name: &str, value: &str) -> String {
    format!("{name}={value}; Path=/; HttpOnly; SameSite=Strict")
}

/// The `Set-Cookie` value that removes the owner cookie `name`.
pub fn cleared_owner_cookie(name: &str) -> String {
    format!("{name}=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict")
}

// ----- One-time codes -----

/// A new one-time code, made at `now_ms` (Unix milliseconds), as 144 hex
/// digits: 32 random bytes from the system's secure random source, the time,
/// and the signature over both. `None` when there is no usable key or no
/// random bytes.
pub fn new_link_code(key: &str, now_ms: u64) -> Option<String> {
    let nonce: [u8; NONCE_BYTES] = random()?;
    let mut mac = signer(key, LINK_PURPOSE)?;
    mac.update(&nonce);
    mac.update(&now_ms.to_be_bytes());
    let tag = mac.finalize().into_bytes();
    let mut code = Vec::with_capacity(CODE_BYTES);
    code.extend_from_slice(&nonce);
    code.extend_from_slice(&now_ms.to_be_bytes());
    code.extend_from_slice(&tag);
    Some(hex(&code))
}

/// The one-time link for a server at `origin` (`http://127.0.0.1:8100`).
pub fn link(origin: &str, code: &str) -> String {
    format!("{}{LINK_PATH}?code={code}", origin.trim_end_matches('/'))
}

/// A new one-time link for a server at `origin`, signed with `key`.
pub fn new_link(key: &str, origin: &str) -> Option<String> {
    new_link_code(key, unix_now_ms()).map(|code| link(origin, &code))
}

/// The codes a running server has taken, so each works once.
///
/// A code proves itself by its signature, so the server need not have made
/// it: the desktop app can make one for a server `gradercraft serve` started
/// with the same server home. What the server keeps is the random part of
/// every code already used, until the code would have expired anyway.
///
/// Time here is the server's own *monotonic* clock: the wall-clock time at
/// start plus the time passed since, as measured by a clock that never goes
/// back ([`Instant`]). If the computer's clock is set back while the server
/// runs, a used code still looks old to the server, and is neither forgotten
/// too early nor taken again.
pub struct LinkCodes {
    /// When this server started (Unix milliseconds). A code made earlier may
    /// have been used on an earlier run, which this one does not remember,
    /// so it is refused.
    started_ms: u64,
    /// The same moment on the monotonic clock.
    started: Instant,
    /// How long a code works, in milliseconds.
    lifetime_ms: u64,
    /// The random part of each used code, with when it expires on the
    /// server's clock.
    used: Mutex<HashMap<[u8; NONCE_BYTES], u64>>,
}

impl LinkCodes {
    /// For a server that started at `started_ms` (Unix milliseconds), with
    /// codes that work for [`LINK_LIFETIME_MS`].
    pub fn new(started_ms: u64) -> Self {
        Self::with_lifetime(started_ms, LINK_LIFETIME_MS)
    }

    /// As [`LinkCodes::new`], with another lifetime (for tests).
    pub fn with_lifetime(started_ms: u64, lifetime_ms: u64) -> Self {
        Self {
            started_ms,
            started: Instant::now(),
            lifetime_ms,
            used: Mutex::new(HashMap::new()),
        }
    }

    /// Now on this server's clock, in Unix milliseconds: the start time plus
    /// the monotonic time passed since.
    pub fn now_ms(&self) -> u64 {
        let passed = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.started_ms.saturating_add(passed)
    }

    /// Take `code` now, on this server's clock (see [`LinkCodes::redeem_at`]).
    pub fn redeem(&self, key: &str, code: &str) -> bool {
        self.redeem_at(key, code, self.now_ms())
    }

    /// Take `code` at `now_ms` on this server's clock: true, once, for a
    /// code signed with `key`, made since this server started and less than
    /// a lifetime ago. A used, expired, wrong or malformed code is false.
    pub fn redeem_at(&self, key: &str, code: &str, now_ms: u64) -> bool {
        if code.len() != CODE_BYTES * 2 {
            return false;
        }
        let Some(bytes) = unhex(code) else {
            return false;
        };
        let (signed, tag) = bytes.split_at(NONCE_BYTES + 8);
        let Some(mut mac) = signer(key, LINK_PURPOSE) else {
            return false;
        };
        mac.update(signed);
        // Constant time: a wrong code takes as long to refuse whichever
        // byte is wrong.
        if mac.verify_slice(tag).is_err() {
            return false;
        }
        let mut nonce = [0u8; NONCE_BYTES];
        nonce.copy_from_slice(&signed[..NONCE_BYTES]);
        let mut made = [0u8; 8];
        made.copy_from_slice(&signed[NONCE_BYTES..]);
        let made_ms = u64::from_be_bytes(made);
        let expires_ms = made_ms.saturating_add(self.lifetime_ms);
        if made_ms < self.started_ms
            || made_ms > now_ms.saturating_add(CLOCK_SLACK_MS)
            || now_ms >= expires_ms
        {
            return false;
        }
        let mut used = self.used.lock().unwrap_or_else(|e| e.into_inner());
        // Expired codes are refused by their time: no need to remember them.
        used.retain(|_, expires| *expires > now_ms);
        if used.contains_key(&nonce) || used.len() >= MAX_USED {
            return false;
        }
        used.insert(nonce, expires_ms);
        true
    }
}

/// Now, in Unix milliseconds, by the computer's wall clock.
pub fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

// ----- Proof that a server holds the key -----

/// A new random value to ask a server to sign, as 64 hex digits; `None`
/// when the system has no random bytes.
pub fn new_proof_nonce() -> Option<String> {
    random::<PROOF_NONCE_BYTES>().map(|bytes| hex(&bytes))
}

/// The proof that whoever answers holds `key`: the signature of `nonce`
/// under a purpose of its own, as hex. `None` when `nonce` is not 64 hex
/// digits or there is no usable key.
///
/// Signing whatever a caller sends gives the caller nothing it can use as a
/// cookie or a code: those are signed under other purposes.
pub fn prove_key(key: &str, nonce: &str) -> Option<String> {
    let nonce = proof_nonce(nonce)?;
    let mut mac = signer(key, PROOF_PURPOSE)?;
    mac.update(&nonce);
    Some(hex(&mac.finalize().into_bytes()))
}

/// Whether `proof` is the proof for `nonce` under `key` (see
/// [`prove_key`]), compared in constant time.
pub fn proof_matches(key: &str, nonce: &str, proof: &str) -> bool {
    let (Some(nonce), Some(proof)) = (proof_nonce(nonce), unhex(proof)) else {
        return false;
    };
    let Some(mut mac) = signer(key, PROOF_PURPOSE) else {
        return false;
    };
    mac.update(&nonce);
    mac.verify_slice(&proof).is_ok()
}

/// The bytes of a nonce written as exactly [`PROOF_NONCE_BYTES`] bytes of hex.
fn proof_nonce(nonce: &str) -> Option<Vec<u8>> {
    (nonce.len() == PROOF_NONCE_BYTES * 2)
        .then(|| unhex(nonce))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Account, open_session, seal_session};

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const OTHER_KEY: &str = "fedcba9876543210fedcba9876543210";
    const NOW: u64 = 1_797_499_800;
    const NOW_MS: u64 = NOW * 1000;

    #[test]
    fn an_owner_cookie_is_signed_for_its_run_and_has_a_limit() {
        let run = OwnerRun::new();
        let value = run.seal(KEY, NOW).unwrap();
        assert!(run.is_valid(KEY, &value, NOW));
        assert!(run.is_valid(KEY, &value, NOW + OWNER_LIFETIME_SECS - 1));
        assert!(!run.is_valid(KEY, &value, NOW + OWNER_LIFETIME_SECS));
        // Another server home's key, a changed payload, junk, or no key.
        assert!(!run.is_valid(OTHER_KEY, &value, NOW));
        let (payload, tag) = value.split_once('.').unwrap();
        let text = String::from_utf8(unhex(payload).unwrap()).unwrap();
        let forged = text.replace(
            &format!("|{}", NOW + OWNER_LIFETIME_SECS),
            &format!("|{}", NOW + 10 * OWNER_LIFETIME_SECS),
        );
        let forged = hex(forged.as_bytes());
        assert!(!run.is_valid(KEY, &format!("{forged}.{tag}"), NOW));
        for junk in ["", ".", "zz.zz", "owner", &format!("{value}00")] {
            assert!(!run.is_valid(KEY, junk, NOW), "{junk}");
        }
        assert!(run.seal("short", NOW).is_none());
        assert!(!run.is_valid("", &value, NOW));
    }

    #[test]
    fn a_cookie_from_another_run_is_refused() {
        let first = OwnerRun::new();
        let value = first.seal(KEY, NOW).unwrap();
        // The same key, a new run: a server started again for the same
        // home, or whatever held its port while it was closed.
        let second = OwnerRun::new();
        assert!(!second.is_valid(KEY, &value, NOW));
        assert!(first.is_valid(KEY, &value, NOW));
        // An owner cookie of the earlier form, with no run id in it.
        let payload = format!("owner|{}", NOW + 60);
        let mut mac = signer(KEY, b"gradercraft-owner-cookie-v1\n").unwrap();
        mac.update(payload.as_bytes());
        let old = format!(
            "{}.{}",
            hex(payload.as_bytes()),
            hex(&mac.finalize().into_bytes())
        );
        assert!(!first.is_valid(KEY, &old, NOW));
    }

    #[test]
    fn revoking_ends_every_owner_cookie_of_the_run() {
        let run = OwnerRun::new();
        let before = run.seal(KEY, NOW).unwrap();
        assert!(run.revoke());
        assert!(!run.is_valid(KEY, &before, NOW));
        // A cookie made after works.
        let after = run.seal(KEY, NOW).unwrap();
        assert!(run.is_valid(KEY, &after, NOW));
    }

    #[test]
    fn a_session_cookie_and_an_owner_cookie_never_pass_for_each_other() {
        let run = OwnerRun::new();
        let account = Account {
            email: "ann@x.org".into(),
            generation: 1,
        };
        let session = seal_session(KEY, &account, NOW).unwrap();
        assert!(!run.is_valid(KEY, &session, NOW));
        let owner = run.seal(KEY, NOW).unwrap();
        assert!(open_session(KEY, &owner, NOW).is_none());
        // A code is neither.
        let code = new_link_code(KEY, NOW_MS).unwrap();
        assert!(!run.is_valid(KEY, &code, NOW));
        assert!(open_session(KEY, &code, NOW).is_none());
    }

    #[test]
    fn the_owner_cookie_is_a_session_cookie_with_the_safe_flags() {
        assert_eq!(
            owner_cookie("gradercraft_owner_8100", "v"),
            "gradercraft_owner_8100=v; Path=/; HttpOnly; SameSite=Strict"
        );
        assert_eq!(
            cleared_owner_cookie("gradercraft_owner_8100"),
            "gradercraft_owner_8100=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict"
        );
    }

    #[test]
    fn the_cookie_name_names_the_port() {
        let name = |host| owner_cookie_name(host);
        assert_eq!(name(Some("127.0.0.1:8100")), "gradercraft_owner_8100");
        assert_eq!(name(Some("localhost:5173")), "gradercraft_owner_5173");
        assert_eq!(name(Some("[::1]:8100")), "gradercraft_owner_8100");
        for portless in [
            None,
            Some("127.0.0.1"),
            Some("[::1]"),
            Some("::1"),
            Some("localhost:x"),
            Some("localhost:99999"),
            Some(""),
        ] {
            assert_eq!(name(portless), "gradercraft_owner", "{portless:?}");
        }
    }

    #[test]
    fn a_code_is_long_random_and_works_once() {
        let codes = LinkCodes::new(NOW_MS);
        let code = new_link_code(KEY, NOW_MS).unwrap();
        assert_eq!(code.len(), 144);
        assert_ne!(code, new_link_code(KEY, NOW_MS).unwrap());
        assert!(codes.redeem_at(KEY, &code, NOW_MS + 1));
        assert!(!codes.redeem_at(KEY, &code, NOW_MS + 2), "used");
        // A second code still works.
        let second = new_link_code(KEY, NOW_MS + 5).unwrap();
        assert!(codes.redeem_at(KEY, &second, NOW_MS + 6));
    }

    #[test]
    fn an_expired_wrong_or_earlier_code_is_refused() {
        let codes = LinkCodes::new(NOW_MS);
        let code = new_link_code(KEY, NOW_MS).unwrap();
        assert!(
            !codes.redeem_at(KEY, &code, NOW_MS + LINK_LIFETIME_MS),
            "expired"
        );
        let code = new_link_code(KEY, NOW_MS).unwrap();
        assert!(codes.redeem_at(KEY, &code, NOW_MS + LINK_LIFETIME_MS - 1));

        // A shorter lifetime, as a test clock would use.
        let quick = LinkCodes::with_lifetime(NOW_MS, 10);
        let code = new_link_code(KEY, NOW_MS).unwrap();
        assert!(!quick.redeem_at(KEY, &code, NOW_MS + 10));

        // Signed with another key, changed, made in the future or before
        // the server started, or not a code at all.
        let foreign = new_link_code(OTHER_KEY, NOW_MS).unwrap();
        assert!(!codes.redeem_at(KEY, &foreign, NOW_MS + 1));
        let mut changed = new_link_code(KEY, NOW_MS).unwrap();
        let last = if changed.ends_with('0') { "1" } else { "0" };
        changed.replace_range(changed.len() - 1.., last);
        assert!(!codes.redeem_at(KEY, &changed, NOW_MS + 1));
        let later = new_link_code(KEY, NOW_MS + CLOCK_SLACK_MS + 1000).unwrap();
        assert!(!codes.redeem_at(KEY, &later, NOW_MS));
        let restarted = LinkCodes::new(NOW_MS + 1);
        let before = new_link_code(KEY, NOW_MS).unwrap();
        assert!(!restarted.redeem_at(KEY, &before, NOW_MS + 2));
        for junk in ["", "abc", &"0".repeat(144), &"z".repeat(144)] {
            assert!(!codes.redeem_at(KEY, junk, NOW_MS + 1), "{junk}");
        }
    }

    #[test]
    fn used_codes_are_forgotten_once_they_would_have_expired() {
        let codes = LinkCodes::new(NOW_MS);
        let code = new_link_code(KEY, NOW_MS).unwrap();
        assert!(codes.redeem_at(KEY, &code, NOW_MS));
        let fresh = new_link_code(KEY, NOW_MS + LINK_LIFETIME_MS).unwrap();
        assert!(codes.redeem_at(KEY, &fresh, NOW_MS + LINK_LIFETIME_MS));
        assert_eq!(codes.used.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_code_clock_is_monotonic_and_ignores_the_wall_clock_after_start() {
        // A server that started when the computer's clock read an hour
        // earlier than it does now: the clock was set forward since.
        let hour = 60 * 60 * 1000;
        let started = unix_now_ms() - hour;
        let codes = LinkCodes::new(started);
        let now = codes.now_ms();
        assert!(now >= started && now < started + 10_000, "{now}");
        // A code made by the moved wall clock looks an hour early to the
        // server, which is not taken.
        let by_the_wall = new_link_code(KEY, unix_now_ms()).unwrap();
        assert!(!codes.redeem(KEY, &by_the_wall));
        // One made on the server's own clock works once, and stays used
        // whatever the wall clock does next.
        let code = new_link_code(KEY, codes.now_ms()).unwrap();
        assert!(codes.redeem(KEY, &code));
        assert!(!codes.redeem(KEY, &code));
        assert_eq!(codes.used.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_link_names_the_page_and_the_code() {
        assert_eq!(
            link("http://127.0.0.1:8100/", "ab"),
            "http://127.0.0.1:8100/auth/owner?code=ab"
        );
    }

    #[test]
    fn only_the_key_proves_the_key() {
        let nonce = new_proof_nonce().unwrap();
        assert_eq!(nonce.len(), PROOF_NONCE_BYTES * 2);
        assert_ne!(nonce, new_proof_nonce().unwrap());
        let proof = prove_key(KEY, &nonce).unwrap();
        assert!(proof_matches(KEY, &nonce, &proof));
        // Another key, another nonce, a changed proof, or junk.
        assert!(!proof_matches(OTHER_KEY, &nonce, &proof));
        assert!(!proof_matches(KEY, &new_proof_nonce().unwrap(), &proof));
        let wrong = prove_key(OTHER_KEY, &nonce).unwrap();
        assert!(!proof_matches(KEY, &nonce, &wrong));
        for junk in ["", "zz", &"0".repeat(64)] {
            assert!(!proof_matches(KEY, &nonce, junk), "{junk}");
        }
        // Only a nonce of the right shape is signed, and only with a key.
        assert!(prove_key(KEY, "abc").is_none());
        assert!(prove_key(KEY, &"z".repeat(64)).is_none());
        assert!(prove_key("short", &nonce).is_none());
        // A proof is not a cookie: other purposes.
        let run = OwnerRun::new();
        assert!(!run.is_valid(KEY, &format!("{nonce}.{proof}"), NOW));
    }
}
