//! References > Names (P11-S6): name the selected cells, list the names, delete
//! one, or put a named cell into the text.

use eframe::egui::{self, Button, Ui};
use ledger_model::{ColId, RowId, TableId};

use crate::app::LedgerApp;
use crate::dialogs::Dialog;
use crate::session::Caret;

#[derive(Debug, Clone, Default)]
pub(crate) struct NamesDraft {
    name: String,
    /// The cells selected when the dialog opened.
    cells: Option<(TableId, Vec<RowId>, Vec<ColId>)>,
}

#[derive(Default)]
struct Ask {
    add: bool,
    delete: Option<String>,
    insert: Option<String>,
}

fn form(ui: &mut Ui, d: &mut NamesDraft, names: &[(String, String, bool)], can_insert: bool) -> Ask {
    let mut ask = Ask::default();
    ui.horizontal(|ui| {
        let label = ui.label("New name");
        ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(180.0)).labelled_by(label.id);
        let ready = d.cells.is_some() && !d.name.trim().is_empty();
        ask.add = ui.add_enabled(ready, Button::new("Name selected cells")).clicked();
    });
    if d.cells.is_none() {
        ui.weak("Select cells in a table first to name them.");
    }
    ui.separator();
    egui::Grid::new("names").striped(true).show(ui, |ui| {
        for (name, target, one_cell) in names {
            ui.label(name);
            ui.monospace(target);
            if ui.add_enabled(*one_cell && can_insert, Button::new("Insert as field")).clicked() {
                ask.insert = Some(name.clone());
            }
            if ui.button("Delete").clicked() {
                ask.delete = Some(name.clone());
            }
            ui.end_row();
        }
    });
    if names.is_empty() {
        ui.weak("No names yet.");
    }
    ask
}

impl LedgerApp {
    pub(crate) fn names_draft(&self) -> NamesDraft {
        let cells = self.editor.grid.as_ref().and_then(|g| {
            let (rows, cols) = g.selected(self.session.doc.tables.get(&g.table)?);
            Some((g.table, rows, cols))
        });
        NamesDraft { name: String::new(), cells }
    }

    pub(crate) fn names_dialog(&mut self, ctx: &egui::Context, dialog: Dialog) -> Option<Dialog> {
        let Dialog::Names(mut d) = dialog else { return Some(dialog) };
        let names: Vec<(String, String, bool)> = self
            .session
            .doc
            .names
            .keys()
            .map(|n| (n.clone(), self.session.name_text(n).unwrap_or_default(), self.session.name_cell(n).is_some()))
            .collect();
        let at = match self.editor.last_text {
            Some(Caret::Text { block, end, .. }) => Some((block, end)),
            _ => None,
        };
        let mut ask = Ask::default();
        let mut close = false;
        crate::modal::show(ctx, "names", "Names", |ui| {
            ask = form(ui, &mut d, &names, at.is_some());
            close = ui.button("Close").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        if ask.add
            && let Some((table, rows, cols)) = &d.cells
            && self.session.define_name(&d.name, *table, rows, cols)
        {
            d.name.clear();
        }
        if let Some(name) = ask.delete {
            self.session.remove_name(&name);
        }
        if let Some(name) = ask.insert
            && let Some((block, end)) = at
            && let Some((table, row, col)) = self.session.name_cell(&name)
        {
            self.editor.focus = self.session.insert_field(block, end, table, row, col);
            return None;
        }
        (!close).then_some(Dialog::Names(d))
    }
}
