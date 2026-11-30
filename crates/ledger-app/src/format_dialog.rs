//! The number format dialog: pick a preset or type a code, for the selected
//! columns (default) or the selected cells (override).

use eframe::egui::{self, ComboBox, Ui};
use ledger_model::{ColId, RowId, TableId};
use ledger_numfmt::{PRESETS, format_number, validate};

use crate::number_format::FormatScope;

pub(crate) struct FormatDraft {
    pub table: TableId,
    pub rows: Vec<RowId>,
    pub cols: Vec<ColId>,
    pub scope: FormatScope,
    /// Empty means no format (General, or the column's).
    pub code: String,
}

impl FormatDraft {
    pub fn problem(&self) -> Option<String> {
        validate(self.code.trim()).err().map(|e| format!("Not a valid format: {e}"))
    }

    pub fn form(&mut self, ui: &mut Ui) {
        egui::Grid::new("number_format_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("Apply to");
            ui.vertical(|ui| {
                ui.radio_value(&mut self.scope, FormatScope::Columns, "Selected columns (default for their cells)");
                ui.radio_value(&mut self.scope, FormatScope::Cells, "Selected cells only (override)");
            });
            ui.end_row();
            let label = ui.label("Preset");
            let current = PRESETS.iter().find(|(_, c)| *c == self.code).map(|(n, _)| *n).unwrap_or("Custom");
            ComboBox::from_id_salt("format_preset").selected_text(current).show_ui(ui, |ui| {
                for (name, code) in PRESETS {
                    if ui.selectable_label(self.code == *code, *name).clicked() {
                        self.code = (*code).to_string();
                    }
                }
            })
            .response
            .labelled_by(label.id);
            ui.end_row();
            let label = ui.label("Format code");
            ui.text_edit_singleline(&mut self.code).labelled_by(label.id);
            ui.end_row();
            ui.label("Preview");
            let code = if self.problem().is_some() { "General" } else { self.code.trim() };
            let code = if code.is_empty() { "General" } else { code };
            let line = [1234567.891, -1234.5, 0.0].map(|v| format_number(v, code)).join("   |   ");
            ui.label(line);
            ui.end_row();
        });
        ui.label(egui::RichText::new("Blank cells always show empty, never 0 or -.").weak());
    }
}
