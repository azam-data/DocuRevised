//! A lock file beside an open document, so a second Ledger can warn before it opens
//! the same file (P7-S4). The lock is an operating system file lock on
//! `.<name>.lock`, which the system drops when the program ends, even if it
//! crashes; a lock file left behind is never mistaken for an open document.

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Held while this program has the document open. Dropping it releases the lock.
#[derive(Debug)]
pub struct DocLock {
    file: File,
    path: PathBuf,
}

/// What [`acquire`] found.
#[derive(Debug)]
pub enum Acquired {
    /// This program now holds the lock (or no lock could be made, for example in a
    /// read-only folder; then there is nothing to warn about either).
    Held(Option<DocLock>),
    /// Another Ledger has it open. The text says who, as that program wrote it.
    InUse(String),
}

fn lock_path(doc: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(doc.file_name().unwrap_or_default());
    name.push(".lock");
    doc.with_file_name(name)
}

/// Who is writing the lock: `user on computer`.
fn who() -> String {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let user = var("USERNAME").or_else(|| var("USER")).unwrap_or_else(|| "someone".into());
    let host = var("COMPUTERNAME").or_else(|| var("HOSTNAME")).unwrap_or_else(|| "another computer".into());
    format!("{user} on {host}")
}

/// Take the lock for `doc`, or find out who has it.
pub fn acquire(doc: &Path) -> Acquired {
    let path = lock_path(doc);
    let Ok(mut file) = File::options().read(true).write(true).create(true).truncate(false).open(&path) else {
        return Acquired::Held(None);
    };
    if file.try_lock().is_err() {
        let text = fs::read_to_string(&path).unwrap_or_default();
        let text = text.lines().next().unwrap_or_default().trim();
        return Acquired::InUse(if text.is_empty() { "another program".into() } else { text.to_string() });
    }
    let _ = file.set_len(0);
    let _ = file.write_all(who().as_bytes());
    let _ = file.flush();
    Acquired::Held(Some(DocLock { file, path }))
}

impl Drop for DocLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_holder_is_told_who_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let doc = dir.path().join("report.ldg");
        let first = acquire(&doc);
        let Acquired::Held(Some(lock)) = first else { panic!("first holder gets the lock") };
        match acquire(&doc) {
            Acquired::InUse(who) => assert!(who.contains(" on "), "{who}"),
            other => panic!("second holder must be refused: {other:?}"),
        }
        drop(lock);
        assert!(matches!(acquire(&doc), Acquired::Held(Some(_))), "free again after the first closes");
        assert!(!lock_path(&doc).exists(), "no lock file is left behind");
    }

    #[test]
    fn a_lock_file_left_by_a_crash_does_not_block() {
        let dir = tempfile::tempdir().unwrap();
        let doc = dir.path().join("report.ldg");
        std::fs::write(lock_path(&doc), "ghost on nowhere").unwrap();
        assert!(matches!(acquire(&doc), Acquired::Held(Some(_))));
    }
}
