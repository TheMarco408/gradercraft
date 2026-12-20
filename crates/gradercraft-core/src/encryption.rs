//! Files encrypted with a passphrase: course copies use it.
//!
//! The layout is a magic line, a one-line JSON header, then chunks of a
//! 4-byte big-endian length and that many bytes sealed with AES-256-GCM. The
//! key comes from the passphrase with PBKDF2-HMAC-SHA-256 and a random salt.
//! Each chunk authenticates the header, its own place and whether it is the
//! last one, so a file that was cut short, extended, reordered or changed
//! anywhere is refused.

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

const MAGIC: &[u8] = b"OGENC1\n";
const KDF: &str = "pbkdf2-hmac-sha256";
const CIPHER: &str = "aes-256-gcm";
const ITERATIONS: u32 = 600_000;
const CHUNK: usize = 1024 * 1024;
const TAG: usize = 16;
/// The longest header line read.
const HEADER_LIMIT: usize = 4096;
/// A header comes from a file anyone may have made: more than this is
/// refused instead of keeping the computer busy or filling its memory.
const MOST_ITERATIONS: u32 = 10_000_000;
const LARGEST_CHUNK: usize = 64 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum EncryptionError {
    /// The file does not start as an encrypted file, or its header is not
    /// one this version can read.
    #[error("the file is not an encrypted file this version can read")]
    Unreadable,
    /// The two cannot be told apart.
    #[error("wrong passphrase, or the file has been damaged or changed")]
    Refused,
    #[error("a passphrase is needed")]
    NoPassphrase,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Fields in alphabetical order: the order they are written in.
#[derive(Serialize, Deserialize)]
struct Header {
    chunk_size: usize,
    cipher: String,
    iterations: u32,
    kdf: String,
    nonce_prefix: String,
    salt: String,
}

/// Seals and opens the chunks of one file.
struct Chunks {
    cipher: Aes256Gcm,
    header: Vec<u8>,
    prefix: [u8; 4],
    index: u64,
}

impl Chunks {
    fn new(
        passphrase: &str,
        header: Vec<u8>,
        salt: &[u8],
        prefix: [u8; 4],
        iterations: u32,
    ) -> Result<Self, EncryptionError> {
        if passphrase.is_empty() {
            return Err(EncryptionError::NoPassphrase);
        }
        let mut key = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, iterations, &mut key);
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| EncryptionError::Unreadable)?;
        Ok(Self {
            cipher,
            header,
            prefix,
            index: 0,
        })
    }

    fn nonce(&self) -> [u8; 12] {
        let mut nonce = [0u8; 12];
        nonce[..4].copy_from_slice(&self.prefix);
        nonce[4..].copy_from_slice(&self.index.to_be_bytes());
        nonce
    }

    fn authenticated(&self, last: bool) -> Vec<u8> {
        let mut aad = self.header.clone();
        aad.extend_from_slice(&self.index.to_be_bytes());
        aad.push(u8::from(last));
        aad
    }

    fn seal(&mut self, plain: &[u8], last: bool) -> std::io::Result<Vec<u8>> {
        let payload = Payload {
            msg: plain,
            aad: &self.authenticated(last),
        };
        let sealed = self
            .cipher
            .encrypt(&Nonce::from(self.nonce()), payload)
            .map_err(|_| std::io::Error::other("the file could not be encrypted"))?;
        self.index += 1;
        Ok(sealed)
    }

    fn open(&mut self, sealed: &[u8], last: bool) -> Result<Vec<u8>, EncryptionError> {
        let payload = Payload {
            msg: sealed,
            aad: &self.authenticated(last),
        };
        let plain = self
            .cipher
            .decrypt(&Nonce::from(self.nonce()), payload)
            .map_err(|_| EncryptionError::Refused)?;
        self.index += 1;
        Ok(plain)
    }
}

/// Encrypts what is written to it. Without [`Encryptor::finish`] the file has
/// no last chunk, so it can never be opened.
pub struct Encryptor<W: Write> {
    out: W,
    chunks: Chunks,
    waiting: Vec<u8>,
}

impl<W: Write> Encryptor<W> {
    pub fn new(out: W, passphrase: &str) -> Result<Self, EncryptionError> {
        Self::with_iterations(out, passphrase, ITERATIONS)
    }

    fn with_iterations(
        mut out: W,
        passphrase: &str,
        iterations: u32,
    ) -> Result<Self, EncryptionError> {
        let (mut salt, mut prefix) = ([0u8; 16], [0u8; 4]);
        getrandom::fill(&mut salt).map_err(std::io::Error::other)?;
        getrandom::fill(&mut prefix).map_err(std::io::Error::other)?;
        let header = serde_json::to_vec(&Header {
            chunk_size: CHUNK,
            cipher: CIPHER.into(),
            iterations,
            kdf: KDF.into(),
            nonce_prefix: BASE64.encode(prefix),
            salt: BASE64.encode(salt),
        })
        .map_err(std::io::Error::other)?;
        let chunks = Chunks::new(passphrase, header, &salt, prefix, iterations)?;
        out.write_all(MAGIC)?;
        out.write_all(&chunks.header)?;
        out.write_all(b"\n")?;
        Ok(Self {
            out,
            chunks,
            waiting: Vec::with_capacity(CHUNK),
        })
    }

    fn write_chunk(&mut self, last: bool) -> std::io::Result<()> {
        let sealed = self.chunks.seal(&self.waiting, last)?;
        self.out.write_all(&(sealed.len() as u32).to_be_bytes())?;
        self.out.write_all(&sealed)?;
        self.waiting.clear();
        Ok(())
    }

    /// Write the last chunk and hand back what was written to.
    pub fn finish(mut self) -> std::io::Result<W> {
        self.write_chunk(true)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

impl<W: Write> Write for Encryptor<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        // A full chunk is written only once more follows: the last one is
        // sealed differently.
        if self.waiting.len() == CHUNK {
            self.write_chunk(false)?;
        }
        let taken = buf.len().min(CHUNK - self.waiting.len());
        self.waiting.extend_from_slice(&buf[..taken]);
        Ok(taken)
    }

    /// Chunks have a fixed size, so nothing is written early.
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Whether a file is encrypted.
pub fn is_encrypted(path: &Path) -> std::io::Result<bool> {
    let mut start = Vec::new();
    std::fs::File::open(path)?
        .take(MAGIC.len() as u64)
        .read_to_end(&mut start)?;
    Ok(start == MAGIC)
}

/// A lasting id for one encrypted file, readable without its passphrase: two
/// files never share it, since the header holds a random salt.
pub fn file_id(path: &Path) -> Result<String, EncryptionError> {
    let mut file = std::io::BufReader::new(std::fs::File::open(path)?);
    let header = read_header(&mut file)?.0;
    let digest = Sha256::digest(&header);
    Ok(digest.iter().take(16).map(|b| format!("{b:02x}")).collect())
}

struct Checked {
    salt: Vec<u8>,
    prefix: [u8; 4],
    iterations: u32,
    chunk: usize,
}

/// The header's bytes (which every chunk authenticates) and what it says.
fn read_header(file: &mut impl Read) -> Result<(Vec<u8>, Checked), EncryptionError> {
    let mut magic = [0u8; MAGIC.len()];
    file.read_exact(&mut magic)
        .map_err(|_| EncryptionError::Unreadable)?;
    if magic != MAGIC {
        return Err(EncryptionError::Unreadable);
    }
    let mut line = Vec::new();
    loop {
        let mut byte = [0u8; 1];
        file.read_exact(&mut byte)
            .map_err(|_| EncryptionError::Unreadable)?;
        if byte[0] == b'\n' {
            break;
        }
        line.push(byte[0]);
        if line.len() > HEADER_LIMIT {
            return Err(EncryptionError::Unreadable);
        }
    }
    let header: Header = serde_json::from_slice(&line).map_err(|_| EncryptionError::Unreadable)?;
    let decoded = |text: &str| BASE64.decode(text).map_err(|_| EncryptionError::Unreadable);
    let salt = decoded(&header.salt)?;
    let prefix = decoded(&header.nonce_prefix)?
        .try_into()
        .map_err(|_| EncryptionError::Unreadable)?;
    let sound = header.kdf == KDF
        && header.cipher == CIPHER
        && salt.len() >= 16
        && (1..=MOST_ITERATIONS).contains(&header.iterations)
        && (1..=LARGEST_CHUNK).contains(&header.chunk_size);
    if !sound {
        return Err(EncryptionError::Unreadable);
    }
    let checked = Checked {
        salt,
        prefix,
        iterations: header.iterations,
        chunk: header.chunk_size,
    };
    Ok((line, checked))
}

/// Decrypt `file` into `out`. What is in `out` counts only when this
/// succeeds: the caller discards it on any error.
pub fn decrypt(
    mut file: impl Read,
    out: &mut impl Write,
    passphrase: &str,
) -> Result<(), EncryptionError> {
    let (line, header) = read_header(&mut file)?;
    let mut chunks = Chunks::new(
        passphrase,
        line,
        &header.salt,
        header.prefix,
        header.iterations,
    )?;
    // One chunk is read ahead: the last one is the one nothing follows.
    let mut current = read_chunk(&mut file, header.chunk)?.ok_or(EncryptionError::Refused)?;
    loop {
        let following = read_chunk(&mut file, header.chunk)?;
        out.write_all(&chunks.open(&current, following.is_none())?)?;
        match following {
            Some(next) => current = next,
            None => return Ok(()),
        }
    }
}

/// The next chunk, or `None` at the end of the file.
fn read_chunk(file: &mut impl Read, size: usize) -> Result<Option<Vec<u8>>, EncryptionError> {
    let mut length = Vec::with_capacity(4);
    file.by_ref().take(4).read_to_end(&mut length)?;
    if length.is_empty() {
        return Ok(None);
    }
    let length: [u8; 4] = length.try_into().map_err(|_| EncryptionError::Refused)?;
    let length = u32::from_be_bytes(length) as usize;
    if !(TAG..=size + TAG).contains(&length) {
        return Err(EncryptionError::Refused);
    }
    let mut sealed = Vec::with_capacity(length);
    file.by_ref().take(length as u64).read_to_end(&mut sealed)?;
    if sealed.len() != length {
        return Err(EncryptionError::Refused);
    }
    Ok(Some(sealed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sealed(plain: &[u8]) -> Vec<u8> {
        let mut file = Encryptor::with_iterations(Vec::new(), "open sesame", 2).unwrap();
        file.write_all(plain).unwrap();
        file.finish().unwrap()
    }

    fn opened(file: &[u8], passphrase: &str) -> Result<Vec<u8>, EncryptionError> {
        let mut out = Vec::new();
        decrypt(file, &mut out, passphrase)?;
        Ok(out)
    }

    /// Where the chunks start.
    fn body(file: &[u8]) -> usize {
        MAGIC.len()
            + file[MAGIC.len()..]
                .iter()
                .position(|b| *b == b'\n')
                .unwrap()
            + 1
    }

    #[test]
    fn what_is_encrypted_opens_again_at_every_size() {
        for size in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK, 2 * CHUNK + 7] {
            let plain: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
            let file = sealed(&plain);
            assert!(opened(&file, "open sesame").unwrap() == plain, "{size}");
        }
    }

    #[test]
    fn a_wrong_or_empty_passphrase_is_refused() {
        let file = sealed(b"grades");
        assert!(matches!(
            opened(&file, "open sesame "),
            Err(EncryptionError::Refused)
        ));
        assert!(matches!(
            opened(&file, ""),
            Err(EncryptionError::NoPassphrase)
        ));
        assert!(matches!(
            Encryptor::new(Vec::new(), ""),
            Err(EncryptionError::NoPassphrase)
        ));
    }

    #[test]
    fn any_change_to_the_file_is_refused() {
        let file = sealed(b"Quiz 3: 9/10");
        for at in 0..file.len() {
            let mut changed = file.clone();
            changed[at] ^= 1;
            assert!(opened(&changed, "open sesame").is_err(), "byte {at}");
        }
    }

    #[test]
    fn a_cut_extended_or_reordered_file_is_refused() {
        let file = sealed(&vec![7u8; 2 * CHUNK + 5]);
        let start = body(&file);
        let whole = 4 + CHUNK + TAG;
        // Cut at a chunk's end, and inside one.
        for end in [start, start + whole, start + 2 * whole, file.len() - 1] {
            assert!(opened(&file[..end], "open sesame").is_err());
        }
        let mut longer = file.clone();
        longer.extend_from_slice(b"more");
        assert!(opened(&longer, "open sesame").is_err());
        let mut swapped = file[..start].to_vec();
        swapped.extend_from_slice(&file[start + whole..start + 2 * whole]);
        swapped.extend_from_slice(&file[start..start + whole]);
        swapped.extend_from_slice(&file[start + 2 * whole..]);
        assert!(opened(&swapped, "open sesame").is_err());
    }

    #[test]
    fn a_header_that_would_overload_the_computer_is_refused() {
        let file = sealed(b"x");
        let text = String::from_utf8_lossy(&file[MAGIC.len()..body(&file) - 1]).into_owned();
        for (from, to) in [
            ("\"iterations\":2", "\"iterations\":4000000000"),
            ("\"iterations\":2", "\"iterations\":0"),
            ("\"chunk_size\":1048576", "\"chunk_size\":4000000000"),
            ("aes-256-gcm", "none"),
        ] {
            assert!(text.contains(from));
            let mut changed = MAGIC.to_vec();
            changed.extend_from_slice(text.replace(from, to).as_bytes());
            changed.push(b'\n');
            assert!(matches!(
                opened(&changed, "open sesame"),
                Err(EncryptionError::Unreadable)
            ));
        }
    }

    /// Made with Node's `crypto`, so the layout is checked against another
    /// implementation.
    #[test]
    fn a_file_from_another_implementation_opens() {
        let file = BASE64.decode(FIXTURE).unwrap();
        assert_eq!(opened(&file, "correct horse é").unwrap(), b"hello course");
    }

    const FIXTURE: &str = "T0dFTkMxCnsiY2h1bmtfc2l6ZSI6OCwiY2lwaGVyIjoiYWVzLTI1Ni1nY20iLCJpdGVyYXRpb25z\
         IjoxMDAwLCJrZGYiOiJwYmtkZjItaG1hYy1zaGEyNTYiLCJub25jZV9wcmVmaXgiOiJvYkxEMUE9\
         PSIsInNhbHQiOiJBQUVDQXdRRkJnY0lDUW9MREEwT0R3PT0ifQoAAAAYADzhAZ2NtRs+mdhUFBcA\
         /g1TIyiEv+VTAAAAFJDRBZnOLMF9IH+6H47TPhNRwzN3";

    #[test]
    fn files_are_told_apart_by_their_id() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two, plain) = (
            dir.path().join("1"),
            dir.path().join("2"),
            dir.path().join("3"),
        );
        std::fs::write(&one, sealed(b"same")).unwrap();
        std::fs::write(&two, sealed(b"same")).unwrap();
        std::fs::write(&plain, b"PK").unwrap();
        assert!(is_encrypted(&one).unwrap() && !is_encrypted(&plain).unwrap());
        assert_eq!(file_id(&one).unwrap(), file_id(&one).unwrap());
        assert_ne!(file_id(&one).unwrap(), file_id(&two).unwrap());
        assert!(file_id(&plain).is_err());
    }
}
