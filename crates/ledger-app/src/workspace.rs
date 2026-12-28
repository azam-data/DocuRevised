//! What fills the window under the toolbars (P8-S8): the page as the editing
//! surface with the Outline beside it, or, in the classic view, the block
//! column with the optional page preview on the right.

use eframe::egui::{self, Ui};

use crate::app::LedgerApp;
use crate::{doc_view, outline};

impl LedgerApp {
    /// Edit on the page with the Outline beside it (`true`), or in the classic block column.
    pub fn set_page_mode(&mut self, on: bool) {
        self.preview.set_page_mode(on);
    }

    pub(crate) fn workspace(&mut self, ui: &mut Ui) {
        self.problems_panel(ui);
        if self.sheet.is_some() {
            return self.sheet_panel(ui);
        }
        self.comments_panel(ui);
        self.changes_panel(ui);
        if self.preview.page_mode() {
            egui::Panel::left("outline").resizable(true).default_size(220.0).show(ui, |ui| {
                outline::show(ui, &mut self.session, &mut self.preview);
            });
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(doc_view::CANVAS))
                .show(ui, |ui| self.preview.show(ui, &mut self.session, &mut self.editor));
            return;
        }
        if self.preview.open {
            egui::Panel::right("preview").resizable(true).default_size(420.0).show(ui, |ui| {
                self.preview.show(ui, &mut self.session, &mut self.editor)
            });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(doc_view::CANVAS))
            .show(ui, |ui| doc_view::show(ui, &mut self.session, &mut self.editor));
    }
}
