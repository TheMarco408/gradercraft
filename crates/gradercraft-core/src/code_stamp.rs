//! Which build of GraderCraft a server runs, so a launcher can restart a
//! server left running from before an update.
//!
//! GraderCraft is one executable with the web app inside it, so the
//! fingerprint is that file's path, size and modification time. Any update
//! on disk changes it, and it costs one `stat`.

use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// The stamp of the running executable, or of the version when the
/// executable cannot be inspected.
pub fn code_stamp() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| stamp_of(&exe))
        .unwrap_or_else(|| short_hash(crate::VERSION.as_bytes()))
}

/// The stamp of one file: 16 hex digits.
pub fn stamp_of(path: &Path) -> Option<String> {
    let info = std::fs::metadata(path).ok()?;
    let modified = info
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let line = format!("{}\0{}\0{}\n", path.display(), info.len(), modified);
    Some(short_hash(line.as_bytes()))
}

fn short_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_file_changes_the_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("gradercraft");
        std::fs::write(&file, b"one").unwrap();
        let before = stamp_of(&file).unwrap();
        assert_eq!(before.len(), 16);
        std::fs::write(&file, b"one and more").unwrap();
        assert_ne!(stamp_of(&file).unwrap(), before);
    }

    #[test]
    fn a_missing_file_has_no_stamp() {
        assert!(stamp_of(Path::new("/no/such/gradercraft")).is_none());
    }
}
