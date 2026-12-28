//! File > Import Word document (P12-S1) and Import HTML template (P12-S5), the
//! sheet chooser of Import Excel (P12-S2), and the report of what changed.

use std::path::Path;

use eframe::egui::{self, DragValue, Key, ScrollArea};
use ledger_io::xlsx_import::{Book, read_book};

use crate::app::LedgerApp;
use crate::dialogs::Dialog;
use crate::import_book::{Pick, all_sheets, imported_notice};
use crate::session::Notice;

/// The workbook read, and what is ticked.
pub(crate) struct SheetDraft {
    book: Book,
    /// Ticked, and the rows wanted.
    picks: Vec<(bool, Pick)>,
}

impl LedgerApp {
    /// File > Import Excel sheets: read the workbook and ask what to take.
    pub(crate) fn choose_sheets(&mut self, path: &Path) {
        match read_book(path) {
            Err(e) => self.session.notice = Some(Notice::Error(e)),
            Ok(book) if book.sheets.is_empty() => self.session.notice = Some(imported_notice(0)),
            Ok(book) => {
                let picks = all_sheets(&book).into_iter().map(|p| (true, p)).collect();
                self.dialog = Some(Dialog::ImportSheets(SheetDraft { book, picks }));
            }
        }
    }

    pub(crate) fn sheets_dialog(&mut self, ctx: &egui::Context, mut d: SheetDraft) -> Option<Dialog> {
        let (mut import, mut cancel) = (false, false);
        crate::modal::show(ctx, "import_sheets", "Import Excel sheets", |ui| {
            ui.label("Each sheet becomes a table. Choose the sheets and their rows.");
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (on, pick) in &mut d.picks {
                    let sheet = &d.book.sheets[pick.sheet];
                    let (first, last) = (sheet.origin.0 + 1, sheet.origin.0 + sheet.rows.len());
                    ui.horizontal(|ui| {
                        ui.checkbox(on, &sheet.name);
                        ui.label("rows");
                        ui.add(DragValue::new(&mut pick.from).range(first..=last));
                        ui.label("to");
                        ui.add(DragValue::new(&mut pick.to).range(first..=last));
                    });
                }
            });
            ui.horizontal(|ui| {
                import = ui.add_enabled(d.picks.iter().any(|p| p.0), egui::Button::new("Import")).clicked();
                cancel = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            });
        });
        if cancel {
            return None;
        }
        if !import {
            return Some(Dialog::ImportSheets(d));
        }
        let picks: Vec<Pick> = d.picks.iter().filter(|p| p.0).map(|p| p.1).collect();
        let after = self.editor.current.map(|c| c.block());
        let (n, report) = self.session.import_book(after, &d.book, &picks);
        self.session.notice = Some(imported_notice(n));
        (!report.is_empty()).then_some(Dialog::ImportReport(report))
    }

    pub(crate) fn import_docx(&mut self) {
        let Some(path) = self.picker.pick_docx() else { return };
        let result = self.session.import_docx(&path);
        self.imported(result);
    }

    pub(crate) fn import_html(&mut self) {
        let Some(path) = self.picker.pick_html() else { return };
        let result = self.session.import_html(&path);
        self.imported(result);
    }

    fn imported(&mut self, result: Result<Vec<String>, ledger_io::FileError>) {
        match result {
            Ok(report) if report.is_empty() => {
                self.session.notice = Some(Notice::Info("Imported. Save to keep it.".into()));
            }
            Ok(report) => self.dialog = Some(Dialog::ImportReport(report)),
            Err(e) => self.session.notice = Some(Notice::Error(format!("Could not import: {e}"))),
        }
    }
}

/// The report window; true when it is closed.
pub(crate) fn report(ctx: &egui::Context, title: &str, lead: &str, lines: &[String]) -> bool {
    let mut close = false;
    crate::modal::show(ctx, "import_report", title, |ui| {
        if !lead.is_empty() {
            ui.label(lead);
        }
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
