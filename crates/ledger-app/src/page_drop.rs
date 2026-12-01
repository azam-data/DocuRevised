//! Drag and drop of selected text on the page (P8-S7): drag a selection to
//! move it, hold Ctrl to copy it. A move is one undo step. No egui.

use ledger_model::{Command, DocPos, DocRange, Document, clamp, copy_range, delete_range, paste};

use crate::session::Session;

fn key(doc: &Document, p: DocPos) -> (usize, usize) {
    (doc.block_index(p.block).unwrap_or(usize::MAX), p.offset)
}

/// Whether `pos` lies on the selection (its ends included): a press there
/// starts a drag of the text instead of a new selection.
pub fn contains(doc: &Document, range: DocRange, pos: DocPos) -> bool {
    let Some((s, e)) = range.ordered(doc) else { return false };
    let p = key(doc, pos);
    !range.is_collapsed() && p >= key(doc, s) && p <= key(doc, e)
}

/// Move `range` to `to` (or copy it there). Returns what is selected after:
/// the text in its new place. `None` when `to` is inside the selection or
/// nothing can be dropped there.
pub fn drop_text(session: &mut Session, range: DocRange, to: DocPos, copy: bool) -> Option<DocRange> {
    session.end_typing();
    let doc = &session.doc;
    let (s, e) = range.ordered(doc)?;
    let to = clamp(doc, to)?;
    if contains(doc, range, to) {
        return None;
    }
    let frag = copy_range(doc, range)?;
    let mut ids = doc.ids.clone();
    if copy {
        let (cmd, end) = paste(doc, &mut ids, to, &frag)?;
        session.apply(cmd).ok()?;
        session.doc.ids = ids;
        return Some(DocRange::new(to, end));
    }
    let (del, _) = delete_range(doc, &mut ids, range)?;
    let mut after = doc.clone();
    del.clone().apply(&mut after).ok()?;
    // Where `to` is once the text before it is gone.
    let to = if key(doc, to) > key(doc, e) && to.block == e.block {
        if s.block == e.block {
            DocPos::new(to.block, to.offset - (e.offset - s.offset))
        } else {
            DocPos::new(s.block, s.offset + (to.offset - e.offset))
        }
    } else {
        to
    };
    let (ins, end) = paste(&after, &mut ids, to, &frag)?;
    session.apply(Command::Batch(vec![del, ins])).ok()?;
    session.doc.ids = ids;
    Some(DocRange::new(to, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::{Block, BlockKind, Paragraph};

    fn session(texts: &[&str]) -> Session {
        let mut doc = Document::new("t");
        for t in texts {
            let id = doc.ids.block();
            doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(*t) } });
        }
        Session::with_document(doc)
    }

    fn pos(s: &Session, i: usize, o: usize) -> DocPos {
        DocPos::new(s.doc.blocks[i].id, o)
    }

    fn texts(s: &Session) -> Vec<String> {
        (0..s.doc.blocks.len()).map(|i| s.text_block(s.doc.blocks[i].id).unwrap().text.text).collect()
    }

    #[test]
    fn a_word_moves_forward_and_one_undo_puts_it_back() {
        let mut s = session(&["one two three"]);
        let sel = DocRange::new(pos(&s, 0, 0), pos(&s, 0, 4));
        let to = pos(&s, 0, 13);
        let after = drop_text(&mut s, sel, to, false).unwrap();
        assert_eq!(texts(&s), ["two threeone "]);
        assert_eq!(after, DocRange::new(pos(&s, 0, 9), pos(&s, 0, 13)), "the moved text stays selected");
        assert!(s.undo());
        assert_eq!(texts(&s), ["one two three"], "one step undoes the whole move");
    }

    #[test]
    fn a_word_moves_back_to_another_paragraph() {
        let mut s = session(&["alpha", "beta gamma"]);
        let sel = DocRange::new(pos(&s, 1, 4), pos(&s, 1, 10));
        let to = pos(&s, 0, 0);
        let after = drop_text(&mut s, sel, to, false).unwrap();
        assert_eq!(texts(&s), [" gammaalpha", "beta"]);
        assert_eq!(after, DocRange::new(pos(&s, 0, 0), pos(&s, 0, 6)));
    }

    #[test]
    fn a_selection_over_two_paragraphs_moves_to_a_later_one() {
        let mut s = session(&["ab", "cd", "efgh"]);
        let sel = DocRange::new(pos(&s, 0, 1), pos(&s, 1, 1));
        let to = pos(&s, 2, 2);
        drop_text(&mut s, sel, to, false).unwrap();
        assert_eq!(texts(&s), ["ad", "efb", "cgh"]);
    }

    #[test]
    fn ctrl_copies_and_leaves_the_original() {
        let mut s = session(&["one two"]);
        let sel = DocRange::new(pos(&s, 0, 0), pos(&s, 0, 3));
        let to = pos(&s, 0, 7);
        drop_text(&mut s, sel, to, true).unwrap();
        assert_eq!(texts(&s), ["one twoone"]);
        assert!(s.undo());
        assert_eq!(texts(&s), ["one two"]);
    }

    #[test]
    fn dropping_inside_the_selection_does_nothing() {
        let mut s = session(&["one two"]);
        let sel = DocRange::new(pos(&s, 0, 0), pos(&s, 0, 5));
        assert!(contains(&s.doc, sel, pos(&s, 0, 3)));
        let to = pos(&s, 0, 3);
        assert!(drop_text(&mut s, sel, to, false).is_none());
        assert!(!contains(&s.doc, sel, pos(&s, 0, 6)));
        assert_eq!(texts(&s), ["one two"]);
    }
}
