//! Direct formatting over a range (P9-S10): change the look of the letters
//! a range covers, their case, or the paragraph format of every paragraph it
//! touches. Each returns one command (a batch), or `None` when nothing changes.

use crate::range::{Item, covered, items, para_of, runs, with_para};
use crate::{Command, DocRange, Document, ParaFormat, Paragraph, TextStyle};

/// Change case: UPPER, lower, or Title (first letter of each word).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Upper,
    Lower,
    Title,
}

/// Apply `f` to each covered item list; one SetBlock per paragraph that changed.
fn each(doc: &Document, range: DocRange, f: &mut dyn FnMut(&mut [Item])) -> Option<Command> {
    let (s, e) = range.ordered(doc)?;
    let (si, ei) = (doc.block_index(s.block)?, doc.block_index(e.block)?);
    let mut cmds = vec![];
    for i in si..=ei {
        let Some((a, b)) = covered(doc, i, si, ei, s, e) else { continue };
        let Some(p) = para_of(&doc.blocks[i].kind) else { continue };
        let mut all = items(p);
        let before = all.clone();
        f(&mut all[a..b]);
        if all != before {
            let blk = &doc.blocks[i];
            cmds.push(Command::SetBlock { id: blk.id, kind: with_para(&blk.kind, Paragraph { runs: runs(&all), ..p.clone() }) });
        }
    }
    (!cmds.is_empty()).then_some(Command::Batch(cmds))
}

/// Change every covered letter's look with `f`.
pub fn restyle_range(doc: &Document, range: DocRange, f: &dyn Fn(&mut TextStyle)) -> Option<Command> {
    each(doc, range, &mut |items| {
        for item in items {
            if let Item::Ch(_, style) = item {
                f(style);
            }
        }
    })
}

/// The look of the first covered letter (what a toggle or grow starts from).
pub fn style_at(doc: &Document, range: DocRange) -> Option<TextStyle> {
    let (s, e) = range.ordered(doc)?;
    let (si, ei) = (doc.block_index(s.block)?, doc.block_index(e.block)?);
    for i in si..=ei {
        let (a, b) = match covered(doc, i, si, ei, s, e) {
            Some(c) => c,
            None if s == e => (s.offset, s.offset),
            None => continue,
        };
        let Some(p) = para_of(&doc.blocks[i].kind) else { continue };
        let all = items(p);
        // A caret takes the letter before it.
        let from = if a == b { a.saturating_sub(1)..a.max(1).min(all.len()) } else { a..b };
        if let Some(st) = all.get(from).into_iter().flatten().find_map(|it| match it {
            Item::Ch(_, st) => Some(*st),
            _ => None,
        }) {
            return Some(st);
        }
    }
    None
}

pub fn case_range(doc: &Document, range: DocRange, case: Case) -> Option<Command> {
    let one = |c: char, up: bool| {
        let mut m: Vec<char> = if up { c.to_uppercase().collect() } else { c.to_lowercase().collect() };
        if m.len() == 1 { m.pop().unwrap_or(c) } else { c }
    };
    each(doc, range, &mut |items| {
        let mut start = true;
        for item in items {
            if let Item::Ch(c, _) = item {
                *c = match case {
                    Case::Upper => one(*c, true),
                    Case::Lower => one(*c, false),
                    Case::Title => one(*c, start),
                };
                start = !c.is_alphanumeric();
            } else {
                start = true;
            }
        }
    })
}

/// Change the paragraph format of every paragraph the range touches.
pub fn para_format_range(doc: &Document, range: DocRange, f: &dyn Fn(&mut ParaFormat)) -> Option<Command> {
    let (s, e) = range.ordered(doc)?;
    let (si, ei) = (doc.block_index(s.block)?, doc.block_index(e.block)?);
    let cmds: Vec<Command> = (si..=ei)
        .filter_map(|i| {
            let b = &doc.blocks[i];
            let p = para_of(&b.kind)?;
            let mut format = p.format;
            f(&mut format);
            (format != p.format).then(|| Command::SetBlock { id: b.id, kind: with_para(&b.kind, Paragraph { format, ..p.clone() }) })
        })
        .collect();
    (!cmds.is_empty()).then_some(Command::Batch(cmds))
}

/// Clear formatting: the covered letters lose every direct look (bold too,
/// as in Word) and the paragraphs their direct format, back to their style.
pub fn clear_range(doc: &Document, range: DocRange) -> Option<Command> {
    // Links stay: they are not a look (P9-S11).
    let text = restyle_range(doc, range, &|s| *s = TextStyle { link: s.link, comment: s.comment, ..TextStyle::default() });
    let mut doc2;
    let doc = match &text {
        Some(cmd) => {
            doc2 = doc.clone();
            cmd.clone().apply(&mut doc2).ok()?;
            &doc2
        }
        None => doc,
    };
    let para = para_format_range(doc, range, &|f| *f = ParaFormat::default());
    match (text, para) {
        (None, None) => None,
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (Some(a), Some(b)) => Some(Command::Batch(vec![a, b])),
    }
}
