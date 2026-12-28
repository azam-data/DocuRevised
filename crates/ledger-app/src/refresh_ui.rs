//! Table Design > Link to file, and Data refresh (P12-S3).

use eframe::egui::{self, ComboBox, Key};
use ledger_model::{ColId, SourceLink, TableId};

use crate::app::LedgerApp;
use crate::dialogs::Dialog;
use crate::session::Notice;

pub(crate) struct LinkDraft {
    table: TableId,
    path: String,
    sheet: String,
    range: String,
    key: ColId,
    /// The columns to choose the key from, with their headings.
    columns: Vec<(ColId, String)>,
    linked: bool,
    follow_rows: bool,
    on_open: bool,
}

impl LedgerApp {
    /// The dialog for the selected table's link.
    pub(crate) fn link_file_draft(&mut self) -> Option<Dialog> {
        let block = self.editor.current.map_or(ledger_model::BlockId(0), |c| c.block());
        let table = self.sheet.as_ref().map(|s| s.table()).or_else(|| self.session.table_of_block(block))?;
        let t = self.session.doc.tables.get(&table)?;
        let columns: Vec<(ColId, String)> = t
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let head = (0..t.header_rows as usize).rev().find_map(|r| {
                    t.cell_at(r, i).and_then(|x| match &x.input {
                        ledger_model::CellInput::Text(s) => Some(s.clone()),
                        _ => None,
                    })
                });
                (c.id, head.unwrap_or_else(|| format!("Column {}", i + 1)))
            })
            .collect();
        let old = self.session.doc.sources.get(&table);
        let draft = LinkDraft {
            table,
            path: old.map_or_else(String::new, |s| s.path.clone()),
            sheet: old.and_then(|s| s.sheet.clone()).unwrap_or_default(),
            range: old.and_then(|s| s.range.clone()).unwrap_or_default(),
            key: old.map_or_else(|| columns.first().map_or(ColId(0), |c| c.0), |s| s.key),
            columns,
            linked: old.is_some(),
            // A data table usually mirrors its file; a table on the page keeps its rows.
            follow_rows: old.map_or_else(|| !self.session.is_placed(table), |s| s.follow_rows),
            on_open: old.is_some_and(|s| s.on_open),
        };
        Some(Dialog::LinkFile(draft))
    }

    pub(crate) fn link_file_dialog(&mut self, ctx: &egui::Context, mut d: LinkDraft) -> Option<Dialog> {
        let (mut ok, mut close, mut remove, mut browse) = (false, false, false, false);
        crate::modal::show(ctx, "link_file", "Link table to a file", |ui| {
            ui.label("Refresh data reads this file and matches rows and columns by their labels.");
            ui.label("Use * in the name, such as TB_*.xlsx, to read the newest matching file.");
            egui::Grid::new("link_grid").num_columns(2).show(ui, |ui| {
                let l = ui.label("File");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut d.path).labelled_by(l.id);
                    browse = ui.button("Browse…").clicked();
                });
                ui.end_row();
                let l = ui.label("Sheet (blank = first)");
                ui.text_edit_singleline(&mut d.sheet).labelled_by(l.id);
                ui.end_row();
                let l = ui.label("Cells, named range or Excel table (blank = all)");
                ui.text_edit_singleline(&mut d.range).labelled_by(l.id);
                ui.end_row();
                let l = ui.label("Row labels are in");
                let shown = d.columns.iter().find(|c| c.0 == d.key).map_or("", |c| c.1.as_str()).to_string();
                ComboBox::from_id_salt("link_key")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (id, name) in &d.columns {
                            ui.selectable_value(&mut d.key, *id, name);
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            });
            ui.checkbox(&mut d.follow_rows, "Add and remove rows to match the file");
            ui.checkbox(&mut d.on_open, "Refresh when the document opens");
            ui.horizontal(|ui| {
                ok = ui.add_enabled(!d.path.trim().is_empty(), egui::Button::new("OK")).clicked();
                remove = d.linked && ui.button("Remove link").clicked();
                close = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            });
        });
        if browse && let Some(p) = self.picker.pick_data() {
            d.path = self.session.link_path(&p);
        }
        if ok {
            let text = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
            let link = SourceLink {
                path: d.path.trim().to_string(),
                sheet: text(&d.sheet),
                range: text(&d.range),
                key: d.key,
                follow_rows: d.follow_rows,
                on_open: d.on_open,
                refreshed: None,
            };
            self.session.set_source(d.table, Some(link));
            self.session.notice = Some(Notice::Info("Linked. Use Refresh data to read the file.".into()));
            return None;
        }
        if remove {
            self.session.set_source(d.table, None);
            return None;
        }
        (!close).then_some(Dialog::LinkFile(d))
    }

    /// Refresh data: every linked table, then what happened.
    pub(crate) fn refresh_linked(&mut self) {
        if self.session.doc.sources.is_empty() {
            self.session.notice = Some(Notice::Info("No table is linked to a file yet (Table Design > Link to file).".into()));
            return;
        }
        let r = self.session.refresh_data();
        self.show_refresh(r);
    }

    pub(crate) fn show_refresh(&mut self, r: crate::refresh::Refresh) {
        let mut lines = vec![format!("{} cell(s) changed. Undo takes the whole refresh back.", r.changed)];
        lines.extend(r.lines);
        self.dialog = Some(Dialog::Report { title: "Refresh data", lines });
    }
}
