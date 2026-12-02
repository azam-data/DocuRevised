//! Styling, alignment and fields on a page selection (P8-S5). A selection is a
//! `DocRange`; bold, italic, underline and alignment go through the range
//! commands of P8-S3, so each is one undo step. With only a caret, a style
//! change waits in a [`Pending`] and applies to the next text typed there. A
//! live field is one character in the text, so it is selected, moved over and
//! deleted like any other. No egui.

use ledger_model::{Alignment, DocPos, DocRange, StyleProp, TextStyle};

use crate::page_edit::PageCaret;
use crate::rich::FieldRef;
use crate::session::{Caret, Session};

/// A style chosen at a caret, for the text typed there next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    pub at: DocPos,
    pub style: TextStyle,
}

/// Turn bold, italic or underline on for the selection, or off if all of it
/// has it. At a caret nothing changes yet: the style waits in `pending`.
pub fn toggle_style(session: &mut Session, sel: DocRange, prop: StyleProp, pending: &mut Option<Pending>) -> bool {
    if !sel.is_collapsed() {
        *pending = None;
        session.end_typing();
        return session.style_range(sel, prop);
    }
    let at = sel.focus;
    let Some(tb) = session.text_block(at.block) else { return false };
    let mut style = match *pending {
        Some(p) if p.at == at => p.style,
        _ => tb.text.style_for_insert_at(at.offset),
    };
    let on = !prop.get(&style);
    prop.set(&mut style, on);
    session.end_typing();
    *pending = Some(Pending { at, style });
    true
}

/// Align every paragraph the selection touches.
pub fn align(session: &mut Session, sel: DocRange, align: Alignment) -> bool {
    session.end_typing();
    session.align_range(sel, align)
}

/// Put a field for `cell` at the caret, replacing a selection. Returns where
/// the caret goes: just after the field.
pub fn insert_field(session: &mut Session, sel: DocRange, (table, row, col): FieldRef) -> Option<DocRange> {
    let at = if sel.is_collapsed() { sel.focus } else { session.delete_range(sel)? };
    let PageCaret { block, offset } = PageCaret { block: at.block, offset: at.offset };
    session.text_block(block)?;
    match session.insert_field(block, offset, table, row, col)? {
        Caret::Text { block, end, .. } => Some(DocRange::caret(DocPos::new(block, end))),
        Caret::Block(_) => None,
    }
}

/// Put a cross-reference at the caret, replacing a selection (P9-S4).
pub fn insert_ref(session: &mut Session, sel: DocRange, target: ledger_model::BlockId, page: bool) -> Option<DocRange> {
    let at = if sel.is_collapsed() { sel.focus } else { session.delete_range(sel)? };
    session.text_block(at.block)?;
    match session.insert_ref(at.block, at.offset, target, page)? {
        Caret::Text { block, end, .. } => Some(DocRange::caret(DocPos::new(block, end))),
        Caret::Block(_) => None,
    }
}

/// A formatting command for the page selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Style(StyleProp),
    Align(Alignment),
    Field(FieldRef),
    /// A cross-reference to a heading or caption, `true` for its page (P9-S4).
    Ref(ledger_model::BlockId, bool),
}

/// Carry out `f` on `sel`; `out` takes the selection afterwards. False if nothing changed.
pub fn run(session: &mut Session, sel: DocRange, f: Format, pending: &mut Option<Pending>, out: &mut Option<DocRange>) -> bool {
    if session.is_read_only() {
        return false;
    }
    match f {
        Format::Style(prop) => toggle_style(session, sel, prop, pending),
        Format::Align(a) => align(session, sel, a),
        Format::Ref(target, page) => match insert_ref(session, sel, target, page) {
            Some(r) => {
                *pending = None;
                *out = Some(r);
                true
            }
            None => false,
        },
        Format::Field(cell) => match insert_field(session, sel, cell) {
            Some(r) => {
                *pending = None;
                *out = Some(r);
                true
            }
            None => false,
        },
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

    fn bold_at(s: &Session, i: usize, at: usize) -> bool {
        s.text_block(s.doc.blocks[i].id).unwrap().text.attrs[at].style.bold
    }

    #[test]
    fn bold_on_a_selection_toggles_and_undoes_in_one_step() {
        let mut s = session(&["Hello world", "second"]);
        let (a, b) = (s.doc.blocks[0].id, s.doc.blocks[1].id);
        let sel = DocRange::new(DocPos::new(a, 6), DocPos::new(b, 3));
        let mut pending = None;
        assert!(toggle_style(&mut s, sel, StyleProp::Bold, &mut pending));
        assert!(!bold_at(&s, 0, 5) && bold_at(&s, 0, 6) && bold_at(&s, 1, 2) && !bold_at(&s, 1, 3));
        assert!(toggle_style(&mut s, sel, StyleProp::Bold, &mut pending), "all bold: off again");
        assert!(!bold_at(&s, 0, 6));
        assert!(s.undo() && bold_at(&s, 0, 6), "one undo step each");
    }

    #[test]
    fn bold_at_a_caret_waits_for_the_next_text() {
        let mut s = session(&["Hello"]);
        let a = s.doc.blocks[0].id;
        let caret = DocRange::caret(DocPos::new(a, 5));
        let mut pending = None;
        assert!(toggle_style(&mut s, caret, StyleProp::Bold, &mut pending));
        let p = pending.expect("waiting");
        assert!(p.style.bold && p.at == caret.focus);
        assert!(!bold_at(&s, 0, 4), "nothing changed yet");
        assert!(toggle_style(&mut s, caret, StyleProp::Bold, &mut pending));
        assert!(!pending.unwrap().style.bold, "a second press turns it off again");
    }

    #[test]
    fn a_field_goes_in_as_one_character_and_is_one_undo_step() {
        let mut s = Session::with_document(ledger_model::sample::document());
        let BlockKind::Paragraph { para } = &s.doc.blocks[2].kind else { panic!() };
        let Some(ledger_model::Run::Field { table, row, col }) = para.runs.iter().find(|r| matches!(r, ledger_model::Run::Field { .. }))
        else {
            panic!("no field")
        };
        let cell = (*table, *row, *col);
        let b = s.doc.blocks[2].id;
        let len = s.text_block(b).unwrap().text.len();
        let after = insert_field(&mut s, DocRange::caret(DocPos::new(b, 0)), cell).unwrap();
        assert_eq!(after, DocRange::caret(DocPos::new(b, 1)));
        assert_eq!(s.text_block(b).unwrap().text.len(), len + 1);
        // Backspace removes the whole field.
        let c = crate::page_edit::apply(&mut s, PageCaret { block: b, offset: 1 }, &crate::page_edit::Key::Backspace).unwrap();
        assert_eq!((c.offset, s.text_block(b).unwrap().text.len()), (0, len));
        // With a selection the field replaces it.
        let sel = DocRange::new(DocPos::new(b, 0), DocPos::new(b, 3));
        assert!(insert_field(&mut s, sel, cell).is_some());
        assert_eq!(s.text_block(b).unwrap().text.len(), len - 3 + 1);
    }

    #[test]
    fn alignment_covers_every_paragraph_in_the_selection() {
        let mut s = session(&["one", "two", "three"]);
        let ids: Vec<_> = s.doc.blocks.iter().map(|b| b.id).collect();
        let sel = DocRange::new(DocPos::new(ids[0], 1), DocPos::new(ids[1], 1));
        assert!(align(&mut s, sel, Alignment::Center));
        let al = |s: &Session, i: usize| match &s.doc.blocks[i].kind {
            BlockKind::Paragraph { para } => para.align,
            _ => unreachable!(),
        };
        assert_eq!((al(&s, 0), al(&s, 1)), (Alignment::Center, Alignment::Center));
        assert_ne!(al(&s, 2), Alignment::Center);
    }
}
