//! Typing on the page (P8-S2 foundation; P8-S4 completes it): a caret in a
//! paragraph or heading, given as block and character offset, and the edits a
//! key makes there. Everything goes through `Session`, so typing on the page is
//! undone in the same word-sized steps as typing in the block column. No egui.

use ledger_model::BlockId;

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
    Backspace,
    Delete,
    Left,
    Right,
}

fn from_caret(c: Caret) -> Option<PageCaret> {
    match c {
        Caret::Text { block, end, .. } => Some(PageCaret { block, offset: end }),
        Caret::Block(_) => None,
    }
}

/// Apply `key` at `at`; returns where the caret goes (`None` when it leaves text,
/// for example after joining into a table's place).
pub fn apply(session: &mut Session, at: PageCaret, key: &Key) -> Option<PageCaret> {
    let tb = session.text_block(at.block)?;
    let len = tb.text.len();
    let offset = at.offset.min(len);
    match key {
        Key::Insert(s) => {
            let style = tb.text.style_for_insert_at(offset);
            let mut text = tb.text.clone();
            let tail = text.split_off(offset);
            let added = s.chars().count();
            text.append(StyledText { text: s.clone(), attrs: vec![Attr { style, field: None }; added] });
            text.append(tail);
            match session.type_text(at.block, text, offset + added) {
                Some(c) => from_caret(c),
                None => Some(PageCaret { block: at.block, offset: offset + added }),
            }
        }
        Key::Backspace if offset > 0 => {
            let mut text = tb.text.clone();
            text.remove(offset - 1, offset);
            session.type_text(at.block, text, offset - 1);
            Some(PageCaret { block: at.block, offset: offset - 1 })
        }
        Key::Backspace => session.join_backward(at.block).and_then(from_caret),
        Key::Delete if offset < len => {
            let mut text = tb.text.clone();
            text.remove(offset, offset + 1);
            session.type_text(at.block, text, offset);
            Some(PageCaret { block: at.block, offset })
        }
        Key::Delete => session.join_forward(at.block).and_then(from_caret).or(Some(at)),
        Key::Left if offset > 0 => {
            session.end_typing();
            Some(PageCaret { block: at.block, offset: offset - 1 })
        }
        Key::Right if offset < len => {
            session.end_typing();
            Some(PageCaret { block: at.block, offset: offset + 1 })
        }
        // Into the neighbouring text block.
        Key::Left | Key::Right => {
            session.end_typing();
            let up = *key == Key::Left;
            let next = session.neighbour(at.block, up)?;
            match session.text_block(next) {
                Some(t) => Some(PageCaret { block: next, offset: if up { t.text.len() } else { 0 } }),
                None => Some(at),
            }
        }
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
