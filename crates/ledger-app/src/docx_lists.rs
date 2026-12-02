//! Lists in the Word export (P9-S2): real Word numbering, so the list stays a
//! list when edited in Word. Bullets share one numbering; each numbered
//! sequence that starts again at 1 gets its own instance with a start override,
//! so Word shows the same numbers as the page (`ledger_model::lists::markers`).

use std::collections::{BTreeSet, HashMap};

use docx_rs::{
    AbstractNumbering, Docx, IndentLevel, Level, LevelJc, LevelOverride, LevelText, NumberFormat, Numbering, NumberingId,
    Paragraph, SpecialIndentType, Start,
};
use ledger_model::lists::{MAX_LEVEL, Marker, bullet};
use ledger_model::{BlockId, Document, ListItem, ListKind};

const BULLETS: usize = 2;
const NUMBERS: usize = 3;
/// Numbering instance of numbered sequence `s` is `SEQ_BASE + s`.
const SEQ_BASE: usize = 100;
/// 7 mm per level and a 7 mm hanging marker, as on the page.
const STEP_TWIPS: i32 = 397;

fn level(l: usize, format: &str, text: &str) -> Level {
    let left = STEP_TWIPS * (l as i32 + 1);
    Level::new(l, Start::new(1), NumberFormat::new(format), LevelText::new(text), LevelJc::new("left")).indent(
        Some(left),
        Some(SpecialIndentType::Hanging(STEP_TWIPS)),
        None,
        None,
    )
}

/// The list markers of `doc`, and Word's numbering definitions for them.
pub fn add_numberings(mut d: Docx, doc: &Document) -> (Docx, HashMap<BlockId, Marker>) {
    let markers = ledger_model::lists::markers(doc);
    if markers.is_empty() {
        return (d, markers);
    }
    let mut bullets = AbstractNumbering::new(BULLETS);
    let mut numbers = AbstractNumbering::new(NUMBERS);
    for l in 0..=MAX_LEVEL as usize {
        bullets = bullets.add_level(level(l, "bullet", bullet(l as u8)));
        let (format, text) = match l {
            0 => ("decimal", "%1."),
            1 => ("lowerLetter", "%2)"),
            2 => ("lowerRoman", "%3."),
            _ => ("decimal", "%4)"),
        };
        numbers = numbers.add_level(level(l, format, text));
    }
    d = d.add_abstract_numbering(bullets).add_abstract_numbering(numbers).add_numbering(Numbering::new(BULLETS, BULLETS));
    let seqs: BTreeSet<u32> = markers.values().map(|m| m.sequence).filter(|s| *s > 0).collect();
    for s in seqs {
        let mut n = Numbering::new(SEQ_BASE + s as usize, NUMBERS);
        for l in 0..=MAX_LEVEL as usize {
            n = n.add_override(LevelOverride::new(l).start(1));
        }
        d = d.add_numbering(n);
    }
    (d, markers)
}

/// `p` as the list item `item`, numbered as `marker` says.
pub fn list_paragraph(p: Paragraph, item: ListItem, marker: Option<&Marker>) -> Paragraph {
    let id = match item.kind {
        ListKind::Bullet => BULLETS,
        ListKind::Number => SEQ_BASE + marker.map_or(0, |m| m.sequence as usize),
    };
    p.numbering(NumberingId::new(id), IndentLevel::new(item.level.min(MAX_LEVEL) as usize))
}
