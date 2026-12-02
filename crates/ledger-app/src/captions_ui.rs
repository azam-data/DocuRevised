//! Captions and cross-references in the app (P9-S4): Insert Caption on a
//! selected table, chart or picture, and the Cross-reference dialog, which
//! puts a reference at the caret on the page or in the block column; footnotes
//! and contents blocks (P9-S5).

use eframe::egui::{RadioButton, ScrollArea, Ui};
use ledger_model::{BlockId, ContentsKind, DocPos, DocRange};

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

/// The Footnote dialog: the note's words, and where it is when editing one.
#[derive(Default)]
pub struct NoteDraft {
    pub block: Option<BlockId>,
    /// The note's character when editing; `None` inserts at `offset`.
    pub at: Option<usize>,
    pub offset: usize,
    pub text: String,
}

impl LedgerApp {
    /// Where text commands act: the page caret, or the block column's.
    fn text_caret(&self) -> Option<(BlockId, usize)> {
        if self.preview.page_active(&self.editor) {
            let s = self.preview.selection()?;
            return Some((s.focus.block, s.focus.offset));
        }
        match self.editor.last_text.or(self.editor.current)? {
            Caret::Text { block, end, .. } => Some((block, end)),
            Caret::Block(_) => None,
        }
    }

    /// The Footnote dialog for the caret: edit the note beside it, or a new one.
    pub(crate) fn footnote_draft(&self) -> Option<NoteDraft> {
        let (block, offset) = self.text_caret()?;
        self.session.text_block(block)?;
        Some(match self.session.note_near(block, offset) {
            Some((at, text)) => NoteDraft { block: Some(block), at: Some(at), offset, text },
            None => NoteDraft { block: Some(block), at: None, offset, text: String::new() },
        })
    }

    pub(crate) fn apply_footnote(&mut self, d: NoteDraft) {
        let Some(block) = d.block else { return };
        match d.at {
            Some(at) => {
                self.session.set_note(block, at, &d.text);
            }
            None => {
                if let Some(Caret::Text { block, end, .. }) = self.session.insert_note(block, d.offset, &d.text) {
                    if self.preview.page_active(&self.editor) {
                        self.preview.set_selection(Some(DocRange::caret(DocPos::new(block, end))));
                    } else {
                        self.editor.focus = Some(Caret::at(block, end));
                    }
                }
            }
        }
    }

    /// References > Table of contents, List of tables, List of figures: a
    /// contents block after the current block, or at the start.
    pub(crate) fn insert_contents(&mut self, kind: ContentsKind) {
        let after = self.editor.current.map(|c| c.block());
        if let Some(id) = self.session.insert_contents(after, kind) {
            self.editor.focus = Some(Caret::Block(id));
        }
    }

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
