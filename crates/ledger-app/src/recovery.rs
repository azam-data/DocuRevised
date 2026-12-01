//! Recovery files: a copy of the unsaved document, kept in the user's own profile
//! folder so a crash or power cut loses at most a couple of minutes (no egui).
//!
//! Recovery files hold confidential figures, so they never go beside the document
//! (which may be on a shared drive): `%LOCALAPPDATA%\Ledger\recovery` on Windows.
//!
//! Per running instance there are three files in the folder, named by an id:
//! `<id>.ldg` (the document, written atomically), `<id>.meta` (when, which file,
//! title) and `<id>.lock` (held open and locked while the instance lives, so another
//! start can tell a crashed instance from one that is still running).

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ledger_model::Document;

/// A change that is not followed by another for this long is written.
pub const IDLE: Duration = Duration::from_secs(30);
/// Unsaved changes are written at least this often, however busy the user is.
pub const EVERY: Duration = Duration::from_secs(120);

const META_HEADER: &str = "ledger-recovery 1";

/// Ledger's own folder in the user's profile (`LEDGER_PROFILE_DIR` overrides it).
pub fn profile_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LEDGER_PROFILE_DIR") {
        return Some(PathBuf::from(dir));
    }
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join("Ledger"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|d| d.join("Library/Application Support/Ledger"))
    } else {
        var("XDG_STATE_HOME").or_else(|| var("HOME").map(|h| h.join(".local/state"))).map(|d| d.join("ledger"))
    }
}

pub fn recovery_dir(profile: &Path) -> PathBuf {
    profile.join("recovery")
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What the recovery file says about the document it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    /// Seconds since 1970 when the file was written.
    pub saved_at: u64,
    /// The file the document was opened from or saved to; `None` if never saved.
    pub original: Option<PathBuf>,
    pub title: String,
}

impl Meta {
    fn render(&self) -> String {
        let original = self.original.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let title = self.title.replace(['\n', '\r'], " ");
        format!("{META_HEADER}\n{}\n{}\n{title}\n", self.saved_at, original.replace(['\n', '\r'], " "))
    }

    fn parse(text: &str) -> Option<Meta> {
        let mut lines = text.lines();
        if lines.next()? != META_HEADER {
            return None;
        }
        let saved_at = lines.next()?.parse().ok()?;
        let original = lines.next().filter(|l| !l.is_empty()).map(PathBuf::from);
        let title = lines.next().unwrap_or_default().to_string();
        Some(Meta { saved_at, original, title })
    }
}

/// A recovery file left behind by an instance that is no longer running.
#[derive(Debug, Clone)]
pub struct Found {
    id: String,
    dir: PathBuf,
    pub meta: Meta,
}

impl Found {
    fn file(&self, ext: &str) -> PathBuf {
        self.dir.join(format!("{}.{ext}", self.id))
    }

    /// Read the recovered document.
    pub fn load(&self) -> Result<Document, ledger_io::FileError> {
        Ok(ledger_io::open_exact(&self.file("ldg"))?.doc)
    }

    /// Delete the recovery file.
    pub fn discard(&self) {
        remove_all(&self.dir, &self.id);
    }
}

fn remove_all(dir: &Path, id: &str) {
    for ext in ["ldg", "ldg.bak", "meta", "lock"] {
        let _ = fs::remove_file(dir.join(format!("{id}.{ext}")));
    }
}

/// Recovery files of instances that are gone, newest first. Files that cannot be
/// read are left alone and not offered.
pub fn scan(profile: &Path) -> Vec<Found> {
    let dir = recovery_dir(profile);
    let Ok(entries) = fs::read_dir(&dir) else { return vec![] };
    let mut found: Vec<Found> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".meta")?.to_string();
            if is_running(&dir, &id) || !dir.join(format!("{id}.ldg")).is_file() {
                return None;
            }
            let meta = Meta::parse(&fs::read_to_string(e.path()).ok()?)?;
            Some(Found { id, dir: dir.clone(), meta })
        })
        .collect();
    found.sort_by(|a, b| b.meta.saved_at.cmp(&a.meta.saved_at).then_with(|| b.id.cmp(&a.id)));
    found
}

/// True while another instance holds the lock of recovery file `id`.
fn is_running(dir: &Path, id: &str) -> bool {
    match File::options().read(true).write(true).open(dir.join(format!("{id}.lock"))) {
        Ok(file) => file.try_lock().is_err(),
        Err(_) => false,
    }
}

enum Job {
    Write(Box<Document>, Meta),
    Delete,
}

/// Writes this instance's recovery file on a worker thread, so typing never waits
/// for the disk. Jobs are carried out in the order they were sent.
pub struct Writer {
    tx: Option<Sender<Job>>,
    worker: Option<JoinHandle<()>>,
    /// Held for as long as the instance lives; see the module note.
    _lock: File,
    /// Something is on disk that [`Writer::delete`] would remove.
    pub has_file: bool,
}

impl Writer {
    pub fn new(profile: &Path) -> io::Result<Writer> {
        let dir = recovery_dir(profile);
        fs::create_dir_all(&dir)?;
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = format!("{}-{}-{n}", unix_now(), std::process::id());
        let lock = File::options().create(true).truncate(true).write(true).open(dir.join(format!("{id}.lock")))?;
        lock.try_lock().map_err(|e| io::Error::other(e.to_string()))?;
        let (tx, rx) = mpsc::channel::<Job>();
        let worker = std::thread::Builder::new().name("ledger-recovery".into()).spawn(move || {
            let ldg = dir.join(format!("{id}.ldg"));
            let meta_path = dir.join(format!("{id}.meta"));
            for job in rx {
                match job {
                    Job::Write(doc, meta) => {
                        // The document first: a meta file without a document is ignored,
                        // a document without a meta file is never offered.
                        if ledger_io::save(&doc, &ldg).is_ok() {
                            let _ = fs::remove_file(dir.join(format!("{id}.ldg.bak")));
                            let tmp = dir.join(format!("{id}.meta.tmp"));
                            let wrote = File::create(&tmp).and_then(|mut f| f.write_all(meta.render().as_bytes()));
                            if wrote.is_ok() {
                                let _ = fs::rename(&tmp, &meta_path);
                            }
                        }
                    }
                    Job::Delete => {
                        for ext in ["ldg", "ldg.bak", "meta", "meta.tmp"] {
                            let _ = fs::remove_file(dir.join(format!("{id}.{ext}")));
                        }
                    }
                }
            }
            // Clean exit of the app: the lock file goes too.
            let _ = fs::remove_file(dir.join(format!("{id}.lock")));
        })?;
        Ok(Writer { tx: Some(tx), worker: Some(worker), _lock: lock, has_file: false })
    }

    /// Queue a write of `doc`.
    pub fn write(&mut self, doc: &Document, original: Option<&Path>) {
        let meta = Meta { saved_at: unix_now(), original: original.map(Path::to_path_buf), title: doc.meta.title.clone() };
        if let Some(tx) = &self.tx {
            let _ = tx.send(Job::Write(Box::new(doc.clone()), meta));
        }
        self.has_file = true;
    }

    /// Queue removal of the recovery file (the document is saved or closed).
    pub fn delete(&mut self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Job::Delete);
        }
        self.has_file = false;
    }

    /// Clean exit: remove the recovery file and wait for the worker.
    pub fn finish(&mut self) {
        self.delete();
        self.tx = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }

    /// Wait until everything queued is on disk (tests).
    pub fn flush(&mut self) {
        // Closing the channel ends the worker; a new one is not needed afterwards.
        self.tx = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// What the app should do about the recovery file now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Write,
    Delete,
}

/// When to write: after [`IDLE`] without changes, or [`EVERY`] after the first
/// unwritten change. Pure, so it is tested with made-up instants.
#[derive(Debug, Default)]
pub struct Schedule {
    seen: Option<u64>,
    last_change: Option<Instant>,
    unwritten_since: Option<Instant>,
}

impl Schedule {
    /// `revision` changes with every edit; `dirty` is the unsaved-changes flag;
    /// `has_file` says whether a recovery file exists.
    pub fn tick(&mut self, now: Instant, revision: u64, dirty: bool, has_file: bool) -> Step {
        if self.seen != Some(revision) {
            self.seen = Some(revision);
            if dirty {
                self.last_change = Some(now);
                self.unwritten_since.get_or_insert(now);
            }
        }
        if !dirty {
            self.unwritten_since = None;
            return if has_file { Step::Delete } else { Step::Nothing };
        }
        let (Some(changed), Some(since)) = (self.last_change, self.unwritten_since) else { return Step::Nothing };
        if now.duration_since(changed) >= IDLE || now.duration_since(since) >= EVERY {
            self.unwritten_since = None;
            return Step::Write;
        }
        Step::Nothing
    }

    /// True while a change waits to be written (the app keeps repainting to check).
    pub fn pending(&self) -> bool {
        self.unwritten_since.is_some()
    }
}

/// "12 minutes ago" for the Restore dialog.
pub fn ago(seconds: u64) -> String {
    let unit = |n: u64, name: &str| format!("{n} {name}{} ago", if n == 1 { "" } else { "s" });
    match seconds {
        0..=44 => "moments ago".to_string(),
        45..=3_599 => unit((seconds + 30) / 60, "minute"),
        3_600..=86_399 => unit(seconds / 3_600, "hour"),
        _ => unit(seconds / 86_400, "day"),
    }
}

/// The time of a recovery file, "2026-12-01 14:32 UTC", plus how long ago.
pub fn describe(meta: &Meta) -> String {
    let at = chrono::DateTime::<chrono::Utc>::from(UNIX_EPOCH + Duration::from_secs(meta.saved_at));
    let when = at.format("%Y-%m-%d %H:%M UTC");
    format!("{} ({when})", ago(unix_now().saturating_sub(meta.saved_at)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn writes_after_idle() {
        let t0 = Instant::now();
        let mut s = Schedule::default();
        assert_eq!(s.tick(t0, 1, true, false), Step::Nothing);
        assert_eq!(s.tick(t0 + secs(29), 1, true, false), Step::Nothing);
        assert_eq!(s.tick(t0 + secs(30), 1, true, false), Step::Write);
        // Written: nothing more until the next change.
        assert_eq!(s.tick(t0 + secs(200), 1, true, true), Step::Nothing);
        assert!(!s.pending());
    }

    #[test]
    fn writes_every_two_minutes_when_busy() {
        let t0 = Instant::now();
        let mut s = Schedule::default();
        let mut rev = 1;
        let mut first_write = None;
        for second in 0..=130 {
            rev += 1; // an edit every second: never idle
            if s.tick(t0 + secs(second), rev, true, false) == Step::Write {
                first_write = Some(second);
                break;
            }
        }
        assert_eq!(first_write, Some(120));
    }

    #[test]
    fn deletes_when_saved() {
        let t0 = Instant::now();
        let mut s = Schedule::default();
        s.tick(t0, 1, true, false);
        assert_eq!(s.tick(t0 + secs(31), 1, true, false), Step::Write);
        assert_eq!(s.tick(t0 + secs(40), 2, false, true), Step::Delete);
        assert_eq!(s.tick(t0 + secs(41), 2, false, false), Step::Nothing);
    }

    #[test]
    fn clean_document_never_writes() {
        let t0 = Instant::now();
        let mut s = Schedule::default();
        assert_eq!(s.tick(t0, 0, false, false), Step::Nothing);
        assert_eq!(s.tick(t0 + secs(500), 0, false, false), Step::Nothing);
    }

    #[test]
    fn meta_round_trip() {
        let m = Meta { saved_at: 1_700_000_000, original: Some(PathBuf::from("/a/b c.ldg")), title: "Board memo".into() };
        assert_eq!(Meta::parse(&m.render()), Some(m));
        let m = Meta { saved_at: 5, original: None, title: String::new() };
        assert_eq!(Meta::parse(&m.render()), Some(m));
        assert_eq!(Meta::parse("something else"), None);
    }

    #[test]
    fn ago_text() {
        assert_eq!(ago(10), "moments ago");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(12 * 60), "12 minutes ago");
        assert_eq!(ago(3 * 3600), "3 hours ago");
        assert_eq!(ago(2 * 86_400), "2 days ago");
    }
}
