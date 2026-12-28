//! Finance checks and display units in the app (P9-S8): marking check cells,
//! the document's display unit, and the warnings shown before an export.

use eframe::egui::{self, ComboBox, Ui};
use ledger_model::DisplayUnit;

use crate::app::{Action, LedgerApp};
use crate::roll_ui::ListDraft;

/// A display unit drop-down; `None` is shown as `none_label`.
pub fn unit_pick(ui: &mut Ui, id: &str, unit: &mut Option<DisplayUnit>, none_label: &'static str) -> egui::Response {
    let name = |u: Option<DisplayUnit>| u.map_or(none_label, DisplayUnit::name);
    ComboBox::from_id_salt(id)
        .selected_text(name(*unit))
        .show_ui(ui, |ui| {
            ui.selectable_value(unit, None, none_label);
            for u in DisplayUnit::ALL.into_iter().filter(|u| *u != DisplayUnit::Absolute) {
                ui.selectable_value(unit, Some(u), u.name());
            }
        })
        .response
}

impl LedgerApp {
    /// Table > Check cell, on the selected cells.
    pub(crate) fn toggle_check(&mut self) {
        let Some(g) = self.editor.grid.as_ref() else { return };
        let Some(t) = self.session.doc.tables.get(&g.table) else { return };
        let (rows, cols) = g.selected(t);
        let table = g.table;
        self.session.toggle_check(table, &rows, &cols);
    }

    /// An export first lists failing checks, totals that do not foot, errors
    /// and blank inputs; the user can go to one or export anyway.
    pub(crate) fn export_guard(&mut self, action: Action) -> bool {
        if !matches!(action, Action::ExportPdf | Action::ExportXlsx | Action::ExportDocx | Action::ExportText | Action::ExportMarkdown
            | Action::More(crate::more_actions::More::PdfOptions | crate::more_actions::More::ExportLatex)) {
            return false;
        }
        let warnings = self.session.export_warnings();
        if warnings.is_empty() {
            return false;
        }
        let mut list = ListDraft::issues(warnings);
        list.export = Some(action);
        self.dialog = Some(crate::dialogs::Dialog::List(list));
        true
    }

    pub(crate) fn export_now(&mut self, action: Action) {
        match action {
            Action::ExportPdf => self.export_pdf(),
            Action::More(crate::more_actions::More::PdfOptions) => {
                self.dialog = Some(crate::dialogs::Dialog::PdfOptions(self.pdf_options.clone()));
            }
            Action::ExportXlsx => self.export_xlsx(),
            Action::ExportDocx => self.export_docx(),
            Action::ExportText => self.export_text(),
            Action::ExportMarkdown => self.export_markdown(),
            Action::More(crate::more_actions::More::ExportLatex) => self.export_latex(),
            _ => {}
        }
    }
}
