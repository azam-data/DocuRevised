//! Edits on a selection that runs across blocks (P8-S3): delete, cut, copy, paste, paste_rich,
//! style and alignment. Each is one undo step; the commands come from
//! `ledger_model` (`range.rs`, `fragment.rs`).

use ledger_model::{
    Alignment, Command, DocPos, DocRange, Fragment, Paragraph, Piece, StyleProp, align_range, copy_range, delete_range, paste, paste_rich,
    style_range,
};

use super::Session;

impl Session {
    /// Apply a command built with ids from `ids`, and keep those ids as used.
    fn apply_with_ids(&mut self, cmd: Command, ids: ledger_model::IdGen) -> bool {
        if self.apply(cmd).is_err() {
            return false;
        }
        self.doc.ids = ids;
        true
    }

    /// Delete the selection. Returns where the caret goes; `None` if nothing was selected.
    pub fn delete_range(&mut self, range: DocRange) -> Option<DocPos> {
        let mut ids = self.doc.ids.clone();
        let (cmd, caret) = delete_range(&self.doc, &mut ids, range)?;
        self.apply_with_ids(cmd, ids).then_some(caret)
    }

    /// What the selection holds, to put on the clipboard.
    pub fn copy_range(&self, range: DocRange) -> Option<Fragment> {
        copy_range(&self.doc, range)
    }

    /// Copy then delete. The caret goes where the text was.
    pub fn cut_range(&mut self, range: DocRange) -> Option<(Fragment, DocPos)> {
        let frag = self.copy_range(range)?;
        let caret = self.delete_range(range)?;
        Some((frag, caret))
    }

    /// Paste Ledger's own clipboard content at `at`. Returns the caret after it.
    pub fn paste(&mut self, at: DocPos, frag: &Fragment) -> Option<DocPos> {
        let mut ids = self.doc.ids.clone();
        let (cmd, caret) = paste(&self.doc, &mut ids, at, frag)?;
        self.apply_with_ids(cmd, ids).then_some(caret)
    }

    /// Paste what another program put on the clipboard (P12-S4).
    pub fn paste_rich(&mut self, at: DocPos, frag: &Fragment) -> Option<DocPos> {
        let mut ids = self.doc.ids.clone();
        let (cmd, caret) = paste_rich(&self.doc, &mut ids, at, frag)?;
        self.apply_with_ids(cmd, ids).then_some(caret)
    }

    /// Paste text from another program: each line is a paragraph, the first and
    /// last join the text around the caret.
    pub fn paste_text(&mut self, at: DocPos, text: &str) -> Option<DocPos> {
        let pieces: Vec<Piece> = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .split('\n')
            .map(|line| Piece::Text { heading: None, para: Paragraph::plain(line) })
            .collect();
        self.paste(at, &Fragment { pieces, ..Default::default() })
    }

    /// Turn bold, italic or underline on for the selection, or off if all of it has it.
    pub fn style_range(&mut self, range: DocRange, prop: StyleProp) -> bool {
        match style_range(&self.doc, range, prop) {
            Some(cmd) => self.apply(cmd).is_ok(),
            None => false,
        }
    }

    pub fn align_range(&mut self, range: DocRange, align: Alignment) -> bool {
        match align_range(&self.doc, range, align) {
            Some(cmd) => self.apply(cmd).is_ok(),
            None => false,
        }
    }
}
