//! Review comments in Word export (P18-S1): Word comments on the same text or
//! cell, with their replies. Word's "resolved" tick is not written (docx-rs has
//! no way to), so a resolved comment says so in its text.

use std::collections::HashMap;

use docx_rs::{Comment, Paragraph, Run};
use ledger_model::comments::{self, Anchor, CellAnchor};
use ledger_model::{BlockId, Document};

fn one(id: usize, author: &str, created: &str, text: &str) -> Comment {
    let mut c = Comment::new(id).author(author).date(created);
    for line in text.split('\n') {
        c = c.add_paragraph(Paragraph::new().add_run(Run::new().add_text(line)));
    }
    c
}

/// A comment and its replies as Word writes them: each reply its own comment
/// pointing at the first.
fn thread(id: u32, c: &ledger_model::comments::Comment) -> Vec<Comment> {
    let top = id as usize * 1000;
    let text = if c.resolved { format!("(Resolved) {}", c.text) } else { c.text.clone() };
    let mut out = vec![one(top, &c.author, &c.created, &text)];
    for (i, r) in c.replies.iter().enumerate() {
        out.push(one(top + i + 1, &r.author, &r.created, &r.text).parent_comment_id(top));
    }
    out
}

/// Where each comment starts and ends.
#[derive(Default)]
pub(crate) struct DocxComments {
    starts: HashMap<(BlockId, usize), Vec<Comment>>,
    ends: HashMap<(BlockId, usize), Vec<usize>>,
    cells: HashMap<CellAnchor, Vec<Comment>>,
}

impl DocxComments {
    pub fn of(doc: &Document) -> Self {
        let mut out = Self::default();
        for (id, anchor) in comments::shown(doc) {
            let Some(c) = doc.comments.get(&id) else { continue };
            let list = thread(id, c);
            match anchor {
                Anchor::Text(r) => {
                    out.ends.entry((r.focus.block, r.focus.offset)).or_default().extend(list.iter().map(Comment::id));
                    out.starts.entry((r.anchor.block, r.anchor.offset)).or_default().extend(list);
                }
                Anchor::Cell(cell) => out.cells.entry(cell).or_default().extend(list),
            }
        }
        out
    }

    /// Open the ranges that begin at `offset` of `block`.
    pub fn open(&self, mut p: Paragraph, block: BlockId, offset: usize) -> Paragraph {
        for c in self.starts.get(&(block, offset)).into_iter().flatten() {
            p = p.add_comment_start(c.clone());
        }
        p
    }

    pub fn close(&self, mut p: Paragraph, block: BlockId, offset: usize) -> Paragraph {
        for id in self.ends.get(&(block, offset)).into_iter().flatten() {
            p = p.add_comment_end(*id);
        }
        p
    }

    /// What `add` puts in a cell's paragraph, inside the cell's comments.
    pub fn cell(&self, mut p: Paragraph, cell: CellAnchor, add: impl FnOnce(Paragraph) -> Paragraph) -> Paragraph {
        let list = self.cells.get(&cell).map(Vec::as_slice).unwrap_or_default();
        for c in list {
            p = p.add_comment_start(c.clone());
        }
        p = add(p);
        for c in list {
            p = p.add_comment_end(c.id());
        }
        p
    }
}
