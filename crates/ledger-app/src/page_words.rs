//! Words, lines and the whole document as units for the page's keys and
//! clicks (P8-S7): Ctrl+arrows, Ctrl+Backspace and Delete, double and triple
//! click. No egui. Offsets count characters; a live field is one character and
//! counts as part of a word.

use ledger_model::{BlockId, DocPos, DocRange, block_len};

use crate::page_select::step;
use crate::rich::FIELD_CHAR;
use crate::session::Session;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Punct,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' || c == FIELD_CHAR {
        Class::Word
    } else {
        Class::Punct
    }
}

/// Where Ctrl+Right goes from `at`: past the rest of this word or run of
/// punctuation, then past the spaces after it.
pub fn next_word(text: &[char], at: usize) -> usize {
    let mut i = at.min(text.len());
    if let Some(&c) = text.get(i)
        && class(c) != Class::Space
    {
        let k = class(c);
        while i < text.len() && class(text[i]) == k {
            i += 1;
        }
    }
    while i < text.len() && class(text[i]) == Class::Space {
        i += 1;
    }
    i
}

/// Where Ctrl+Left goes from `at`: back over spaces, then to the start of the
/// word or run of punctuation before them.
pub fn prev_word(text: &[char], at: usize) -> usize {
    let mut i = at.min(text.len());
    while i > 0 && class(text[i - 1]) == Class::Space {
        i -= 1;
    }
    if i > 0 {
        let k = class(text[i - 1]);
        while i > 0 && class(text[i - 1]) == k {
            i -= 1;
        }
    }
    i
}

/// The word under a click at gap `at` (what a double click selects): the run
/// of the same kind of character after the gap, or before it when the gap is
/// at the end or before a space. `None` in an empty paragraph.
pub fn word_at(text: &[char], at: usize) -> Option<(usize, usize)> {
    let at = at.min(text.len());
    let pick = match (text.get(at), at.checked_sub(1).and_then(|i| text.get(i))) {
        (Some(&c), _) if class(c) != Class::Space => at,
        (_, Some(_)) => at - 1,
        (Some(_), None) => at,
        (None, None) => return None,
    };
    let k = class(text[pick]);
    let (mut s, mut e) = (pick, pick + 1);
    while s > 0 && class(text[s - 1]) == k {
        s -= 1;
    }
    while e < text.len() && class(text[e]) == k {
        e += 1;
    }
    Some((s, e))
}

fn chars_of(session: &Session, block: BlockId) -> Option<Vec<char>> {
    session.text_block(block).map(|t| t.text.text.chars().collect())
}

/// The place Ctrl+Right (`forward`) or Ctrl+Left goes to from `pos`. At the end
/// or start of a block it goes on to the neighbouring one; beside a table or
/// chart it moves one place.
pub fn move_word(session: &Session, pos: DocPos, forward: bool) -> Option<DocPos> {
    let Some(text) = chars_of(session, pos.block) else { return step(&session.doc, pos, forward) };
    let at = pos.offset.min(text.len());
    let to = if forward { next_word(&text, at) } else { prev_word(&text, at) };
    if to != at {
        return Some(DocPos::new(pos.block, to));
    }
    step(&session.doc, pos, forward)
}

/// The word at `pos` as a selection (double click).
pub fn select_word(session: &Session, pos: DocPos) -> Option<DocRange> {
    let (s, e) = word_at(&chars_of(session, pos.block)?, pos.offset)?;
    Some(DocRange::new(DocPos::new(pos.block, s), DocPos::new(pos.block, e)))
}

/// The whole paragraph or heading at `pos` (triple click).
pub fn select_block(session: &Session, pos: DocPos) -> Option<DocRange> {
    let i = session.doc.block_index(pos.block)?;
    let len = block_len(&session.doc.blocks[i].kind);
    Some(DocRange::new(DocPos::new(pos.block, 0), DocPos::new(pos.block, len)))
}

/// A drag that began on a word (`first`) reached `to`: whole words from the
/// first one to the one under `to`, in either direction.
pub fn extend_by_word(session: &Session, first: DocRange, to: DocPos) -> DocRange {
    let doc = &session.doc;
    let key = |p: DocPos| (doc.block_index(p.block).unwrap_or(usize::MAX), p.offset);
    let (a, b) = if key(first.anchor) <= key(first.focus) { (first.anchor, first.focus) } else { (first.focus, first.anchor) };
    let word = select_word(session, to).unwrap_or(DocRange::caret(to));
    let (ws, we) = (word.anchor, word.focus);
    if key(to) < key(a) { DocRange::new(b, ws) } else { DocRange::new(a, we) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn a_drag_from_a_word_grows_by_whole_words_both_ways() {
        let s = {
            let mut doc = ledger_model::Document::new("t");
            let id = doc.ids.block();
            doc.blocks.push(ledger_model::Block { id, kind: ledger_model::BlockKind::Paragraph { para: ledger_model::Paragraph::plain("one two three four") } });
            Session::with_document(doc)
        };
        let b = s.doc.blocks[0].id;
        let p = |o| DocPos::new(b, o);
        let first = DocRange::new(p(4), p(7)); // "two"
        assert_eq!(extend_by_word(&s, first, p(14)), DocRange::new(p(4), p(18)), "to the end of the word under the pointer");
        assert_eq!(extend_by_word(&s, first, p(1)), DocRange::new(p(7), p(0)), "backwards: from the word's end to the start of the earlier word");
        assert_eq!(extend_by_word(&s, first, p(5)), DocRange::new(p(4), p(7)));
    }

    #[test]
    fn ctrl_right_goes_to_the_next_word_start() {
        let t = c("Net  profit, after tax");
        assert_eq!(next_word(&t, 0), 5, "past Net and its spaces");
        assert_eq!(next_word(&t, 5), 11, "past profit; the comma is its own stop");
        assert_eq!(next_word(&t, 11), 13, "past the comma and the space");
        assert_eq!(next_word(&t, 20), 22, "to the end");
        assert_eq!(next_word(&t, 22), 22);
    }

    #[test]
    fn ctrl_left_goes_to_the_word_start() {
        let t = c("Net  profit, after tax");
        assert_eq!(prev_word(&t, 22), 19);
        assert_eq!(prev_word(&t, 19), 13);
        assert_eq!(prev_word(&t, 13), 11, "the comma");
        assert_eq!(prev_word(&t, 11), 5);
        assert_eq!(prev_word(&t, 3), 0);
        assert_eq!(prev_word(&t, 0), 0);
    }

    #[test]
    fn a_field_is_part_of_a_word() {
        let t = c(&format!("Total {FIELD_CHAR}m next"));
        assert_eq!(next_word(&t, 6), 9, "the field and the m are one word");
        assert_eq!(word_at(&t, 6), Some((6, 8)));
    }

    #[test]
    fn double_click_picks_the_word_the_gap_touches() {
        let t = c("one  two");
        assert_eq!(word_at(&t, 1), Some((0, 3)));
        assert_eq!(word_at(&t, 3), Some((0, 3)), "the gap right after a word takes that word");
        assert_eq!(word_at(&t, 4), Some((3, 5)), "between two spaces: the spaces");
        assert_eq!(word_at(&t, 8), Some((5, 8)), "the end of the text");
        assert_eq!(word_at(&c(""), 0), None);
    }
}
