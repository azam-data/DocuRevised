//! Footnotes and contents blocks on the session (P9-S5). A footnote is one
//! character in a paragraph that holds the note's words; a contents block
//! lists headings or captions. Each change is one undo step.

use ledger_model::{Block, BlockId, BlockKind, Command, ContentsKind};

use super::{Caret, Session};
use crate::rich::{Attr, FIELD_CHAR, StyledText};

impl Session {
    /// A footnote with `text` in text block `id` at character `at`. Returns
    /// the caret just after its number.
    pub fn insert_note(&mut self, id: BlockId, at: usize, text: &str) -> Option<Caret> {
        let tb = self.text_block(id)?;
        let at = at.min(tb.text.len());
        let mut all = tb.text.clone();
        let tail = all.split_off(at);
        let mut mid = StyledText::plain(&FIELD_CHAR.to_string());
        mid.attrs[0] = Attr { note: Some(text.into()), ..Attr::default() };
        all.append(mid);
        all.append(tail);
        self.end_typing();
        self.type_text(id, all, at + 1);
        self.end_typing();
        Some(Caret::at(id, at + 1))
    }

    /// The footnote right before character `at` of block `id` (where the caret
    /// is after typing its number), or right after it: its position and words.
    pub fn note_near(&self, id: BlockId, at: usize) -> Option<(usize, String)> {
        let tb = self.text_block(id)?;
        [at.checked_sub(1), Some(at)]
            .into_iter()
            .flatten()
            .find_map(|i| tb.text.attrs.get(i).and_then(|a| a.note.as_ref()).map(|n| (i, n.to_string())))
    }

    /// Change the words of the footnote at character `at` of block `id`.
    pub fn set_note(&mut self, id: BlockId, at: usize, text: &str) -> bool {
        let Some(mut tb) = self.text_block(id) else { return false };
        match tb.text.attrs.get_mut(at) {
            Some(a) if a.note.as_deref().is_some_and(|n| n != text) => a.note = Some(text.into()),
            _ => return false,
        }
        self.end_typing();
        self.apply(Command::SetBlock { id, kind: tb.to_kind() }).is_ok()
    }

    /// A contents block after block `after` (at the start if `None`, where a
    /// table of contents usually goes).
    pub fn insert_contents(&mut self, after: Option<BlockId>, kind: ContentsKind) -> Option<BlockId> {
        if self.is_read_only() {
            return None;
        }
        let index = after.and_then(|a| self.doc.block_index(a)).map_or(0, |i| i + 1);
        let id = self.doc.ids.block();
        self.apply(Command::InsertBlock { index, block: Block { id, kind: BlockKind::Contents { contents: kind } } }).ok()?;
        Some(id)
    }
}
