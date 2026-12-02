//! Named styles on the session (P9-S1): give a paragraph a style, change the
//! style sheet. Each is one undo step.

use ledger_model::{BlockId, Command, NORMAL, StyleSheet, heading_level};

use super::{BlockType, Session};

impl BlockType {
    /// The paragraph style this block type stands for: Normal or "Heading N".
    pub fn style_name(self) -> String {
        match self {
            BlockType::Paragraph => NORMAL.to_string(),
            BlockType::Heading(l) => format!("Heading {l}"),
        }
    }
}

impl Session {
    /// The style name of text block `id`: "Heading 2" for a heading, the
    /// paragraph's style, or Normal.
    pub fn para_style(&self, id: BlockId) -> Option<String> {
        let tb = self.text_block(id)?;
        Some(match tb.kind {
            BlockType::Heading(l) => format!("Heading {l}"),
            BlockType::Paragraph => tb.style.unwrap_or_else(|| NORMAL.to_string()),
        })
    }

    /// Give text block `id` the style `name`. A "Heading N" style makes it a
    /// heading of that level; any other makes it a paragraph.
    pub fn set_para_style(&mut self, id: BlockId, name: &str) -> bool {
        let Some(mut tb) = self.text_block(id) else {
            return false;
        };
        let before = tb.clone();
        match heading_level(name) {
            Some(l) => {
                tb.kind = BlockType::Heading(l);
                tb.style = None;
            }
            None => {
                tb.kind = BlockType::Paragraph;
                tb.style = (name != NORMAL).then(|| name.to_string());
            }
        }
        if tb == before {
            return false;
        }
        self.apply(Command::SetBlock { id, kind: tb.to_kind() }).is_ok()
    }

    /// Replace the style sheet: every paragraph in a changed style follows.
    pub fn set_styles(&mut self, styles: StyleSheet) -> bool {
        if styles == self.doc.styles {
            return false;
        }
        self.apply(Command::SetStyles { styles: Box::new(styles) }).is_ok()
    }
}
