//! Opening and saving files for a [`Session`]: locks, damaged files, newer-version
//! files, recovered documents and failing disks (P1-S1, P7).

use std::path::{Path, PathBuf};

use ledger_calc::Calc;
use ledger_io::FileError;
use ledger_model::{Document, History};

use super::{NeedsName, Notice, Session, UNTITLED, next_revision, with_ldg_extension};

impl Session {
    // ---- Files ---------------------------------------------------------

    /// Replace the session with a new, empty document.
    pub fn new_document(&mut self) {
        *self = Self { zoom: self.zoom, show_formulas: self.show_formulas, fallback_dir: self.fallback_dir.clone(), ..Self::default() };
    }

    /// Replace the session with `doc`, unsaved (used for the sample document).
    pub fn replace_with(&mut self, doc: Document) {
        *self = Self { zoom: self.zoom, show_formulas: self.show_formulas, fallback_dir: self.fallback_dir.clone(), ..Self::with_document(doc) };
    }

    /// Replace the session with the Word file at `path`, as an unsaved new
    /// document. Gives the import report.
    pub fn import_docx(&mut self, path: &Path) -> Result<Vec<String>, FileError> {
        let imported = ledger_io::docx_import::import(path)?;
        self.replace_with(imported.doc);
        // Nothing on disk holds it yet.
        self.saved = Document::default();
        self.dirty = true;
        Ok(imported.report)
    }

    /// An HTML template as a new document (P12-S5).
    pub fn import_html(&mut self, path: &Path) -> Result<Vec<String>, FileError> {
        let imported = ledger_io::html_import::import(path)?;
        self.replace_with(imported.doc);
        self.saved = Document::default();
        self.dirty = true;
        Ok(imported.report)
    }

    pub fn open(&mut self, path: &Path) -> Result<(), FileError> {
        self.open_with(path, false, false)
    }

    /// Open a file that another Ledger window has open: to look at only
    /// (`read_only`, saving asks for a new name) or to change anyway.
    pub fn open_anyway(&mut self, path: &Path, read_only: bool) -> Result<(), FileError> {
        self.open_with(path, true, read_only)
    }

    fn open_with(&mut self, path: &Path, ignore_lock: bool, read_only: bool) -> Result<(), FileError> {
        use ledger_io::lock::{Acquired, acquire};
        if self.path.as_deref() == Some(path) {
            self.lock = None; // our own lock on this file must not stop us opening it again
        }
        let lock = if ignore_lock {
            None
        } else {
            match acquire(path) {
                Acquired::Held(lock) => lock,
                Acquired::InUse(who) => {
                    self.in_use = Some((path.to_path_buf(), who.clone()));
                    return Err(FileError::InUse(who));
                }
            }
        };
        let opened = match ledger_io::open_exact(path) {
            Ok(o) => o,
            Err(e) => {
                // Damaged, with a good backup next to it: the app offers to open that.
                let backup = ledger_io::backup_path(path);
                if matches!(e, FileError::Corrupt(_)) && ledger_io::open_exact(&backup).is_ok() {
                    self.damaged = Some(path.to_path_buf());
                }
                return Err(e);
            }
        };
        let notice = opened.from_newer.then(|| {
            Notice::Info(
                "This file was made by a newer version of Ledger. What this version does not know is kept when you save."
                    .into(),
            )
        });
        self.load(opened, path, lock, notice);
        self.read_only = read_only;
        if !read_only && self.doc.sources.values().any(|s| s.on_open) {
            self.open_report = Some(self.refresh_data());
        }
        if read_only {
            self.notice = Some(Notice::Info("Another Ledger window has this file open. This one is read-only; use Save As to keep changes.".into()));
        }
        Ok(())
    }

    /// Open the `.bak` of a damaged file, as unsaved changes to `path`: saving repairs the file.
    pub fn open_backup(&mut self, path: &Path) -> Result<(), FileError> {
        let opened = ledger_io::open_exact(&ledger_io::backup_path(path))?;
        let notice = Notice::Error(
            "The file was damaged, so the previous version was opened from its backup. Save to repair it.".into(),
        );
        let lock = match ledger_io::lock::acquire(path) {
            ledger_io::lock::Acquired::Held(l) => l,
            ledger_io::lock::Acquired::InUse(_) => None,
        };
        self.load(opened, path, lock, Some(notice));
        self.dirty = true;
        Ok(())
    }

    fn load(&mut self, opened: ledger_io::Opened, path: &Path, lock: Option<ledger_io::lock::DocLock>, notice: Option<Notice>) {
        let revision = next_revision();
        *self = Self {
            open_report: None,
            calc: Calc::new(&opened.doc),
            painter: self.painter,
            cell_painter: self.cell_painter.take(),
            pen: self.pen,
            saved: opened.doc.clone(),
            doc: opened.doc,
            history: History::default(),
            path: Some(path.to_path_buf()),
            dirty: false,
            extras: opened.extras,
            damaged: None,
            lock,
            in_use: None,
            save_problem: None,
            fallback_dir: self.fallback_dir.clone(),
            save_hook: self.save_hook.take(),
            revision,
            first_revision: revision,
            read_only: false,
            zoom: self.zoom,
            notice,
            typing: None,
            show_formulas: self.show_formulas,
        };
    }

    /// Open a document recovered after a crash: unsaved, from `original` (saving
    /// writes there) or from no file (Save As asks for a name).
    pub fn restore(&mut self, doc: Document, original: Option<PathBuf>) {
        self.replace_with(doc);
        self.path = original;
        // Different from anything on disk, so edits and undo keep it "unsaved".
        self.saved = Document::new(UNTITLED);
        self.dirty = true;
        self.notice = Some(Notice::Info("Recovered the unsaved changes. Save to keep them.".into()));
    }

    /// Save to the current path. Returns `Err(NeedsName)` when Save As is needed instead.
    pub fn save(&mut self) -> Result<Result<(), FileError>, NeedsName> {
        if self.read_only {
            return Err(NeedsName::ReadOnly);
        }
        let Some(path) = self.path.clone() else {
            return Err(NeedsName::NeverSaved);
        };
        Ok(self.write(&path))
    }

    /// Save to `path` (adding `.ldg` if it has no extension) and make it the current file.
    pub fn save_as(&mut self, path: &Path) -> Result<(), FileError> {
        let path = with_ldg_extension(path);
        self.write(&path)?;
        // Now this is the open file: release the old lock, take one for the new name.
        self.lock = None;
        if let ledger_io::lock::Acquired::Held(lock) = ledger_io::lock::acquire(&path) {
            self.lock = lock;
        }
        self.path = Some(path);
        self.read_only = false;
        Ok(())
    }

    fn write(&mut self, path: &Path) -> Result<(), FileError> {
        use ledger_io::{SaveKind, SaveOptions, Saved};
        self.typing = None;
        self.save_problem = None;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let opts = SaveOptions { fallback_dir: self.fallback_dir.clone(), ..SaveOptions::default() };
        let mut hook = self.save_hook.take();
        let saved = ledger_io::save_resilient_with(&self.doc, path, &self.extras, &opts, &mut |stage, p| match &mut hook {
            Some(h) => h(stage, p),
            None => Ok(()),
        });
        self.save_hook = hook;
        match saved {
            Ok(Saved::InPlace) => {
                self.saved = self.doc.clone();
                self.dirty = false;
                self.notice = Some(Notice::Info(format!("Saved {name}")));
                Ok(())
            }
            Ok(Saved::Copy { path: copy, why }) => {
                // The work is safe, but the file is not updated: stay "unsaved".
                self.notice = Some(Notice::Error(format!(
                    "Could not save {name}: {}. Your work is saved as {}. Close the other program and save again, or keep working from the copy.",
                    why.explain(),
                    copy.display()
                )));
                Ok(())
            }
            Err(e) => {
                let hint = match &e {
                    FileError::Save { kind: SaveKind::ReadOnly, .. } => " Choose another place with Save As.",
                    FileError::Save { kind: SaveKind::DiskFull, .. } => " Free some space, or save to another drive with Save As.",
                    _ => "",
                };
                if let FileError::Save { kind, .. } = &e {
                    self.save_problem = Some(*kind);
                }
                self.notice = Some(Notice::Error(format!("Could not save {name}: {e}.{hint}")));
                Err(e)
            }
        }
    }
}
