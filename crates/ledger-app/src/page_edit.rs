//! Typing on the page (P8-S2 foundation; P8-S4 completes it): a caret in a
//! paragraph or heading, given as block and character offset, and the edits a
//! key makes there. Everything goes through `Session`, so typing on the page is
//! undone in the same word-sized steps as typing in the block column. No egui.

use ledger_model::{BlockId, DocPos, DocRange, TextStyle};

use crate::rich::{Attr, StyledText};
use crate::session::{Caret, Session};

/// Where the caret is on the page: before character `offset` of a text block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageCaret {
    pub block: BlockId,
    pub offset: usize,
}

/// What a key does at the caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Insert(String),
    /// Typed text with a style chosen at the caret (Ctrl+B before typing, P8-S5).
    InsertStyled(String, TextStyle),
    Backspace,
    Delete,
    Left,
    Right,
    /// Up and down need the layout: see `page_select`.
    Up,
    Down,
    /// Ctrl+arrows, Home, End, Ctrl+Home, Ctrl+End, Ctrl+Backspace, Ctrl+Delete (P8-S7): see `page_select`.
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocStart,
    DocEnd,
    WordBackspace,
    WordDelete,
    /// Ctrl+Up and Ctrl+Down: to the start of the paragraph, or of the one before or after.
    ParaUp,
    ParaDown,
    PageUp,
    PageDown,
    /// Tab and Shift+Tab in a list item: one level deeper or shallower (P9-S2).
    ListLevel(bool),
}

impl PageCaret {
    pub fn pos(self) -> DocPos {
        DocPos::new(self.block, self.offset)
    }
}

/// Where the caret or selection goes after a session edit: a caret in text, or
/// a table or chart selected whole (Backspace below a table selects it).
fn to_range(c: Caret) -> DocRange {
    match c {
        Caret::Text { block, end, .. } => DocRange::caret(DocPos::new(block, end)),
        Caret::Block(b) => DocRange::new(DocPos::new(b, 0), DocPos::new(b, 1)),
    }
}

/// Apply `key` at `at`; returns where the caret goes (`None` when it leaves text,
/// for example after joining into a table's place).
pub fn apply(session: &mut Session, at: PageCaret, key: &Key) -> Option<PageCaret> {
    let r = apply_range(session, at, key)?;
    r.is_collapsed().then_some(PageCaret { block: r.focus.block, offset: r.focus.offset })
}

/// Like [`apply`], but a table or chart the caret runs into comes back selected.
pub fn apply_range(session: &mut Session, at: PageCaret, key: &Key) -> Option<DocRange> {
    let caret = |c: PageCaret| DocRange::caret(c.pos());
    let tb = session.text_block(at.block)?;
    let len = tb.text.len();
    let offset = at.offset.min(len);
    match key {
        // Enter in an empty list item, or Backspace at its start, ends the list there (P9-S2).
        Key::Insert(t) if t == "\n" && len == 0 && tb.list.is_some() => {
            session.end_list(at.block);
            Some(caret(at))
        }
        Key::Backspace if offset == 0 && tb.list.is_some() => {
            session.end_list(at.block);
            Some(caret(at))
        }
        Key::Insert(_) | Key::InsertStyled(..) => {
            let (s, style) = match key {
                Key::InsertStyled(s, style) => (s, *style),
                Key::Insert(s) => (s, tb.text.style_for_insert_at(offset)),
                _ => unreachable!(),
            };
            let mut text = tb.text.clone();
            let tail = text.split_off(offset);
            let added = s.chars().count();
            text.append(StyledText { text: s.clone(), attrs: vec![Attr { style, ..Attr::default() }; added] });
            text.append(tail);
            match session.type_text(at.block, text, offset + added) {
                Some(c) => Some(to_range(c)),
                None => Some(caret(PageCaret { block: at.block, offset: offset + added })),
            }
        }
        Key::Backspace if offset > 0 => {
            let mut text = tb.text.clone();
            text.remove(offset - 1, offset);
            session.type_text(at.block, text, offset - 1);
            Some(caret(PageCaret { block: at.block, offset: offset - 1 }))
        }
        Key::Backspace => session.join_backward(at.block).map(to_range),
        Key::Delete if offset < len => {
            let mut text = tb.text.clone();
            text.remove(offset, offset + 1);
            session.type_text(at.block, text, offset);
            Some(caret(PageCaret { block: at.block, offset }))
        }
        Key::Delete => session.join_forward(at.block).map(to_range).or(Some(caret(at))),
        Key::Left if offset > 0 => {
            session.end_typing();
            Some(caret(PageCaret { block: at.block, offset: offset - 1 }))
        }
        Key::Right if offset < len => {
            session.end_typing();
            Some(caret(PageCaret { block: at.block, offset: offset + 1 }))
        }
        // Into the neighbouring text block.
        Key::Left | Key::Right => {
            session.end_typing();
            let up = *key == Key::Left;
            let next = session.neighbour(at.block, up)?;
            match session.text_block(next) {
                Some(t) => Some(caret(PageCaret { block: next, offset: if up { t.text.len() } else { 0 } })),
                None => Some(caret(at)),
            }
        }
        // Moves that need the layout or the document are done by `page_select`.
        _ => Some(caret(at)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::{Block, BlockKind, Document, Paragraph};

    fn session(texts: &[&str]) -> Session {
        let mut doc = Document::new("t");
        for t in texts {
            let id = doc.ids.block();
            doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(*t) } });
        }
        Session::with_document(doc)
    }

    fn text(s: &Session, i: usize) -> String {
        s.text_block(s.doc.blocks[i].id).unwrap().text.text
    }

    #[test]
    fn typing_inserts_at_the_caret_and_undo_takes_a_word() {
        let mut s = session(&["Hello world"]);
        let b = s.doc.blocks[0].id;
        let mut c = PageCaret { block: b, offset: 5 };
        for ch in [",", " ", "d", "e", "a", "r"] {
            c = apply(&mut s, c, &Key::Insert(ch.into())).unwrap();
        }
        assert_eq!(text(&s, 0), "Hello, dear world");
        assert_eq!(c.offset, 11);
        assert!(s.undo());
        assert_eq!(text(&s, 0), "Hello,  world", "one step per word: \"dear\" goes");
    }

    #[test]
    fn enter_splits_and_backspace_joins() {
        let mut s = session(&["Hello world"]);
        let b = s.doc.blocks[0].id;
        let c = apply(&mut s, PageCaret { block: b, offset: 5 }, &Key::Insert("\n".into())).unwrap();
        assert_eq!(s.doc.blocks.len(), 2);
        assert_eq!((text(&s, 0), text(&s, 1)), ("Hello".to_string(), " world".to_string()));
        assert_eq!(c, PageCaret { block: s.doc.blocks[1].id, offset: 0 });
        let c = apply(&mut s, c, &Key::Backspace).unwrap();
        assert_eq!(text(&s, 0), "Hello world");
        assert_eq!(c, PageCaret { block: b, offset: 5 });
    }

    #[test]
    fn delete_and_arrows() {
        let mut s = session(&["ab", "cd"]);
        let (a, d) = (s.doc.blocks[0].id, s.doc.blocks[1].id);
        let c = apply(&mut s, PageCaret { block: a, offset: 0 }, &Key::Delete).unwrap();
        assert_eq!(text(&s, 0), "b");
        let c = apply(&mut s, c, &Key::Right).unwrap();
        let c = apply(&mut s, c, &Key::Right).unwrap();
        assert_eq!(c, PageCaret { block: d, offset: 0 }, "past the end goes to the next block");
        let c = apply(&mut s, c, &Key::Left).unwrap();
        assert_eq!(c, PageCaret { block: a, offset: 1 });
    }
}
