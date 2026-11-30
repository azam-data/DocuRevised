//! The chart dialog (P5-S2): kind, titles, legend, the table range (category
//! and series columns) and size, with a live preview drawn by `chart_view`.

use eframe::egui::{self, ComboBox, DragValue, Rect, Sense, Ui, Vec2};
use ledger_model::{ChartKind, ChartSpec, LegendPos, Table, formula::col_letters};

use crate::chart_view;
use crate::session::Session;

pub(crate) struct ChartDraft {
    pub spec: ChartSpec,
}

impl ChartDraft {
    pub fn problem(&self, session: &Session) -> Option<String> {
        ledger_chart::chart_data(&session.doc, session.calc(), &self.spec).err().map(|e| e.message().to_string())
    }

    pub fn form(&mut self, ui: &mut Ui, session: &Session) {
        let spec = &mut self.spec;
        egui::Grid::new("chart_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("Title");
            ui.text_edit_singleline(&mut spec.title);
            ui.end_row();
            ui.label("Kind");
            ComboBox::from_id_salt("chart_kind").selected_text(spec.kind.label()).show_ui(ui, |ui| {
                for k in ChartKind::ALL {
                    ui.selectable_value(&mut spec.kind, k, k.label());
                }
            });
            ui.end_row();
            range_fields(ui, session, spec);
            ui.label("Category axis title");
            ui.text_edit_singleline(&mut spec.x_title);
            ui.end_row();
            ui.label("Value axis title");
            ui.text_edit_singleline(&mut spec.y_title);
            ui.end_row();
            ui.label("Legend");
            ComboBox::from_id_salt("chart_legend")
                .selected_text(match spec.legend {
                    LegendPos::None => "None",
                    LegendPos::Bottom => "Bottom",
                    LegendPos::Right => "Right",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut spec.legend, LegendPos::Bottom, "Bottom");
                    ui.selectable_value(&mut spec.legend, LegendPos::Right, "Right");
                    ui.selectable_value(&mut spec.legend, LegendPos::None, "None");
                });
            ui.end_row();
            ui.label("Options");
            ui.vertical(|ui| {
                ui.checkbox(&mut spec.data_labels, "Data labels");
                if matches!(spec.kind, ChartKind::Column | ChartKind::Bar) {
                    ui.checkbox(&mut spec.stacked, "Stacked");
                }
                if spec.kind == ChartKind::Combo {
                    ui.checkbox(&mut spec.secondary_axis, "Lines on a second axis");
                }
            });
            ui.end_row();
            ui.label("Width (% of text width)");
            let mut pct = u32::from(spec.width_pct);
            ui.add(DragValue::new(&mut pct).range(u32::from(ChartSpec::MIN_WIDTH_PCT)..=100).suffix(" %"));
            spec.width_pct = pct as u8;
            ui.end_row();
        });
        ui.add_space(6.0);
        let svg = ledger_chart::chart_svg(&session.doc, session.calc(), &self.spec);
        let w = 360.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w * 270.0 / 480.0), Sense::hover());
        chart_view::paint_svg(ui, Rect::from_min_size(rect.min, rect.size()), &svg, 100);
    }
}

fn row_label(_t: &Table, i: usize) -> String {
    format!("Row {}", i + 1)
}

/// Table, first and last row, category column and last series column.
fn range_fields(ui: &mut Ui, session: &Session, spec: &mut ChartSpec) {
    let r = &mut spec.range;
    ui.label("Table");
    let name = session.doc.tables.get(&r.table).map_or("(missing)", |t| t.name.as_str());
    ComboBox::from_id_salt("chart_table").selected_text(name).show_ui(ui, |ui| {
        for t in session.doc.tables.values().filter(|t| !t.rows.is_empty() && !t.columns.is_empty()) {
            if ui.selectable_label(r.table == t.id, &t.name).clicked() && r.table != t.id {
                r.table = t.id;
                r.top = t.rows[0];
                r.bottom = *t.rows.last().unwrap();
                r.left = t.columns[0].id;
                r.right = t.columns.last().unwrap().id;
            }
        }
    });
    ui.end_row();
    let Some(t) = session.doc.tables.get(&r.table) else {
        return;
    };
    for (label, id_salt, is_row, first) in [
        ("First row (series names)", "chart_top", true, true),
        ("Last row", "chart_bottom", true, false),
        ("Categories column", "chart_left", false, true),
        ("Last series column", "chart_right", false, false),
    ] {
        ui.label(label);
        if is_row {
            let cur = if first { r.top } else { r.bottom };
            let shown = t.row_index(cur).map_or("(gone)".to_string(), |i| row_label(t, i));
            ComboBox::from_id_salt(id_salt).selected_text(shown).show_ui(ui, |ui| {
                for (i, id) in t.rows.iter().enumerate() {
                    if ui.selectable_label(cur == *id, row_label(t, i)).clicked() {
                        if first {
                            r.top = *id;
                        } else {
                            r.bottom = *id;
                        }
                    }
                }
            });
        } else {
            let cur = if first { r.left } else { r.right };
            let shown = t.col_index(cur).map_or("(gone)".to_string(), col_letters);
            ComboBox::from_id_salt(id_salt).selected_text(shown).show_ui(ui, |ui| {
                for (i, c) in t.columns.iter().enumerate() {
                    if ui.selectable_label(cur == c.id, col_letters(i)).clicked() {
                        if first {
                            r.left = c.id;
                        } else {
                            r.right = c.id;
                        }
                    }
                }
            });
        }
        ui.end_row();
    }
    // Keep the corners in order.
    if let (Some(a), Some(b)) = (t.row_index(r.top), t.row_index(r.bottom))
        && a > b
    {
        std::mem::swap(&mut r.top, &mut r.bottom);
    }
    if let (Some(a), Some(b)) = (t.col_index(r.left), t.col_index(r.right))
        && a > b
    {
        std::mem::swap(&mut r.left, &mut r.right);
    }
    skip_boxes(ui, t, &spec.range, &mut spec.skip_rows, &mut spec.skip_cols);
}

/// Tick the body rows and series columns of the range to draw. Unticked ones
/// are left out, so rows A and C can make a chart without B.
fn skip_boxes(ui: &mut Ui, t: &Table, r: &ledger_model::ChartRange, skip_rows: &mut Vec<ledger_model::RowId>, skip_cols: &mut Vec<ledger_model::ColId>) {
    let (Some(r0), Some(r1), Some(c0), Some(c1)) =
        (t.row_index(r.top), t.row_index(r.bottom), t.col_index(r.left), t.col_index(r.right))
    else {
        return;
    };
    let first_body = r0.max(t.header_rows as usize);
    ui.label("Rows to include");
    ui.horizontal_wrapped(|ui| {
        for i in first_body..=r1 {
            let id = t.rows[i];
            let mut on = !skip_rows.contains(&id);
            if ui.checkbox(&mut on, (i + 1).to_string()).changed() {
                skip_rows.retain(|x| *x != id);
                if !on {
                    skip_rows.push(id);
                }
            }
        }
    });
    ui.end_row();
    ui.label("Series columns to include");
    ui.horizontal_wrapped(|ui| {
        for i in c0 + 1..=c1 {
            let id = t.columns[i].id;
            let mut on = !skip_cols.contains(&id);
            if ui.checkbox(&mut on, col_letters(i)).changed() {
                skip_cols.retain(|x| *x != id);
                if !on {
                    skip_cols.push(id);
                }
            }
        }
    });
    ui.end_row();
}

/// Chart menu entries and what they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartAction {
    /// A chart from the selected cells.
    Insert,
    Properties(Side),
    SideBySide,
    Split,
}

use crate::app::{Action, LedgerApp};
use crate::chart_edit::Side;
use crate::dialogs::Dialog;
use crate::doc_view::EditorState;
use ledger_model::BlockKind;

/// The "Chart" menu.
pub(crate) fn menu(ui: &mut Ui, session: &Session, ed: &EditorState, actions: &mut Vec<Action>) {
    let writable = !session.is_read_only();
    let block = ed.current.map(|c| c.block());
    let kind = block.and_then(|b| session.doc.block_index(b)).map(|i| &session.doc.blocks[i].kind);
    let mut entry = |ui: &mut Ui, label: &str, a: ChartAction, enabled: bool| {
        if ui.add_enabled(enabled && writable, egui::Button::new(label)).clicked() {
            actions.push(Action::Chart(a));
            ui.close();
        }
    };
    entry(ui, "Chart from selected cells…", ChartAction::Insert, ed.grid.is_some());
    ui.separator();
    let is_chart = matches!(kind, Some(BlockKind::Chart { .. }));
    let is_cols = matches!(kind, Some(BlockKind::Columns { .. }));
    entry(ui, "Chart properties…", ChartAction::Properties(Side::Only), is_chart);
    entry(ui, "Left chart properties…", ChartAction::Properties(Side::Left), is_cols);
    entry(ui, "Right chart properties…", ChartAction::Properties(Side::Right), is_cols);
    ui.separator();
    entry(ui, "Put with the chart below, side by side", ChartAction::SideBySide, is_chart);
    entry(ui, "Split two-column row", ChartAction::Split, is_cols);
}

pub(crate) fn run(app: &mut LedgerApp, a: ChartAction) {
    let (s, ed) = (&mut app.session, &mut app.editor);
    match a {
        ChartAction::Insert => {
            let Some(g) = ed.grid.as_ref() else { return };
            let Some(t) = s.doc.tables.get(&g.table) else { return };
            let (rows, cols) = g.selected(t);
            let (table, after) = (g.table, g.block);
            // One cell selected: chart the whole table.
            let (rows, cols) = if rows.len() * cols.len() <= 1 {
                (t.rows.clone(), t.columns.iter().map(|c| c.id).collect())
            } else {
                (rows, cols)
            };
            if let Some(b) = s.insert_chart(Some(after), table, &rows, &cols) {
                ed.grid = None;
                ed.focus = Some(crate::session::Caret::Block(b));
            }
        }
        ChartAction::Properties(side) => {
            let Some(chart) = ed.current.and_then(|c| s.chart_of_block(c.block(), side)) else { return };
            if let Some(spec) = s.doc.charts.get(&chart) {
                app.dialog = Some(Dialog::Chart(ChartDraft { spec: spec.clone() }));
            }
        }
        ChartAction::SideBySide => {
            if let Some(c) = ed.current.and_then(|c| s.charts_side_by_side(c.block())) {
                ed.focus = Some(c);
            }
        }
        ChartAction::Split => {
            if let Some(c) = ed.current.and_then(|c| s.split_columns(c.block())) {
                ed.focus = Some(c);
            }
        }
    }
}

/// Show the dialog; true when OK was pressed (the caller applies and closes).
pub(crate) fn show(ctx: &egui::Context, draft: &mut ChartDraft, session: &Session, close: &mut bool) -> bool {
    let mut apply = false;
    egui::Modal::new(egui::Id::unique("chart_dialog")).show(ctx, |ui| {
        ui.heading("Chart");
        draft.form(ui, session);
        let problem = draft.problem(session);
        if let Some(p) = &problem {
            ui.colored_label(ui.visuals().error_fg_color, p);
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(problem.is_none(), egui::Button::new("OK")).clicked() {
                apply = true;
                *close = true;
            }
            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                *close = true;
            }
        });
    });
    apply
}
