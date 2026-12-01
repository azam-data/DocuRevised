//! Sections for the outline panel (P8-S8): a heading and the blocks under it
//! up to the next heading of the same or a higher level. Moving one is one
//! undo step. No egui.

use std::ops::Range;

use ledger_model::{BlockId, BlockKind, Command, Document};

use crate::session::Session;

/// The level of the heading `block`, if it is one.
pub fn level_of(doc: &Document, block: BlockId) -> Option<u8> {
    match doc.blocks.get(doc.block_index(block)?)?.kind {
        BlockKind::Heading { level, .. } => Some(level),
        _ => None,
    }
}

/// The blocks of the section headed by `heading` (the heading included).
pub fn section_range(doc: &Document, heading: BlockId) -> Option<Range<usize>> {
    let start = doc.block_index(heading)?;
    let level = level_of(doc, heading)?;
    let end = doc.blocks[start + 1..]
        .iter()
        .position(|b| matches!(b.kind, BlockKind::Heading { level: l, .. } if l <= level))
        .map_or(doc.blocks.len(), |n| start + 1 + n);
    Some(start..end)
}

impl Session {
    /// Move the section of heading `from` onto the section of heading `onto`:
    /// after it when it was above, before it when it was below. One undo step.
    /// Nothing happens when `onto` is inside `from`.
    pub fn move_section(&mut self, from: BlockId, onto: BlockId) -> bool {
        let doc = &self.doc;
        let (Some(a), Some(b)) = (section_range(doc, from), section_range(doc, onto)) else { return false };
        if a.start == b.start || (a.start..a.end).contains(&b.start) {
            return false;
        }
        let ids: Vec<BlockId> = doc.blocks.iter().map(|x| x.id).collect();
        let moved: Vec<BlockId> = ids[a.clone()].to_vec();
        let mut order: Vec<BlockId> = ids.iter().copied().filter(|i| !moved.contains(i)).collect();
        // Where the target section starts or ends once the moved blocks are gone.
        let at = if a.start < b.start {
            order.iter().position(|i| *i == ids[b.end - 1]).map_or(order.len(), |p| p + 1)
        } else {
            order.iter().position(|i| *i == onto).unwrap_or(order.len())
        };
        order.splice(at..at, moved);
        // The moves that turn the old order into the new one, one block at a time.
        let mut sim = ids.clone();
        let mut cmds = Vec::new();
        for (i, id) in order.iter().enumerate() {
            let cur = sim.iter().position(|x| x == id).unwrap_or(i);
            if cur != i {
                sim.remove(cur);
                sim.insert(i, *id);
                cmds.push(Command::MoveBlock { id: *id, to: i });
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::{Block, Paragraph};

    /// H1 a, p, H2 b, p, p, H1 c, p
    fn session() -> (Session, Vec<BlockId>) {
        let mut doc = Document::new("t");
        let mut ids = vec![];
        for (level, name) in [(1u8, "a"), (0, "pa"), (2, "b"), (0, "pb1"), (0, "pb2"), (1, "c"), (0, "pc")] {
            let id = doc.ids.block();
            ids.push(id);
            let kind = if level == 0 {
                BlockKind::Paragraph { para: Paragraph::plain(name) }
            } else {
                BlockKind::Heading { level, para: Paragraph::plain(name) }
            };
            doc.blocks.push(Block { id, kind });
        }
        (Session::with_document(doc), ids)
    }

    fn order(s: &Session) -> Vec<BlockId> {
        s.doc.blocks.iter().map(|b| b.id).collect()
    }

    #[test]
    fn a_section_runs_to_the_next_heading_of_the_same_or_higher_level() {
        let (s, ids) = session();
        assert_eq!(section_range(&s.doc, ids[0]), Some(0..5), "H1 a holds its H2 and their text");
        assert_eq!(section_range(&s.doc, ids[2]), Some(2..5));
        assert_eq!(section_range(&s.doc, ids[5]), Some(5..7));
        assert_eq!(section_range(&s.doc, ids[1]), None, "a paragraph heads nothing");
    }

    #[test]
    fn a_section_moves_after_a_later_one_and_before_an_earlier_one() {
        let (mut s, ids) = session();
        assert!(s.move_section(ids[0], ids[5]));
        assert_eq!(order(&s), [ids[5], ids[6], ids[0], ids[1], ids[2], ids[3], ids[4]], "a, with its sub-section, now after c");
        assert!(s.move_section(ids[0], ids[5]), "back above c");
        assert_eq!(order(&s), ids);
        assert!(s.undo() && s.undo());
        assert_eq!(order(&s), ids);
        // A sub-section moves with its own text only.
        assert!(s.move_section(ids[5], ids[2]));
        assert_eq!(order(&s), [ids[0], ids[1], ids[5], ids[6], ids[2], ids[3], ids[4]]);
        assert!(s.undo());
        assert_eq!(order(&s), ids, "one undo step per move");
    }

    #[test]
    fn a_section_cannot_move_into_itself() {
        let (mut s, ids) = session();
        assert!(!s.move_section(ids[0], ids[2]), "b is inside a");
        assert!(!s.move_section(ids[0], ids[0]));
        assert_eq!(order(&s), ids);
    }
}
