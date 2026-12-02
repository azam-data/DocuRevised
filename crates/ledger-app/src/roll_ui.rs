//! Roll forward in the app (P9-S7): File > New period, the Issues list after
//! it, Compare with last month, and marking cells as inputs to clear.

use eframe::egui::{self, ScrollArea, Ui};
use ledger_model::BlockId;

use crate::app::LedgerApp;
use crate::session::{Change, Issue, Notice, RollOptions, next_report_date};

/// The New period dialog.
pub struct RollDraft {
    pub opts: RollOptions,
}

/// A list to go through: issues after a roll forward, or changes since last month.
pub struct ListDraft {
    pub compare: bool,
    pub lines: Vec<(Option<BlockId>, String)>,
    /// Export warnings (P9-S8): the export to run if the user goes ahead.
    pub export: Option<crate::app::Action>,
}

impl ListDraft {
    pub fn issues(issues: Vec<Issue>) -> Self {
        Self { compare: false, lines: issues.into_iter().map(|i| (i.block, i.text)).collect(), export: None }
    }

    pub fn changes(changes: Vec<Change>) -> Self {
        let line = |c: Change| (c.block, format!("{}: {} \u{2192} {}", c.place, shown(&c.before), shown(&c.after)));
        Self { compare: true, lines: changes.into_iter().map(line).collect(), export: None }
    }
}

fn shown(s: &str) -> String {
    let s = if s.is_empty() { "(blank)" } else { s };
    let mut out: String = s.chars().take(60).collect();
    if s.chars().count() > 60 {
        out.push('\u{2026}');
    }
    out
}

pub fn roll_form(ui: &mut Ui, d: &mut RollDraft) {
    ui.label("A new document for the next period: inputs marked \"Clear on roll forward\" are emptied; formulas, text, styles and charts stay.");
    ui.horizontal(|ui| {
        let l = ui.label("Report date (YYYY-MM-DD)");
        ui.text_edit_singleline(&mut d.opts.report_date).labelled_by(l.id);
    });
    ui.checkbox(&mut d.opts.keep_previous, "Keep last month's values as a Previous column");
}

/// The list's lines; returns the block of a line whose Go to was clicked.
pub fn list_form(ui: &mut Ui, d: &ListDraft) -> Option<BlockId> {
    if d.lines.is_empty() {
        ui.label(if d.compare { "Nothing changed since last month." } else { "No blank inputs and no errors." });
        return None;
    }
    let mut go = None;
    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for (i, (block, text)) in d.lines.iter().enumerate() {
            ui.horizontal(|ui| {
                if let Some(b) = block
                    && ui.add(egui::Button::new("Go to")).on_hover_text(format!("Go to line {}", i + 1)).clicked()
                {
                    go = Some(*b);
                }
                ui.label(text);
            });
        }
    });
    go
}

impl LedgerApp {
    /// File > New period from this file.
    pub(crate) fn new_period_draft(&mut self) -> Option<RollDraft> {
        if self.session.is_dirty() {
            self.session.notice = Some(Notice::Error("Save this file first, so last month's file keeps its figures.".into()));
            return None;
        }
        Some(RollDraft { opts: RollOptions { report_date: next_report_date(&self.session.doc), keep_previous: false } })
    }

    /// Roll forward and list what is left to fill in.
    pub(crate) fn apply_new_period(&mut self, d: &RollDraft) -> Option<ListDraft> {
        if !self.session.roll_forward(&d.opts) {
            return None;
        }
        self.editor = crate::doc_view::EditorState::default();
        Some(ListDraft::issues(self.session.roll_issues()))
    }

    /// Compare with last month: pick last month's file and list the changes.
    pub(crate) fn compare_draft(&mut self) -> Option<ListDraft> {
        let path = self.picker.pick_open()?;
        match ledger_io::open(&path) {
            Ok(o) => Some(ListDraft::changes(self.session.compare_with(&o.doc))),
            Err(e) => {
                self.session.notice = Some(Notice::Error(format!("Could not open: {e}")));
                None
            }
        }
    }

    /// Go to a listed table or paragraph.
    pub(crate) fn go_to_listed(&mut self, block: BlockId) {
        self.preview.go_to(block);
        crate::preview::go_to_block(&self.session, &mut self.editor, block);
    }

    /// Table > Clear on roll forward, on the selected cells.
    pub(crate) fn toggle_roll_clear(&mut self) {
        let Some(g) = self.editor.grid.as_ref() else { return };
        let Some(t) = self.session.doc.tables.get(&g.table) else { return };
        let (rows, cols) = g.selected(t);
        let table = g.table;
        self.session.toggle_roll_clear(table, &rows, &cols);
    }
}
