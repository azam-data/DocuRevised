//! Selecting on the page (P8-S4): a selection is a [`DocRange`] (anchor and
//! focus, block and character offset), so it runs across blocks and pages.
//! Keys with Shift move the focus; typing, Backspace and Delete replace or
//! remove what is selected, then go on as at a caret. No egui: the page view
//! passes in how to move a line up or down, which needs the layout.

use ledger_model::{DocPos, DocRange, Document, block_len, clamp};

use crate::page_edit::{self, Key, PageCaret};
use crate::page_words;
use crate::rich::FIELD_CHAR;
use crate::session::Session;

/// The next (or previous) place in the document, counting every place: each
/// character gap in text, and before and after a table, chart or page break.
pub fn step(doc: &Document, pos: DocPos, forward: bool) -> Option<DocPos> {
    let pos = clamp(doc, pos)?;
    let i = doc.block_index(pos.block)?;
    let len = block_len(&doc.blocks[i].kind);
    if forward {
        if pos.offset < len {
            return Some(DocPos::new(pos.block, pos.offset + 1));
        }
        doc.blocks.get(i + 1).map(|b| DocPos::new(b.id, 0))
    } else {
        if pos.offset > 0 {
            return Some(DocPos::new(pos.block, pos.offset - 1));
        }
        let b = doc.blocks.get(i.checked_sub(1)?)?;
        Some(DocPos::new(b.id, block_len(&b.kind)))
    }
}

fn is_text(session: &Session, pos: DocPos) -> bool {
    session.text_block(pos.block).is_some()
}

/// The whole document selected.
pub fn select_all(doc: &Document) -> Option<DocRange> {
    let first = doc.blocks.first()?;
    let last = doc.blocks.len() - 1;
    Some(DocRange::new(DocPos::new(first.id, 0), ledger_model::end_of(doc, last)))
}

/// What the page's layout is asked about a position (it needs the lines).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    /// One line up or down, keeping the column.
    Up,
    Down,
    /// The start or end of the line (Home, End).
    LineStart,
    LineEnd,
    /// About a screenful up or down (Page Up, Page Down).
    PageUp,
    PageDown,
}

/// What a key does to the selection `sel`. `shift` extends it. `layout`
/// answers questions that need the lines: where a line up or down is, where
/// the current line starts and ends. Returns the new selection; `None` when
/// there is nowhere for it to be.
pub fn press(
    session: &mut Session,
    sel: DocRange,
    key: &Key,
    shift: bool,
    layout: &mut dyn FnMut(DocPos, Probe) -> Option<DocPos>,
) -> Option<DocRange> {
    let sel = DocRange::new(clamp(&session.doc, sel.anchor)?, clamp(&session.doc, sel.focus)?);
    match key {
        Key::Insert(_) | Key::InsertStyled(..) | Key::Backspace | Key::Delete => {
            let mut at = sel.focus;
            if !sel.is_collapsed() {
                at = session.delete_range(sel)?;
                if !matches!(key, Key::Insert(_) | Key::InsertStyled(..)) {
                    return Some(DocRange::caret(at));
                }
            }
            if is_text(session, at) {
                return page_edit::apply_range(session, PageCaret { block: at.block, offset: at.offset }, key);
            }
            // A caret before or after a table or chart.
            match key {
                Key::Insert(s) | Key::InsertStyled(s, _) => session.paste_text(at, s).map(DocRange::caret),
                _ => Some(DocRange::new(DocPos::new(at.block, 0), DocPos::new(at.block, 1))),
            }
        }
        Key::ListLevel(deeper) => {
            let (a, b) = sel.ordered(&session.doc)?;
            let (i, j) = (session.doc.block_index(a.block)?, session.doc.block_index(b.block)?);
            let ids: Vec<_> = session.doc.blocks[i..=j].iter().map(|b| b.id).collect();
            session.list_level(&ids, *deeper);
            Some(sel)
        }
        Key::Left | Key::Right => {
            let forward = *key == Key::Right;
            session.end_typing();
            if shift {
                let focus = step(&session.doc, sel.focus, forward).unwrap_or(sel.focus);
                return Some(DocRange::new(sel.anchor, focus));
            }
            if !sel.is_collapsed() {
                let (s, e) = sel.ordered(&session.doc)?;
                return Some(DocRange::caret(if forward { e } else { s }));
            }
            if is_text(session, sel.focus) {
                return page_edit::apply_range(session, PageCaret { block: sel.focus.block, offset: sel.focus.offset }, key);
            }
            // From beside a table to the nearest text.
            let mut p = sel.focus;
            while let Some(n) = step(&session.doc, p, forward) {
                p = n;
                if is_text(session, p) {
                    return Some(DocRange::caret(p));
                }
            }
            Some(sel)
        }
        Key::WordBackspace | Key::WordDelete => {
            let forward = *key == Key::WordDelete;
            if sel.is_collapsed() && is_text(session, sel.focus) {
                let to = page_words::move_word(session, sel.focus, forward).filter(|p| is_text(session, *p));
                if let Some(to) = to {
                    let at = session.delete_range(DocRange::new(sel.focus, to))?;
                    return Some(DocRange::caret(at));
                }
            }
            let plain = if forward { Key::Delete } else { Key::Backspace };
            press(session, sel, &plain, shift, layout)
        }
        Key::WordLeft | Key::WordRight => {
            session.end_typing();
            let to = page_words::move_word(session, sel.focus, *key == Key::WordRight).unwrap_or(sel.focus);
            Some(moved(sel, to, shift))
        }
        Key::LineStart | Key::LineEnd => {
            session.end_typing();
            let end = *key == Key::LineEnd;
            let to = if is_text(session, sel.focus) { layout(sel.focus, if end { Probe::LineEnd } else { Probe::LineStart }) } else { None };
            let mut to = to.unwrap_or(sel.focus);
            // At a wrapped line's end the caret stays before the space the line broke at.
            if end && to.offset > 0 && to.offset > sel.focus.offset && session.text_block(to.block).is_some_and(|t| t.text.text.chars().nth(to.offset - 1) == Some(' ')) {
                to.offset -= 1;
            }
            Some(moved(sel, to, shift))
        }
        Key::DocStart | Key::DocEnd => {
            session.end_typing();
            let doc = &session.doc;
            let to = if *key == Key::DocStart {
                doc.blocks.first().map(|b| DocPos::new(b.id, 0))
            } else {
                doc.blocks.len().checked_sub(1).map(|i| ledger_model::end_of(doc, i))
            };
            Some(moved(sel, to.unwrap_or(sel.focus), shift))
        }
        Key::ParaUp | Key::ParaDown => {
            session.end_typing();
            let doc = &session.doc;
            let i = doc.block_index(sel.focus.block)?;
            let to = if *key == Key::ParaUp {
                if sel.focus.offset > 0 && is_text(session, sel.focus) {
                    Some(DocPos::new(sel.focus.block, 0))
                } else {
                    nearest_text(doc, session, DocPos::new(sel.focus.block, 0), false).map(|p| DocPos::new(p.block, 0))
                }
            } else {
                nearest_text(doc, session, ledger_model::end_of(doc, i), true).or_else(|| doc.blocks.len().checked_sub(1).map(|l| ledger_model::end_of(doc, l)))
            };
            Some(moved(sel, to.unwrap_or(sel.focus), shift))
        }
        Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
            session.end_typing();
            let up = matches!(key, Key::Up | Key::PageUp);
            let probe = match key {
                Key::Up => Probe::Up,
                Key::Down => Probe::Down,
                Key::PageUp => Probe::PageUp,
                _ => Probe::PageDown,
            };
            // From beside a table, or onto one: on to the nearest text that way.
            let to = if is_text(session, sel.focus) { layout(sel.focus, probe) } else { nearest_text(&session.doc, session, sel.focus, !up) };
            // Onto a table or chart: it is selected (the page enters a table's cells).
            if let Some(p) = to.filter(|p| !is_text(session, *p))
                && !shift
                && !matches!(key, Key::PageUp | Key::PageDown)
            {
                return Some(DocRange::new(DocPos::new(p.block, 0), DocPos::new(p.block, 1)));
            }
            let to = to.and_then(|p| if is_text(session, p) { Some(p) } else { nearest_text(&session.doc, session, p, !up) });
            match (to, shift) {
                (Some(p), true) => Some(DocRange::new(sel.anchor, p)),
                (Some(p), false) => Some(DocRange::caret(p)),
                // Nothing above the first line or below the last: go to its start or end.
                (None, _) => {
                    let i = session.doc.block_index(sel.focus.block)?;
                    let edge = if up { DocPos::new(sel.focus.block, 0) } else { ledger_model::end_of(&session.doc, i) };
                    Some(if shift { DocRange::new(sel.anchor, edge) } else { DocRange::caret(edge) })
                }
            }
        }
    }
}

/// The selection after the focus moved to `to`: extended with Shift, else a caret.
fn moved(sel: DocRange, to: DocPos, shift: bool) -> DocRange {
    if shift { DocRange::new(sel.anchor, to) } else { DocRange::caret(to) }
}

/// The first place in text from `pos` on (or back), `pos` itself excluded.
fn nearest_text(doc: &Document, session: &Session, pos: DocPos, forward: bool) -> Option<DocPos> {
    let mut p = pos;
    while let Some(n) = step(doc, p, forward) {
        if is_text(session, n) {
            return Some(n);
        }
        p = n;
    }
    None
}

/// The text of block `block` from `from` to `to`, fields as what they show.
pub fn text_slice(session: &Session, block: ledger_model::BlockId, from: usize, to: usize) -> String {
    let Some(tb) = session.text_block(block) else { return String::new() };
    let mut out = String::new();
    for (i, (c, a)) in tb.text.text.chars().zip(&tb.text.attrs).enumerate() {
        if i < from || i >= to {
            continue;
        }
        match (c, a.field) {
            (FIELD_CHAR, Some((t, r, col))) => out.push_str(&ledger_calc::show::field_text(&session.doc, session.calc(), t, r, col)),
            (FIELD_CHAR, None) if a.reference.is_some() => out.push_str(&session.ref_shown(a.reference.unwrap())),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::{Block, BlockKind, Paragraph, sample};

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

    fn text(s: &Session, i: usize) -> String {
        s.text_block(s.doc.blocks[i].id).unwrap().text.text
    }

    fn no_lines(_: DocPos, _: Probe) -> Option<DocPos> {
        None
    }

    #[test]
    fn shift_arrows_extend_across_blocks_and_typing_replaces() {
        let mut s = session(&["ab", "cd"]);
        let mut sel = DocRange::caret(pos(&s, 0, 1));
        for _ in 0..3 {
            sel = press(&mut s, sel, &Key::Right, true, &mut no_lines).unwrap();
        }
        assert_eq!(sel, DocRange::new(pos(&s, 0, 1), pos(&s, 1, 1)), "b, the paragraph end, c");
        let sel = press(&mut s, sel, &Key::Insert("X".into()), false, &mut no_lines).unwrap();
        assert_eq!(s.doc.blocks.len(), 1);
        assert_eq!(text(&s, 0), "aXd");
        assert_eq!(sel, DocRange::caret(pos(&s, 0, 2)));
        // Undo: the typing, then the delete.
        assert!(s.undo());
        assert_eq!(text(&s, 0), "ad");
        assert!(s.undo());
        assert_eq!((text(&s, 0), text(&s, 1)), ("ab".into(), "cd".into()));
    }

    #[test]
    fn backspace_deletes_the_selection_only() {
        let mut s = session(&["hello world"]);
        let sel = DocRange::new(pos(&s, 0, 5), pos(&s, 0, 11));
        let sel = press(&mut s, sel, &Key::Backspace, false, &mut no_lines).unwrap();
        assert_eq!(text(&s, 0), "hello");
        assert_eq!(sel, DocRange::caret(pos(&s, 0, 5)));
    }

    #[test]
    fn arrows_without_shift_collapse_to_an_end() {
        let mut s = session(&["abcdef"]);
        let sel = DocRange::new(pos(&s, 0, 4), pos(&s, 0, 1));
        assert_eq!(press(&mut s, sel, &Key::Left, false, &mut no_lines), Some(DocRange::caret(pos(&s, 0, 1))));
        assert_eq!(press(&mut s, sel, &Key::Right, false, &mut no_lines), Some(DocRange::caret(pos(&s, 0, 4))));
    }

    #[test]
    fn up_and_down_use_the_layout_and_stop_at_the_edges() {
        let mut s = session(&["one", "two"]);
        let (a, b) = (s.doc.blocks[0].id, s.doc.blocks[1].id);
        let mut lines = |p: DocPos, probe: Probe| match (p.block == a, probe == Probe::Up) {
            (true, false) => Some(DocPos::new(b, p.offset)),
            (false, true) => Some(DocPos::new(a, p.offset)),
            _ => None,
        };
        let start = DocRange::caret(pos(&s, 0, 2));
        let sel = press(&mut s, start, &Key::Down, true, &mut lines).unwrap();
        assert_eq!(sel, DocRange::new(pos(&s, 0, 2), pos(&s, 1, 2)));
        let sel = press(&mut s, sel, &Key::Down, false, &mut lines).unwrap();
        assert_eq!(sel, DocRange::caret(pos(&s, 1, 3)), "the last line: to its end");
    }

    #[test]
    fn typing_after_deleting_a_lone_table_makes_a_paragraph() {
        let mut s = Session::with_document(sample::document());
        let table = s.doc.blocks[1].id;
        let sel = DocRange::new(DocPos::new(table, 0), DocPos::new(table, 1));
        let tables = s.doc.tables.len();
        let sel = press(&mut s, sel, &Key::Insert("Z".into()), false, &mut no_lines).unwrap();
        assert_eq!(s.doc.tables.len(), tables - 1);
        let tb = s.text_block(sel.focus.block).expect("the caret is in text");
        assert!(tb.text.text.contains('Z'));
    }

    #[test]
    fn backspace_below_a_table_selects_it_then_deletes_it() {
        let mut s = Session::with_document(sample::document());
        // Block 2 is the paragraph after the table.
        let start = DocRange::caret(pos(&s, 2, 0));
        let sel = press(&mut s, start, &Key::Backspace, false, &mut no_lines).unwrap();
        let table = s.doc.blocks[1].id;
        assert_eq!(sel, DocRange::new(DocPos::new(table, 0), DocPos::new(table, 1)));
        let tables = s.doc.tables.len();
        press(&mut s, sel, &Key::Backspace, false, &mut no_lines).unwrap();
        assert_eq!(s.doc.tables.len(), tables - 1);
    }

    #[test]
    fn step_visits_both_sides_of_a_table() {
        let s = Session::with_document(sample::document());
        let heading_end = ledger_model::end_of(&s.doc, 0);
        let table = s.doc.blocks[1].id;
        let a = step(&s.doc, heading_end, true).unwrap();
        assert_eq!(a, DocPos::new(table, 0));
        assert_eq!(step(&s.doc, a, true).unwrap(), DocPos::new(table, 1));
        assert_eq!(step(&s.doc, DocPos::new(table, 1), true).unwrap(), pos(&s, 2, 0));
        assert_eq!(step(&s.doc, pos(&s, 2, 0), false).unwrap(), DocPos::new(table, 1));
        assert!(select_all(&s.doc).is_some());
    }

    #[test]
    fn word_keys_cross_paragraphs_and_ctrl_backspace_deletes_a_word() {
        let mut s = session(&["net profit", "after tax"]);
        let end = DocRange::caret(pos(&s, 0, 10));
        let sel = press(&mut s, end, &Key::WordRight, false, &mut no_lines).unwrap();
        assert_eq!(sel, DocRange::caret(pos(&s, 1, 0)), "from a paragraph end to the next paragraph");
        let sel = press(&mut s, sel, &Key::WordRight, true, &mut no_lines).unwrap();
        assert_eq!(sel, DocRange::new(pos(&s, 1, 0), pos(&s, 1, 6)), "Shift extends by a word");
        let at = DocRange::caret(pos(&s, 0, 10));
        let sel = press(&mut s, at, &Key::WordBackspace, false, &mut no_lines).unwrap();
        assert_eq!(text(&s, 0), "net ");
        assert_eq!(sel, DocRange::caret(pos(&s, 0, 4)));
        let at = DocRange::caret(pos(&s, 0, 0));
        let sel = press(&mut s, at, &Key::WordDelete, false, &mut no_lines).unwrap();
        assert_eq!(text(&s, 0), "");
        assert_eq!(sel, DocRange::caret(pos(&s, 0, 0)));
        assert!(s.undo(), "a word delete is an undo step of its own");
        assert_eq!(text(&s, 0), "net ");
    }

    #[test]
    fn home_end_use_the_layout_and_stay_before_the_space_a_line_broke_at() {
        let mut s = session(&["one two three"]);
        let b = s.doc.blocks[0].id;
        // A layout whose first line is "one two " (characters 0..8).
        let mut lines = |p: DocPos, probe: Probe| match probe {
            Probe::LineStart => Some(DocPos::new(p.block, 0)),
            Probe::LineEnd => Some(DocPos::new(p.block, 8)),
            _ => None,
        };
        let start = DocRange::caret(DocPos::new(b, 2));
        assert_eq!(press(&mut s, start, &Key::LineEnd, false, &mut lines), Some(DocRange::caret(DocPos::new(b, 7))));
        assert_eq!(press(&mut s, start, &Key::LineStart, true, &mut lines), Some(DocRange::new(DocPos::new(b, 2), DocPos::new(b, 0))));
        assert_eq!(press(&mut s, start, &Key::DocEnd, false, &mut lines), Some(DocRange::caret(DocPos::new(b, 13))));
        assert_eq!(press(&mut s, DocRange::caret(DocPos::new(b, 5)), &Key::DocStart, true, &mut lines), Some(DocRange::new(DocPos::new(b, 5), DocPos::new(b, 0))));
    }
}
