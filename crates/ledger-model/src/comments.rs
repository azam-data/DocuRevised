//! Review comments (P18-S1). A comment on text is a mark
//! ([`TextStyle::comment`]) on the commented characters, so it moves with every
//! edit; a comment on a cell names the table, row and column by id. A comment
//! whose text or cell is gone stays in the document, so undo brings it back,
//! but it is not shown or exported.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::ids::{ColId, RowId, TableId};
use crate::{BlockKind, DocPos, DocRange, Document, Paragraph, Run};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub author: String,
    /// `YYYY-MM-DDTHH:MM:SSZ`.
    pub created: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CellAnchor {
    pub table: TableId,
    pub row: RowId,
    pub col: ColId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub author: String,
    pub created: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<Reply>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resolved: bool,
    /// The commented cell; `None` for a comment on text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<CellAnchor>,
}

/// Where a shown comment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Text(DocRange),
    Cell(CellAnchor),
}

/// A number for a new comment: one more than the highest in use.
pub fn next_id(doc: &Document) -> u32 {
    doc.comments.keys().next_back().map_or(1, |k| k + 1)
}

/// The paragraphs that can carry comment marks, with their block index.
fn paragraphs(doc: &Document) -> impl Iterator<Item = (usize, &crate::Block, &Paragraph)> {
    doc.blocks.iter().enumerate().filter_map(|(i, b)| match &b.kind {
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => Some((i, b, para)),
        _ => None,
    })
}

/// Every marked stretch of text: comment number, block index, range.
pub fn marks(doc: &Document) -> Vec<(u32, usize, DocRange)> {
    let mut out: Vec<(u32, usize, DocRange)> = Vec::new();
    for (i, block, para) in paragraphs(doc) {
        let mut at = 0;
        for run in &para.runs {
            let (len, id) = match run {
                Run::Text { text, style } => (text.chars().count(), style.comment),
                _ => (1, None),
            };
            if let Some(id) = id {
                match out.last_mut() {
                    Some((k, j, r)) if *k == id && *j == i && r.focus.offset == at => r.focus.offset += len,
                    _ => out.push((id, i, DocRange::new(DocPos::new(block.id, at), DocPos::new(block.id, at + len)))),
                }
            }
            at += len;
        }
    }
    out
}

/// The comments that have somewhere to show, in document order.
pub fn shown(doc: &Document) -> Vec<(u32, Anchor)> {
    let mut seen = BTreeSet::new();
    let mut out: Vec<((usize, usize, usize), u32, Anchor)> = Vec::new();
    let found = marks(doc);
    for &(id, i, first) in &found {
        if !doc.comments.get(&id).is_some_and(|c| c.cell.is_none()) || !seen.insert(id) {
            continue;
        }
        let last = found.iter().rev().find(|(k, ..)| *k == id).map_or(first.focus, |m| m.2.focus);
        out.push(((i, first.anchor.offset, 0), id, Anchor::Text(DocRange::new(first.anchor, last))));
    }
    for (&id, c) in &doc.comments {
        let Some(cell) = c.cell else { continue };
        let Some(t) = doc.tables.get(&cell.table) else { continue };
        let (Some(r), Some(k)) = (t.rows.iter().position(|x| *x == cell.row), t.columns.iter().position(|x| x.id == cell.col)) else { continue };
        // A table with no block (a data table) comes after the page's text.
        let i = doc.blocks.iter().position(|b| matches!(b.kind, BlockKind::Table { table } if table == cell.table)).unwrap_or(doc.blocks.len());
        out.push(((i, r, k), id, Anchor::Cell(cell)));
    }
    out.sort_by_key(|(key, id, _)| (*key, *id));
    out.into_iter().map(|(_, id, a)| (id, a)).collect()
}
