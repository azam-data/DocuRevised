//! Things the operating system asks for from outside the window (P16-S3): a
//! document opened from the file manager, and native menu commands. Unsaved
//! changes are asked about first, as for File > Open.

use std::path::PathBuf;

use eframe::egui;

use crate::app::{Action, LedgerApp, Next};
use crate::session::Notice;

#[derive(Debug, Default)]
pub struct Incoming {
    /// Waiting until no dialog is open.
    waiting: Option<PathBuf>,
    /// Being opened, perhaps after the unsaved changes question.
    opening: Option<PathBuf>,
}

impl LedgerApp {
    pub fn open_file_later(&mut self, path: PathBuf) {
        self.incoming.waiting = Some(path);
    }

    /// A command from the native menu; like its shortcut, not while a dialog is open.
    pub fn menu_action(&mut self, ctx: &egui::Context, action: Action) {
        if self.dialog.is_none() {
            self.run(ctx, action);
        }
    }

    pub(crate) fn open_incoming(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        let Some(path) = self.incoming.waiting.take() else { return };
        self.incoming.opening = Some(path);
        let next = if self.session.is_dirty() { Err(Next::OpenFile) } else { Ok(Next::OpenFile) };
        self.guard(ctx, next);
    }

    pub(crate) fn open_given(&mut self) {
        if let Some(path) = self.incoming.opening.take()
            && let Err(e) = self.session.open(&path)
        {
            self.session.notice = Some(Notice::Error(format!("Could not open: {e}")));
        }
    }
}
