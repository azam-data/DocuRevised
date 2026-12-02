//! Bulleted and numbered paragraphs (P9-S2): a paragraph is a list item when
//! it has a [`ListItem`]. Numbers are worked out here, once, for the page,
//! Word and later LaTeX (`enumitem`), so they always agree.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::document::{BlockKind, Document};
use crate::ids::BlockId;

/// Deepest level: 0 to 3, four levels.
pub const MAX_LEVEL: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListKind {
    Bullet,
    Number,
}

/// Where a numbered item's count starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListStart {
    /// Go on from the item before when it is right above; else start at 1.
    #[default]
    Auto,
    /// Start again at 1.
    Restart,
    /// Go on from the last item of the same level, even after other paragraphs.
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListItem {
    pub kind: ListKind,
    #[serde(default)]
    pub level: u8,
    #[serde(default, skip_serializing_if = "is_auto")]
    pub start: ListStart,
}

fn is_auto(s: &ListStart) -> bool {
    *s == ListStart::Auto
}

impl ListItem {
    pub fn new(kind: ListKind) -> Self {
        Self { kind, level: 0, start: ListStart::Auto }
    }
}

/// How the number of a level is written: `1.`, `a)`, `i.`, `1)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberStyle {
    Decimal,
    LowerAlpha,
    LowerRoman,
    DecimalParen,
}

impl NumberStyle {
    pub fn of_level(level: u8) -> Self {
        match level {
            0 => NumberStyle::Decimal,
            1 => NumberStyle::LowerAlpha,
            2 => NumberStyle::LowerRoman,
            _ => NumberStyle::DecimalParen,
        }
    }

    pub fn format(self, n: u32) -> String {
        match self {
            NumberStyle::Decimal => format!("{n}."),
            NumberStyle::LowerAlpha => format!("{})", alpha(n)),
            NumberStyle::LowerRoman => format!("{}.", roman(n)),
            NumberStyle::DecimalParen => format!("{n})"),
        }
    }
}

/// The bullet of a level.
pub fn bullet(level: u8) -> &'static str {
    match level {
        0 => "•",
        1 => "–",
        2 => "◦",
        _ => "·",
    }
}

fn alpha(mut n: u32) -> String {
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push(b'a' + (n % 26) as u8);
        n /= 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn roman(mut n: u32) -> String {
    const T: [(u32, &str); 13] = [
        (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"),
        (4, "iv"), (1, "i"),
    ];
    let mut s = String::new();
    for (v, r) in T {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

/// One list item's marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    pub text: String,
    /// The item's number (1 for bullets).
    pub number: u32,
    /// Items that count together share a sequence (Word needs one numbering
    /// instance per sequence that starts again at 1).
    pub sequence: u32,
}

/// The marker of every list item, by block.
pub fn markers(doc: &Document) -> HashMap<BlockId, Marker> {
    let mut out = HashMap::new();
    // Count per level of the numbered list, and the sequence each level is in.
    let mut count = [0u32; MAX_LEVEL as usize + 1];
    let mut seq = [0u32; MAX_LEVEL as usize + 1];
    let mut next_seq = 0;
    let mut prev_was_item = false;
    for b in &doc.blocks {
        let item = match &b.kind {
            BlockKind::Paragraph { para } => para.list,
            _ => None,
        };
        let Some(item) = item else {
            prev_was_item = false;
            continue;
        };
        let l = item.level.min(MAX_LEVEL) as usize;
        match item.kind {
            ListKind::Bullet => {
                out.insert(b.id, Marker { text: bullet(l as u8).to_string(), number: 1, sequence: 0 });
            }
            ListKind::Number => {
                let fresh = match item.start {
                    ListStart::Restart => true,
                    ListStart::Continue => count[l] == 0,
                    ListStart::Auto => !prev_was_item || count[l] == 0,
                };
                if fresh {
                    next_seq += 1;
                    seq[l] = next_seq;
                    count[l] = 0;
                }
                count[l] += 1;
                // A shallower item ends the deeper lists below it.
                for c in count.iter_mut().skip(l + 1) {
                    *c = 0;
                }
                let n = count[l];
                out.insert(b.id, Marker { text: NumberStyle::of_level(l as u8).format(n), number: n, sequence: seq[l] });
            }
        }
        prev_was_item = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Block, Paragraph};

    fn doc(items: &[Option<(ListKind, u8, ListStart)>]) -> Document {
        let mut d = Document::new("t");
        for it in items {
            let id = d.ids.block();
            let list = it.map(|(kind, level, start)| ListItem { kind, level, start });
            d.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph { list, ..Paragraph::plain("x") } } });
        }
        d
    }

    fn texts(d: &Document) -> Vec<String> {
        let m = markers(d);
        d.blocks.iter().map(|b| m.get(&b.id).map(|m| m.text.clone()).unwrap_or_default()).collect()
    }

    #[test]
    fn levels_count_on_their_own_and_reset_below_a_shallower_item() {
        use ListKind::Number as N;
        use ListStart::Auto as A;
        let d = doc(&[Some((N, 0, A)), Some((N, 1, A)), Some((N, 1, A)), Some((N, 2, A)), Some((N, 0, A)), Some((N, 1, A))]);
        assert_eq!(texts(&d), ["1.", "a)", "b)", "i.", "2.", "a)"]);
    }

    #[test]
    fn a_gap_restarts_unless_continued_and_restart_forces_one() {
        use ListKind::Number as N;
        let d = doc(&[
            Some((N, 0, ListStart::Auto)),
            Some((N, 0, ListStart::Auto)),
            None,
            Some((N, 0, ListStart::Auto)),
            None,
            Some((N, 0, ListStart::Continue)),
            Some((N, 0, ListStart::Restart)),
        ]);
        assert_eq!(texts(&d), ["1.", "2.", "", "1.", "", "2.", "1."]);
        let m = markers(&d);
        let s: Vec<u32> = d.blocks.iter().filter_map(|b| m.get(&b.id)).map(|m| m.sequence).collect();
        assert_eq!(s, [1, 1, 2, 2, 3]);
    }

    #[test]
    fn number_styles() {
        assert_eq!(NumberStyle::LowerAlpha.format(27), "aa)");
        assert_eq!(NumberStyle::LowerRoman.format(14), "xiv.");
        assert_eq!(bullet(0), "•");
    }
}
