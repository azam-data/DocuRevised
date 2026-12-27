//! The Problems panel and the Trace view in it (P11-S5).

use eframe::egui::{self, Color32, RichText, ScrollArea, Ui};
use ledger_calc::CellAt;

use crate::app::LedgerApp;
use crate::grid::GridSel;
use crate::session::TraceNode;

const ERROR_INK: Color32 = Color32::from_rgb(180, 30, 30);

/// What the panel shows: every problem, or the trace of one cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProblemsPanel {
    pub trace: Option<CellAt>,
    /// Trace what uses the cell instead of what it uses.
    pub used_by: bool,
}

enum Click {
    Close,
    List,
    Go(CellAt),
    Trace(CellAt),
    Direction(bool),
}

impl LedgerApp {
    /// Review > Problems.
    pub(crate) fn toggle_problems(&mut self) {
        self.problems = match self.problems {
            Some(p) if p.trace.is_none() => None,
            _ => Some(ProblemsPanel::default()),
        };
    }

    /// Formulas > Trace calculation, on the selected cell.
    pub(crate) fn trace_selected(&mut self) {
        let Some(g) = self.editor.grid.as_ref() else { return };
        let (table, row, col) = g.cursor_cell();
        self.problems = Some(ProblemsPanel { trace: Some(CellAt { table, row, col }), used_by: false });
    }

    /// Select a cell and scroll to its table.
    pub(crate) fn go_to_cell(&mut self, at: CellAt) {
        // A data table is reached in the data view.
        let block = self.session.block_of_table(at.table);
        match block {
            Some(block) => {
                self.sheet = None;
                self.go_to_listed(block);
            }
            None => self.open_data_view(at.table, None),
        }
        let block = block.unwrap_or(ledger_model::BlockId(0));
        let Some(t) = self.session.doc.tables.get(&at.table) else { return };
        let (Some(r), Some(c)) = (t.row_index(at.row), t.col_index(at.col)) else { return };
        self.editor.grid = GridSel::new(block, t, r, c);
        if let Some(g) = self.editor.grid.as_mut() {
            g.on_page = self.preview.page_mode();
        }
    }

    pub(crate) fn problems_panel(&mut self, ui: &mut Ui) {
        let Some(panel) = self.problems else { return };
        let mut click = None;
        egui::Panel::right("problems").resizable(true).default_size(300.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(if panel.trace.is_some() { "Trace calculation" } else { "Problems" });
                if ui.button("Close").clicked() {
                    click = Some(Click::Close);
                }
            });
            match panel.trace {
                None => self.problem_list(ui, &mut click),
                Some(at) => self.trace_view(ui, at, panel.used_by, &mut click),
            }
        });
        match click {
            Some(Click::Close) => self.problems = None,
            Some(Click::List) => self.problems = Some(ProblemsPanel::default()),
            Some(Click::Go(at)) => self.go_to_cell(at),
            Some(Click::Trace(at)) => self.problems = Some(ProblemsPanel { trace: Some(at), used_by: panel.used_by }),
            Some(Click::Direction(used_by)) => self.problems = Some(ProblemsPanel { used_by, ..panel }),
            None => {}
        }
    }

    fn problem_list(&self, ui: &mut Ui, click: &mut Option<Click>) {
        let problems = self.session.problems();
        if problems.is_empty() {
            ui.label("No errors in this document.");
            return;
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for p in &problems {
                ui.horizontal(|ui| {
                    let name = RichText::new(&p.place).color(ERROR_INK);
                    let name = if p.starts_here { name.strong() } else { name };
                    if ui.button(name).on_hover_text("Go to the cell").clicked() {
                        *click = Some(Click::Go(p.at));
                    }
                    if ui.small_button("Trace").on_hover_text(format!("Trace {}", p.place)).clicked() {
                        *click = Some(Click::Trace(p.at));
                    }
                });
                ui.label(&p.note);
                ui.separator();
            }
        });
    }

    fn trace_view(&self, ui: &mut Ui, at: CellAt, used_by: bool, click: &mut Option<Click>) {
        if ui.button("All problems").clicked() {
            *click = Some(Click::List);
        }
        ui.horizontal(|ui| {
            for (value, label) in [(false, "What it uses"), (true, "What uses it")] {
                if ui.selectable_label(used_by == value, label).clicked() {
                    *click = Some(Click::Direction(value));
                }
            }
        });
        let Some(tree) = self.session.trace(at, used_by) else {
            ui.label("This cell no longer exists.");
            return;
        };
        if let Some(note) = self.session.error_note(at.table, at.row, at.col) {
            ui.label(RichText::new(note).color(ERROR_INK));
        }
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            node(ui, &tree, 0, click);
            if tree.children.is_empty() {
                ui.weak(if used_by { "No formula uses this cell." } else { "This cell uses no other cell." });
            }
            ui.weak("Cells reached through OFFSET or INDIRECT are not listed.");
        });
    }
}

fn node(ui: &mut Ui, n: &TraceNode, depth: usize, click: &mut Option<Click>) {
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 16.0);
        if ui.button(&n.place).on_hover_text("Go to the cell").clicked() {
            *click = Some(Click::Go(n.at));
        }
        let shows = if n.shows.is_empty() { "(blank)" } else { &n.shows };
        let shows = RichText::new(shows);
        ui.label(if n.error { shows.color(ERROR_INK) } else { shows });
        if n.source {
            ui.label(RichText::new("error starts here").color(ERROR_INK).strong());
        }
    });
    for child in &n.children {
        node(ui, child, depth + 1, click);
    }
    if n.more > 0 {
        ui.horizontal(|ui| {
            ui.add_space((depth + 1) as f32 * 16.0);
            ui.weak(format!("and {} more", n.more));
        });
    }
}
