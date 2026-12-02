//! Tables of contents and lists of tables and figures (P9-S5): a
//! [`BlockKind::Contents`] block lists the headings or captions of the
//! document, each with its page, and leads there on a click.

use serde::{Deserialize, Serialize};

use crate::captions::{caption_labels, plain_text};
use crate::document::{BlockKind, Document, Run};
use crate::ids::BlockId;
use crate::CaptionKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentsKind {
    /// Headings 1 to 3.
    Headings,
    /// Table captions.
    Tables,
    /// Figure captions.
    Figures,
}

impl ContentsKind {
    pub const ALL: [ContentsKind; 3] = [ContentsKind::Headings, ContentsKind::Tables, ContentsKind::Figures];

    pub fn title(self) -> &'static str {
        match self {
            ContentsKind::Headings => "Contents",
            ContentsKind::Tables => "List of tables",
            ContentsKind::Figures => "List of figures",
        }
    }
}

/// One line of a contents block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub block: BlockId,
    /// 1 for a top-level heading or any caption.
    pub level: u8,
    pub text: String,
}

/// The lines of a contents block of `kind`, in document order.
pub fn entries(doc: &Document, kind: ContentsKind) -> Vec<Entry> {
    let labels = caption_labels(doc);
    let want = match kind {
        ContentsKind::Headings => None,
        ContentsKind::Tables => Some(CaptionKind::Table),
        ContentsKind::Figures => Some(CaptionKind::Figure),
    };
    doc.blocks
        .iter()
        .filter_map(|b| match (&b.kind, want) {
            (BlockKind::Heading { level, para }, None) if *level <= 3 => {
                Some(Entry { block: b.id, level: *level, text: plain_text(para) })
            }
            (BlockKind::Paragraph { para }, Some(k)) if para.caption == Some(k) => {
                Some(Entry { block: b.id, level: 1, text: format!("{}: {}", labels.get(&b.id)?, plain_text(para)) })
            }
            _ => None,
        })
        .collect()
}

/// Footnotes in a paragraph's runs.
pub fn notes_in(runs: &[Run]) -> usize {
    runs.iter().filter(|r| matches!(r, Run::Note { .. })).count()
}

/// The words of the footnotes in a block.
pub fn block_notes(kind: &BlockKind) -> Vec<String> {
    match kind {
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => para
            .runs
            .iter()
            .filter_map(|r| match r {
                Run::Note { text } => Some(text.clone()),
                _ => None,
            })
            .collect(),
        _ => vec![],
    }
}
