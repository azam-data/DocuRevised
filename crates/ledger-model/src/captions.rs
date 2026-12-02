//! Numbered captions and cross-references (P9-S4). A caption is a paragraph
//! with a [`CaptionKind`]: it shows "Table 3: " or "Figure 2: " before its
//! text, numbered in document order. A reference ([`crate::Run::Ref`]) shows a
//! caption's label, a heading's text, or the page either is on. Numbers are
//! worked out here once, for the page and Word, like list markers.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::document::{BlockKind, Document, Paragraph, Run};
use crate::ids::BlockId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionKind {
    /// Under or over a table: "Table n".
    Table,
    /// Under a chart or picture: "Figure n".
    Figure,
}

impl CaptionKind {
    pub fn word(self) -> &'static str {
        match self {
            CaptionKind::Table => "Table",
            CaptionKind::Figure => "Figure",
        }
    }
}

/// Every caption's label ("Table 2"), by block.
pub fn caption_labels(doc: &Document) -> HashMap<BlockId, String> {
    let mut count: HashMap<CaptionKind, u32> = HashMap::new();
    let mut out = HashMap::new();
    for b in &doc.blocks {
        if let BlockKind::Paragraph { para: Paragraph { caption: Some(k), .. } } = &b.kind {
            let n = count.entry(*k).or_default();
            *n += 1;
            out.insert(b.id, format!("{} {n}", k.word()));
        }
    }
    out
}

/// A paragraph's plain text, fields and references left out.
pub fn plain_text(p: &Paragraph) -> String {
    p.runs
        .iter()
        .filter_map(|r| match r {
            Run::Text { text, .. } => Some(text.replace('\u{2028}', " ")),
            _ => None,
        })
        .collect()
}

/// What a reference to `target` shows (not the page): a caption's label or a
/// heading's text. `None` when the target is gone or cannot be referenced.
pub fn ref_text(doc: &Document, labels: &HashMap<BlockId, String>, target: BlockId) -> Option<String> {
    if let Some(l) = labels.get(&target) {
        return Some(l.clone());
    }
    match &doc.blocks.get(doc.block_index(target)?)?.kind {
        BlockKind::Heading { para, .. } => Some(plain_text(para)),
        _ => None,
    }
}

/// Shown where a reference's target was deleted.
pub const MISSING_REF: &str = "[reference missing]";

/// Blocks a reference can point at, in document order: headings and captions,
/// with what the reference would show.
pub fn ref_targets(doc: &Document) -> Vec<(BlockId, String)> {
    let labels = caption_labels(doc);
    doc.blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Heading { para, .. } => Some((b.id, plain_text(para))),
            BlockKind::Paragraph { para } if para.caption.is_some() => {
                Some((b.id, format!("{}: {}", labels.get(&b.id)?, plain_text(para))))
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Block;

    #[test]
    fn tables_and_figures_count_on_their_own() {
        let mut d = Document::new("t");
        for k in [Some(CaptionKind::Table), None, Some(CaptionKind::Figure), Some(CaptionKind::Table)] {
            let id = d.ids.block();
            d.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph { caption: k, ..Paragraph::plain("x") } } });
        }
        let l = caption_labels(&d);
        let ids: Vec<_> = d.blocks.iter().map(|b| b.id).collect();
        assert_eq!(l[&ids[0]], "Table 1");
        assert_eq!(l[&ids[2]], "Figure 1");
        assert_eq!(l[&ids[3]], "Table 2");
        assert_eq!(ref_text(&d, &l, ids[1]), None);
        assert_eq!(ref_targets(&d).len(), 3);
    }
}
