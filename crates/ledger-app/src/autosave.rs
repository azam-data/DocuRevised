//! Autosave and the recent files list as the window uses them: ticked once per
//! frame, writing through [`crate::recovery`] on a worker thread (P7-S1).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Ui};

use crate::app::Action;
use crate::recent::Recent;
use crate::recovery::{self, Found, Schedule, Step, Writer};
use crate::session::Session;

pub struct Autosave {
    writer: Writer,
    schedule: Schedule,
    pub recent: Recent,
    last_path: Option<PathBuf>,
}

impl Autosave {
    /// Start autosave for this run, and list the recovery files left by runs that
    /// ended without closing. `None` if the profile folder cannot be used.
    pub fn start(profile: &Path) -> Option<(Autosave, Vec<Found>)> {
        let found = recovery::scan(profile);
        let writer = Writer::new(profile).ok()?;
        let auto = Autosave { writer, schedule: Schedule::default(), recent: Recent::load(profile), last_path: None };
        Some((auto, found))
    }

    /// Called once per frame: write or delete the recovery file when it is time,
    /// and note a newly opened or saved file in the recent list.
    pub fn tick(&mut self, ctx: &egui::Context, session: &Session) {
        match self.schedule.tick(Instant::now(), session.revision(), session.is_dirty(), self.writer.has_file) {
            Step::Write => self.writer.write(&session.doc, session.path()),
            Step::Delete => self.writer.delete(),
            Step::Nothing => {}
        }
        if self.schedule.pending() {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
        if session.path() != self.last_path.as_deref() {
            self.last_path = session.path().map(Path::to_path_buf);
            if let Some(p) = &self.last_path {
                self.recent.add(p);
            }
        }
    }

    /// Write the recovery file now (a document was just restored).
    pub fn write_now(&mut self, session: &Session) {
        self.writer.write(&session.doc, session.path());
    }

    /// The app is closing normally: nothing is left to recover.
    pub fn finish(&mut self) {
        self.writer.finish();
    }
}

/// File > Recent files.
pub fn recent_menu(ui: &mut Ui, recent: Option<&Recent>, actions: &mut Vec<Action>) {
    let list = recent.map(Recent::list).unwrap_or_default();
    ui.add_enabled_ui(!list.is_empty(), |ui| {
        ui.menu_button("Recent files", |ui| {
            for (i, path) in list.iter().enumerate() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if ui.button(name.as_ref()).on_hover_text(path.display().to_string()).clicked() {
                    actions.push(Action::OpenRecent(i));
                    ui.close();
                }
            }
        });
    });
}

impl crate::app::LedgerApp {
    /// Turn on autosave and the recent files list, with files kept under `profile`.
    /// Recovery files left by an earlier run are offered in a dialog.
    pub fn enable_autosave(&mut self, profile: &Path) {
        let Some((auto, found)) = Autosave::start(profile) else { return };
        self.autosave = Some(auto);
        self.start_updates(profile);
        self.preview.speller = crate::spell::Speller::load(profile);
        self.look = crate::appearance::Appearance::load(profile);
        self.session.fallback_dir = Some(profile.join("saved-copies"));
        if !found.is_empty() {
            self.dialog = Some(crate::dialogs::Dialog::Recovery(found));
        }
    }

    /// Normal exit: the recovery file is no longer needed (the user saved, or chose
    /// not to). A crash never gets here, which is the point.
    pub fn shutdown(&mut self) {
        if let Some(auto) = &mut self.autosave {
            auto.finish();
        }
    }

    pub(crate) fn recovery_choice(&mut self, found: Found, choice: crate::recovery_dialog::Choice) {
        use crate::recovery_dialog::Choice;
        match choice {
            Choice::Later => {}
            Choice::Discard => found.discard(),
            Choice::Restore | Choice::KeepBoth => match found.load() {
                Ok(doc) => {
                    self.editor = Default::default();
                    let original = if choice == Choice::Restore { found.meta.original.clone() } else { None };
                    self.session.restore(doc, original);
                    // Write the recovered copy again before the old file goes.
                    if let Some(auto) = &mut self.autosave {
                        auto.write_now(&self.session);
                    }
                    found.discard();
                }
                Err(e) => {
                    self.session.notice =
                        Some(crate::session::Notice::Error(format!("Could not read the recovered document: {e}")));
                }
            },
        }
    }

    /// File > Recent files > entry `i`; a file that is gone drops off the list.
    pub(crate) fn open_recent(&mut self, i: usize) {
        let Some(path) = self.autosave.as_ref().and_then(|a| a.recent.list().get(i).cloned()) else { return };
        if let Err(e) = self.session.open(&path) {
            self.session.notice = Some(crate::session::Notice::Error(format!("Could not open: {e}")));
            if !path.exists()
                && let Some(a) = &mut self.autosave
            {
                a.recent.remove(&path);
            }
        }
    }
}
