//! Tables that do not print (P11-S9): the "Show in print" switch, the list of
//! the ones switched off, and their mark in the block column.

use eframe::egui::{self, Color32, Rect, Stroke, Ui};
use ledger_model::{Command, TableId};

use crate::app::LedgerApp;
use crate::dialogs::Dialog;
use crate::session::Session;

impl Session {
    /// Whether a table goes on the page and into PDF, Word and text exports.
    pub fn set_table_print(&mut self, table: TableId, print: bool) -> bool {
        if print != self.doc.unprinted.contains(&table) || !self.doc.tables.contains_key(&table) {
            return false;
        }
        self.apply(Command::SetTablePrint { table, print }).is_ok()
    }
}

/// A hatched left edge and a note, like hidden text in Word.
pub(crate) fn mark(ui: &mut Ui, table: Rect) {
    let painter = ui.painter();
    let grey = Color32::from_gray(130);
    let x = table.left() - 10.0;
    let mut y = table.top();
    while y < table.bottom() {
        painter.line_segment([egui::pos2(x, y + 6.0), egui::pos2(x + 6.0, y)], Stroke::new(1.0, grey));
        y += 6.0;
    }
    ui.colored_label(grey, "Not printed");
}

impl LedgerApp {
    /// Table Design > Show in print, for the selected table.
    pub(crate) fn toggle_table_print(&mut self) {
        let table = match (&self.editor.grid, self.editor.current) {
            (Some(g), _) => Some(g.table),
            (None, Some(current)) => self.session.table_of_block(current.block()),
            _ => None,
        };
        if let Some(table) = table {
            let print = self.session.doc.unprinted.contains(&table);
            self.session.set_table_print(table, print);
        }
    }

    /// View > Non-printing tables: the way back to a table the page no longer shows.
    pub(crate) fn unprinted_dialog(&mut self, ctx: &egui::Context) -> Option<Dialog> {
        let tables: Vec<(TableId, String)> = self
            .session
            .doc
            .unprinted
            .iter()
            .filter_map(|id| Some((*id, self.session.doc.tables.get(id)?.name.clone())))
            .collect();
        let (mut show, mut close) = (None, false);
        crate::modal::show(ctx, "unprinted", "Non-printing tables", |ui| {
            for (id, name) in &tables {
                ui.horizontal(|ui| {
                    ui.label(name);
                    if ui.button(format!("Show {name} in print")).clicked() {
                        show = Some(*id);
                    }
                });
            }
            if tables.is_empty() {
                ui.weak("Every table is printed.");
            }
            close = ui.button("Close").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        if let Some(id) = show {
            self.session.set_table_print(id, true);
        }
        (!close).then_some(Dialog::Unprinted)
    }
}
