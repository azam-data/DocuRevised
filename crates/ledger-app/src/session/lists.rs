//! Lists on the session (P9-S2): bullets and numbering on, off and between
//! levels for the selected paragraphs, restart and continue. Each is one undo step.

use ledger_model::lists::MAX_LEVEL;
use ledger_model::{BlockId, Command, ListItem, ListKind, ListStart};

use super::{BlockType, Session};

impl Session {
    /// Change the list item of each paragraph in `ids` (headings are left as
    /// they are) with `f`; one undo step.
    fn edit_lists(&mut self, ids: &[BlockId], f: impl Fn(Option<ListItem>) -> Option<ListItem>) -> bool {
        let mut cmds = vec![];
        for id in ids {
            let Some(mut tb) = self.text_block(*id) else { continue };
            if tb.kind != BlockType::Paragraph {
                continue;
            }
            let new = f(tb.list);
            if new != tb.list {
                tb.list = new;
                cmds.push(Command::SetBlock { id: *id, kind: tb.to_kind() });
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Bullets or numbering on for `ids`; off when they all have it already.
    pub fn toggle_list(&mut self, ids: &[BlockId], kind: ListKind) -> bool {
        let all = ids.iter().filter_map(|id| self.text_block(*id)).all(|tb| tb.list.is_some_and(|l| l.kind == kind));
        self.edit_lists(ids, |l| match (all, l) {
            (true, _) => None,
            (false, Some(l)) => Some(ListItem { kind, ..l }),
            (false, None) => Some(ListItem::new(kind)),
        })
    }

    /// One level deeper (`deeper`) or shallower for the list items in `ids`.
    pub fn list_level(&mut self, ids: &[BlockId], deeper: bool) -> bool {
        self.edit_lists(ids, |l| {
            l.map(|l| ListItem {
                level: if deeper { (l.level + 1).min(MAX_LEVEL) } else { l.level.saturating_sub(1) },
                ..l
            })
        })
    }

    /// Restart the numbering at 1, or continue the list before.
    pub fn list_start(&mut self, id: BlockId, start: ListStart) -> bool {
        self.edit_lists(&[id], |l| l.map(|l| ListItem { start, ..l }))
    }

    /// Block `id` stops being a list item.
    pub fn end_list(&mut self, id: BlockId) -> bool {
        self.edit_lists(&[id], |_| None)
    }

    /// The list item of block `id`, if it is one.
    pub fn list_item(&self, id: BlockId) -> Option<ListItem> {
        self.text_block(id)?.list
    }
}
