//! Captions and cross-references in the app (P9-S4): Insert Caption on a
//! selected table, chart or picture, and the Cross-reference dialog, which
//! puts a reference at the caret on the page or in the block column.

use eframe::egui::{RadioButton, ScrollArea, Ui};
use ledger_model::BlockId;

use crate::app::LedgerApp;
use crate::session::Caret;

/// The Cross-reference dialog: what can be referenced, which one, label or page.
pub struct CrossRefDraft {
    pub targets: Vec<(BlockId, String)>,
    pub chosen: Option<usize>,
    pub page: bool,
}

/// The dialog's fields.
pub fn form(ui: &mut Ui, d: &mut CrossRefDraft) {
    if d.targets.is_empty() {
        ui.label("There are no headings or captions to refer to.");
        return;
    }
    ui.label("Refer to");
    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
        for (i, (_, text)) in d.targets.iter().enumerate() {
            if ui.add(RadioButton::new(d.chosen == Some(i), text.as_str())).clicked() {
                d.chosen = Some(i);
            }
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Show");
        if ui.add(RadioButton::new(!d.page, "Label or text")).clicked() {
            d.page = false;
        }
        if ui.add(RadioButton::new(d.page, "Page number")).clicked() {
            d.page = true;
        }
    });
}

impl LedgerApp {
    /// Insert > Caption for the current table, chart or picture.
    pub(crate) fn insert_caption(&mut self) {
        let Some(cur) = self.editor.current else { return };
        if let Some(c) = self.session.insert_caption(cur.block(), "") {
            self.editor.focus = Some(c);
        }
    }

    /// The Cross-reference dialog's draft.
    pub(crate) fn cross_ref_draft(&self) -> CrossRefDraft {
        let targets = ledger_model::captions::ref_targets(&self.session.doc);
        CrossRefDraft { chosen: (!targets.is_empty()).then_some(0), targets, page: false }
    }

    /// Put the chosen reference at the caret.
    pub(crate) fn insert_cross_ref(&mut self, target: BlockId, page: bool) {
        if self.preview.page_active(&self.editor) {
            self.preview.format(&mut self.session, crate::page_format::Format::Ref(target, page));
            return;
        }
        let Some(Caret::Text { block, end, .. }) = self.editor.last_text.or(self.editor.current) else { return };
        if let Some(c) = self.session.insert_ref(block, end, target, page) {
            self.editor.focus = Some(c);
        }
    }
}
