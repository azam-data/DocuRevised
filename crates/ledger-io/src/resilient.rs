//! Saving when the disk, the folder or the file is not cooperating: what went
//! wrong is told apart ([`SaveKind`]), a file that is busy is retried, and if it
//! stays busy the work is saved as a copy and the caller is told where (P7-S4).

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ledger_model::Document;

use crate::{Extras, FileError, write_file};

/// The step of a save that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Creating the temporary file next to the target.
    CreateTemp,
    /// Writing and flushing it.
    WriteTemp,
    /// Copying the previous version to `.bak`.
    Backup,
    /// Renaming the temporary file over the target.
    Replace,
}

/// Why a save failed, in terms of what the user can do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveKind {
    /// The folder (or drive) does not allow writing: choose another place.
    ReadOnly,
    /// No space left: free some, or choose another drive. The old file is intact.
    DiskFull,
    /// Another program has the file open or is syncing it (OneDrive, a virus
    /// scanner, another Ledger): usually passes, so it is retried.
    Locked,
    /// The network drive went away or timed out: retried, then saved elsewhere.
    Network,
    Other,
}

impl SaveKind {
    /// A sentence for the user.
    pub fn explain(self) -> &'static str {
        match self {
            SaveKind::ReadOnly => "the folder does not allow saving (it is read-only, or you have no permission)",
            SaveKind::DiskFull => "the disk is full. The file on disk was not changed",
            SaveKind::Locked => "another program is using the file (a sync service such as OneDrive, or another window)",
            SaveKind::Network => "the network drive did not answer",
            SaveKind::Other => "the disk reported an error",
        }
    }

    fn retry(self) -> bool {
        matches!(self, SaveKind::Locked | SaveKind::Network)
    }
}

/// Tell what kind of failure `e` is, given the step it happened in.
pub fn classify(stage: Stage, e: &io::Error) -> SaveKind {
    let raw = e.raw_os_error();
    // Windows codes: 39 and 112 disk full, 32 sharing violation, 33 lock violation,
    // 19 write protected, 53 59 64 67 1203 1222 1231 network. Unix errno: 28 ENOSPC,
    // 30 EROFS, 16 EBUSY, 26 ETXTBSY, 100 to 104, 112, 113, 116 network.
    let win = cfg!(windows);
    let is = |unix: &[i32], windows: &[i32]| raw.is_some_and(|r| if win { windows.contains(&r) } else { unix.contains(&r) });
    if e.kind() == io::ErrorKind::StorageFull || is(&[28], &[39, 112]) {
        SaveKind::DiskFull
    } else if is(&[100, 101, 102, 103, 104, 112, 113, 116], &[53, 59, 64, 67, 1203, 1222, 1231]) {
        SaveKind::Network
    } else if e.kind() == io::ErrorKind::ReadOnlyFilesystem || is(&[30], &[19]) {
        SaveKind::ReadOnly
    } else if is(&[16, 26], &[32, 33]) {
        SaveKind::Locked
    } else if e.kind() == io::ErrorKind::PermissionDenied {
        // Could not even create a file: the folder is closed to us. Could create
        // one but not replace the target: something holds it.
        if stage == Stage::CreateTemp { SaveKind::ReadOnly } else { SaveKind::Locked }
    } else {
        SaveKind::Other
    }
}

/// Where a save ended up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// In the file asked for.
    InPlace,
    /// The file asked for stayed busy, so the work is in this copy instead.
    Copy { path: PathBuf, why: SaveKind },
}

/// How hard to try before saving a copy.
#[derive(Debug, Clone)]
pub struct SaveOptions {
    /// Waits between tries of a busy file; one try more than there are waits.
    pub retry_waits: Vec<Duration>,
    /// A folder on the local disk for copies when the file's own folder will not do.
    pub fallback_dir: Option<PathBuf>,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self { retry_waits: vec![Duration::from_millis(250), Duration::from_millis(750)], fallback_dir: None }
    }
}

/// Save to `path`; if the file is busy or the network drive is away, retry, then
/// save a copy (next to the file, or in `fallback_dir`) and say so in the result.
/// Other failures are returned for the caller to explain.
pub fn save_resilient(doc: &Document, path: &Path, extras: &Extras, opts: &SaveOptions) -> Result<Saved, FileError> {
    save_resilient_with(doc, path, extras, opts, &mut |_, _| Ok(()))
}

/// [`save_resilient`] with a hook called before each step, which can return an
/// error to simulate a failing disk (tests).
#[doc(hidden)]
pub fn save_resilient_with(
    doc: &Document,
    path: &Path,
    extras: &Extras,
    opts: &SaveOptions,
    inject: &mut dyn FnMut(Stage, &Path) -> io::Result<()>,
) -> Result<Saved, FileError> {
    let mut result = write_file(doc, path, None, extras, inject);
    for wait in &opts.retry_waits {
        match &result {
            Err(FileError::Save { kind, .. }) if kind.retry() => {
                std::thread::sleep(*wait);
                result = write_file(doc, path, None, extras, inject);
            }
            _ => break,
        }
    }
    let error = match result {
        Ok(()) => return Ok(Saved::InPlace),
        Err(e) => e,
    };
    let FileError::Save { kind, .. } = &error else { return Err(error) };
    let kind = *kind;
    if !kind.retry() {
        return Err(error);
    }
    // A busy file may still allow a new file beside it; a missing network drive will not.
    let mut candidates = Vec::new();
    if kind == SaveKind::Locked {
        candidates.push(copy_name(path, path.parent()));
    }
    if let Some(dir) = &opts.fallback_dir {
        let _ = std::fs::create_dir_all(dir);
        candidates.push(copy_name(path, Some(dir)));
    }
    for copy in candidates {
        if write_file(doc, &copy, None, extras, inject).is_ok() {
            return Ok(Saved::Copy { path: copy, why: kind });
        }
    }
    Err(error)
}

/// `report (Ledger copy).ldg`, or with a number if that exists, in `dir`.
fn copy_name(path: &Path, dir: Option<&Path>) -> PathBuf {
    let dir = dir.filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().map_or("ldg".to_string(), |e| e.to_string_lossy().into_owned());
    for n in 1.. {
        let tag = if n == 1 { String::new() } else { format!(" {n}") };
        let candidate = dir.join(format!("{stem} (Ledger copy{tag}).{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(code: i32) -> io::Error {
        io::Error::from_raw_os_error(code)
    }

    #[test]
    fn errors_are_told_apart() {
        let full = io::Error::from(io::ErrorKind::StorageFull);
        assert_eq!(classify(Stage::WriteTemp, &full), SaveKind::DiskFull);
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(classify(Stage::CreateTemp, &denied), SaveKind::ReadOnly, "cannot create a file at all");
        assert_eq!(classify(Stage::Replace, &denied), SaveKind::Locked, "created a file, cannot replace the old one");
        assert_eq!(classify(Stage::Backup, &denied), SaveKind::Locked);
        assert_eq!(classify(Stage::CreateTemp, &io::Error::from(io::ErrorKind::ReadOnlyFilesystem)), SaveKind::ReadOnly);
        assert_eq!(classify(Stage::WriteTemp, &io::Error::other("odd")), SaveKind::Other);
        if cfg!(windows) {
            assert_eq!(classify(Stage::Replace, &os(32)), SaveKind::Locked);
            assert_eq!(classify(Stage::WriteTemp, &os(112)), SaveKind::DiskFull);
            assert_eq!(classify(Stage::Replace, &os(64)), SaveKind::Network);
        } else {
            assert_eq!(classify(Stage::Replace, &os(16)), SaveKind::Locked);
            assert_eq!(classify(Stage::WriteTemp, &os(28)), SaveKind::DiskFull);
            assert_eq!(classify(Stage::Replace, &os(116)), SaveKind::Network);
            assert_eq!(classify(Stage::CreateTemp, &os(30)), SaveKind::ReadOnly);
        }
    }

    #[test]
    fn copy_names_do_not_clash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.ldg");
        let first = copy_name(&path, Some(dir.path()));
        assert_eq!(first.file_name().unwrap(), "report (Ledger copy).ldg");
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(copy_name(&path, Some(dir.path())).file_name().unwrap(), "report (Ledger copy 2).ldg");
    }
}
