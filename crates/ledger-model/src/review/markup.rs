//! The document with its changes drawn in (P18-S3): text taken away is back,
//! struck through, new text is underlined, and changed cells carry what they
//! held. For drawing and export only: never edit or save it.

use std::collections::HashMap;

use super::resolve::{Change, ChangeKind, Key, changes};
use super::text::{self, Token, What};
use super::{Mark, Stamp};
use crate::range::{Item, items, para_of, runs, with_para};
use crate::{Block, BlockId, BlockKind, Cell, CellInput, Document, Paragraph, Run, TableId, TextStyle};

/// One colour per author, in order of their first change (red, blue, green, purple, orange).
pub const COLORS: [&str; 5] = ["c0392b", "1f5fbf", "1e7b34", "7a3db8", "b35900"];

/// What a character in a marked-up document is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Markup {
    /// Index into [`Document::markup`], who made the change and when.
    pub stamp: u16,
    /// Index into [`COLORS`].
    pub color: u8,
    /// Taken away: it is no character of the document.
    pub deleted: bool,
}

/// What a table cell in a marked-up document is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellMarkup {
    pub mark: Markup,
    /// What a changed cell showed before; `None` for a cell of a new row or column.
    pub was: Option<String>,
}

/// The stamps seen so far.
#[derive(Default)]
struct Stamps {
    list: Vec<Stamp>,
    authors: Vec<String>,
}

impl Stamps {
    fn mark(&mut self, by: &Stamp, deleted: bool) -> Markup {
        let stamp = self.list.iter().position(|s| s == by).unwrap_or_else(|| {
            self.list.push(by.clone());
            self.list.len() - 1
        });
        let author = self.authors.iter().position(|a| a == by.author()).unwrap_or_else(|| {
            self.authors.push(by.author().into());
            self.authors.len() - 1
        });
        Markup { stamp: stamp as u16, color: (author % COLORS.len()) as u8, deleted }
    }
}

/// Plain words for something that is not text and was taken away.
fn name(doc: &Document, kind: &BlockKind) -> &'static str {
    let _ = doc;
    match kind {
        BlockKind::Table { .. } => "[table]",
        BlockKind::Chart { .. } => "[chart]",
        BlockKind::Image { .. } => "[picture]",
        BlockKind::PageBreak => "[page break]",
        _ => "[object]",
    }
}

fn gone_text(text: &str, mark: Markup) -> Run {
    Run::Text { text: text.into(), style: TextStyle { markup: Some(mark), ..Default::default() } }
}

/// Deleted characters as items: fields and notes become their names.
fn deleted(item: &Item, mark: Markup, out: &mut Vec<Item>) {
    let styled = |c: char, s: TextStyle| Item::Ch(c, TextStyle { markup: Some(mark), comment: None, link: None, ..s });
    match item {
        Item::Ch(c, s) => out.push(styled(if matches!(c, '\n' | '\u{2028}') { ' ' } else { *c }, *s)),
        Item::Note(_) => out.extend("[note]".chars().map(|c| styled(c, TextStyle::default()))),
        _ => out.extend("[field]".chars().map(|c| styled(c, TextStyle::default()))),
    }
}

struct Built {
    block: Block,
    text: Vec<Item>,
}

fn finish(b: Built) -> Block {
    match para_of(&b.block.kind) {
        Some(p) => {
            let para = Paragraph { runs: runs(&b.text), ..p.clone() };
            Block { id: b.block.id, kind: with_para(&b.block.kind, para) }
        }
        None => b.block,
    }
}

fn blocks_of(doc: &Document, toks: &[Token], stamps: &mut Stamps, fresh: &mut u64) -> Vec<Block> {
    let mut out: Vec<Built> = Vec::new();
    let mut next_fresh = || {
        *fresh -= 1;
        BlockId(*fresh)
    };
    // Set while inside a deleted paragraph that was not joined to another.
    for (n, t) in toks.iter().enumerate() {
        match (&t.what, &t.mark) {
            (What::Block(id, kind), Mark::Gone(by)) => {
                let mark = stamps.mark(by, true);
                // Live text after it means it was joined to the block before.
                let joined = toks[n + 1..]
                    .iter()
                    .take_while(|x| !matches!(x.what, What::Block(..)))
                    .any(|x| x.live());
                match para_of(kind) {
                    Some(_) if joined && !out.is_empty() => {
                        if let Some(b) = out.last_mut() {
                            deleted(&Item::Ch('¶', TextStyle::default()), mark, &mut b.text);
                        }
                    }
                    Some(_) => out.push(Built { block: Block { id: *id, kind: kind.clone() }, text: Vec::new() }),
                    None => {
                        let para = Paragraph { runs: vec![gone_text(name(doc, kind), mark)], ..Default::default() };
                        let text = items(&para);
                        out.push(Built { block: Block { id: next_fresh(), kind: BlockKind::Paragraph { para } }, text });
                    }
                }
            }
            (What::Block(id, kind), _) => {
                out.push(Built { block: Block { id: *id, kind: kind.clone() }, text: Vec::new() });
            }
            (What::Item(item), mark) => {
                // Text deleted before the first block gets a paragraph of its own.
                if out.last().is_none_or(|b| para_of(&b.block.kind).is_none()) {
                    out.push(Built { block: Block { id: next_fresh(), kind: BlockKind::Paragraph { para: Paragraph::default() } }, text: Vec::new() });
                }
                let Some(b) = out.last_mut() else { continue };
                match mark {
                    Mark::Gone(by) => deleted(item, stamps.mark(by, true), &mut b.text),
                    Mark::Ins(by) => match item {
                        Item::Ch(c, s) => b.text.push(Item::Ch(*c, TextStyle { markup: Some(stamps.mark(by, false)), ..*s })),
                        other => b.text.push(other.clone()),
                    },
                    Mark::Same => b.text.push(item.clone()),
                }
            }
        }
    }
    out.into_iter().map(finish).collect()
}

/// `doc` with the changes that wait for an answer drawn in.
pub fn markup(doc: &Document) -> Document {
    let mut out = doc.clone();
    let Some(review) = doc.review.as_deref().filter(|r| !r.is_clean()) else { return out };
    let mut stamps = Stamps::default();
    let mut fresh = u64::MAX;
    let toks = text::tokens(review, &doc.blocks, true);
    out.blocks = blocks_of(doc, &toks, &mut stamps, &mut fresh);

    let mut notes: HashMap<TableId, Vec<(String, Markup)>> = HashMap::new();
    for c in changes(doc) {
        let by = Stamp::new(c.author.clone(), c.at.clone());
        match c.kind {
            ChangeKind::CellChanged => {
                let Some(key) = c.cell() else { continue };
                let mark = stamps.mark(&by, false);
                if let Some(t) = out.tables.get_mut(&key.0) {
                    let cell = t.cells.entry((key.1, key.2)).or_insert_with(|| Cell::new(CellInput::Blank));
                    cell.markup = Some(Box::new(CellMarkup { mark, was: Some(c.text.clone()) }));
                }
            }
            ChangeKind::RowsAdded | ChangeKind::ColumnsAdded => {
                let mark = stamps.mark(&by, false);
                let Change { key: Key::Lines(id, picked), .. } = &c else { continue };
                let Some(t) = out.tables.get_mut(id) else { continue };
                let cols: Vec<_> = t.columns.iter().map(|c| c.id).collect();
                let mut keys: Vec<_> = picked.rows.iter().flat_map(|r| cols.iter().map(|c| (*r, *c))).collect();
                keys.extend(picked.cols.iter().flat_map(|c| t.rows.iter().map(|r| (*r, *c))));
                for k in keys {
                    let cell = t.cells.entry(k).or_insert_with(|| Cell::new(CellInput::Blank));
                    cell.markup.get_or_insert_with(|| Box::new(CellMarkup { mark, was: None }));
                }
            }
            ChangeKind::RowsDeleted | ChangeKind::ColumnsDeleted => {
                let Change { key: Key::Lines(id, _), .. } = &c else { continue };
                notes.entry(*id).or_default().push((format!("[{} deleted]", c.text), stamps.mark(&by, true)));
            }
            _ => {}
        }
    }
    // Under each table, a line for what was taken out of it.
    let mut i = 0;
    while i < out.blocks.len() {
        let BlockKind::Table { table } = out.blocks[i].kind else {
            i += 1;
            continue;
        };
        for (text, mark) in notes.remove(&table).unwrap_or_default() {
            fresh -= 1;
            let para = Paragraph { runs: vec![gone_text(&text, mark)], ..Default::default() };
            i += 1;
            out.blocks.insert(i, Block { id: BlockId(fresh), kind: BlockKind::Paragraph { para } });
        }
        i += 1;
    }
    out.markup = stamps.list.iter().map(|s| (s.author().to_string(), s.at().to_string())).collect();
    out
}
