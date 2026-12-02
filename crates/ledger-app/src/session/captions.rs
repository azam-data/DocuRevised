//! Captions and cross-references on the session (P9-S4). A caption is a
//! paragraph in the Caption style with a number ("Table 2: "); a reference is
//! one character in a paragraph that shows a heading's text, a caption's
//! label, or the page either is on. Each change is one undo step.

use ledger_model::captions::{MISSING_REF, caption_labels, ref_text};
use ledger_model::{Block, BlockId, BlockKind, CaptionKind, Command, Paragraph};

use super::{BlockType, Caret, Session};
use crate::rich::{Attr, FIELD_CHAR, StyledText};

/// The caption kind that suits a block: tables get "Table", charts and pictures "Figure".
pub fn caption_kind_for(kind: &BlockKind) -> Option<CaptionKind> {
    match kind {
        BlockKind::Table { .. } => Some(CaptionKind::Table),
        BlockKind::Chart { .. } | BlockKind::Image { .. } | BlockKind::Columns { .. } => Some(CaptionKind::Figure),
        _ => None,
    }
}

impl Session {
    /// What a reference shows on screen: a caption's label or a heading's text;
    /// a page reference shows `#` until the page view lays it out.
    pub fn ref_shown(&self, (target, page): (BlockId, bool)) -> String {
        let labels = caption_labels(&self.doc);
        match ref_text(&self.doc, &labels, target) {
            None => MISSING_REF.into(),
            Some(_) if page => "#".into(),
            Some(t) => t,
        }
    }

    /// A caption paragraph for the table, chart or picture `id`: above a
    /// table, below the others, as in Word. Returns the caret in it.
    pub fn insert_caption(&mut self, id: BlockId, text: &str) -> Option<Caret> {
        let index = self.doc.block_index(id)?;
        let kind = caption_kind_for(&self.doc.blocks[index].kind)?;
        if self.is_read_only() {
            return None;
        }
        let at = if kind == CaptionKind::Table { index } else { index + 1 };
        let para = Paragraph { style: Some("Caption".into()), caption: Some(kind), ..Paragraph::plain(text) };
        let new = self.doc.ids.block();
        self.apply(Command::InsertBlock { index: at, block: Block { id: new, kind: BlockKind::Paragraph { para } } }).ok()?;
        Some(Caret::at(new, text.chars().count()))
    }

    /// Make paragraph `id` a caption of `kind`, or a plain paragraph with `None`.
    pub fn set_caption(&mut self, id: BlockId, kind: Option<CaptionKind>) -> bool {
        let Some(mut tb) = self.text_block(id) else { return false };
        if tb.kind != BlockType::Paragraph || tb.caption == kind {
            return false;
        }
        tb.caption = kind;
        tb.style = kind.map(|_| "Caption".to_string());
        self.apply(Command::SetBlock { id, kind: tb.to_kind() }).is_ok()
    }

    /// A reference to `target` (a heading or caption) in text block `id` at
    /// character `at`; with `page` it shows the target's page. Returns the
    /// caret just after it.
    pub fn insert_ref(&mut self, id: BlockId, at: usize, target: BlockId, page: bool) -> Option<Caret> {
        let labels = caption_labels(&self.doc);
        ref_text(&self.doc, &labels, target)?;
        let tb = self.text_block(id)?;
        let at = at.min(tb.text.len());
        let mut text = tb.text.clone();
        let tail = text.split_off(at);
        let mut mid = StyledText::plain(&FIELD_CHAR.to_string());
        mid.attrs[0] = Attr { reference: Some((target, page)), ..Attr::default() };
        text.append(mid);
        text.append(tail);
        self.end_typing();
        self.type_text(id, text, at + 1);
        self.end_typing();
        Some(Caret::at(id, at + 1))
    }
}
