//! File > Import Word document (P12-S1), and the report of what changed.

use eframe::egui::{self, Key, ScrollArea};

use crate::app::LedgerApp;
use crate::dialogs::Dialog;
use crate::session::Notice;

impl LedgerApp {
    pub(crate) fn import_docx(&mut self) {
        let Some(path) = self.picker.pick_docx() else { return };
        match self.session.import_docx(&path) {
            Ok(report) if report.is_empty() => {
                self.session.notice = Some(Notice::Info("Imported. Save to keep it.".into()));
            }
            Ok(report) => self.dialog = Some(Dialog::ImportReport(report)),
            Err(e) => self.session.notice = Some(Notice::Error(format!("Could not import: {e}"))),
        }
    }
}

/// The report window; true when it is closed.
pub(crate) fn report(ctx: &egui::Context, lines: &[String]) -> bool {
    let mut close = false;
    crate::modal::show(ctx, "import_report", "Import report", |ui| {
        ui.label("The document was imported. Save to keep it. These things changed or were left out:");
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for line in lines {
                ui.label(format!("• {line}"));
            }
        });
        if ui.button("Close").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
    });
    close
}
