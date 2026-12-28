//! Review comments on the session (P18-S1). No egui.

use std::time::{SystemTime, UNIX_EPOCH};

use ledger_model::comments::{self, CellAnchor, Comment, Reply};
use ledger_model::{Command, DocRange, dates, direct};

use super::Session;

/// Who a new comment or reply is by: the computer's account name, as Word does.
pub fn author() -> String {
    ["USERNAME", "USER"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_else(|| "Author".into())
}

pub(crate) fn now() -> String {
    dates::timestamp(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

fn new_comment(text: &str, cell: Option<CellAnchor>) -> Comment {
    Comment { author: author(), created: now(), text: text.trim().into(), replies: Vec::new(), resolved: false, cell }
}

impl Session {
    /// Comment on the text in `r`. `None` when there is no text there to hold
    /// it, or some of it already has a comment (reply to that one).
    pub fn add_comment(&mut self, r: DocRange, text: &str) -> Option<u32> {
        if self.is_read_only() || text.trim().is_empty() || !self.can_comment(r) {
            return None;
        }
        self.end_typing();
        let id = comments::next_id(&self.doc);
        let mark = direct::restyle_range(&self.doc, r, &move |s| s.comment = Some(id))?;
        let set = Command::SetComment { id, comment: Some(Box::new(new_comment(text, None))) };
        self.apply(Command::Batch(vec![set, mark])).ok()?;
        Some(id)
    }

    /// Whether `r` holds text and none of it is commented yet.
    pub fn can_comment(&self, r: DocRange) -> bool {
        let Some((a, b)) = r.ordered(&self.doc) else { return false };
        let key = |p: ledger_model::DocPos| (self.doc.block_index(p.block).unwrap_or(0), p.offset);
        let taken = comments::marks(&self.doc)
            .into_iter()
            .any(|(_, i, m)| (i, m.anchor.offset) < key(b) && (i, m.focus.offset) > key(a));
        a != b && !taken && direct::restyle_range(&self.doc, r, &|s| s.comment = Some(0)).is_some()
    }

    pub fn add_cell_comment(&mut self, cell: CellAnchor, text: &str) -> Option<u32> {
        if self.is_read_only() || text.trim().is_empty() {
            return None;
        }
        self.end_typing();
        let id = comments::next_id(&self.doc);
        self.apply(Command::SetComment { id, comment: Some(Box::new(new_comment(text, Some(cell)))) }).ok()?;
        Some(id)
    }

    fn change_comment(&mut self, id: u32, change: impl FnOnce(&mut Comment)) -> bool {
        if self.is_read_only() {
            return false;
        }
        let Some(mut c) = self.doc.comments.get(&id).cloned() else { return false };
        self.end_typing();
        change(&mut c);
        self.apply(Command::SetComment { id, comment: Some(Box::new(c)) }).is_ok()
    }

    pub fn reply_comment(&mut self, id: u32, text: &str) -> bool {
        let reply = Reply { author: author(), created: now(), text: text.trim().into() };
        !reply.text.is_empty() && self.change_comment(id, |c| c.replies.push(reply))
    }

    pub fn resolve_comment(&mut self, id: u32, resolved: bool) -> bool {
        self.change_comment(id, |c| c.resolved = resolved)
    }

    /// Remove the comment and its mark. One undo step.
    pub fn delete_comment(&mut self, id: u32) -> bool {
        if self.is_read_only() || !self.doc.comments.contains_key(&id) {
            return false;
        }
        self.end_typing();
        let mut cmds = vec![Command::SetComment { id, comment: None }];
        let marks: Vec<_> = comments::marks(&self.doc).into_iter().filter(|m| m.0 == id).collect();
        if let (Some(first), Some(last)) = (marks.first(), marks.last()) {
            let all = DocRange::new(first.2.anchor, last.2.focus);
            cmds.extend(direct::restyle_range(&self.doc, all, &move |s| s.comment = s.comment.filter(|k| *k != id)));
        }
        self.apply(Command::Batch(cmds)).is_ok()
    }
}
