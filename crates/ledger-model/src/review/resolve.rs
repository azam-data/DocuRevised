//! The list of changes, and accepting and rejecting them.

use std::collections::BTreeSet;

use super::tables::{self, Picked};
use super::text::{self, Token, Was, What};
use super::{CellKey, Mark, Review, Stamp, Swap};
use crate::range::Item;
use crate::{BlockId, BlockKind, ColId, Command, DocPos, DocRange, Document, RowId, TableId, restructure};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Inserted,
    Deleted,
    Formatted,
    RowsAdded,
    RowsDeleted,
    ColumnsAdded,
    ColumnsDeleted,
    CellChanged,
}

/// Where a change is in the document as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A deletion is a caret: where the text was.
    Text(DocRange),
    /// A table, and the cell nearest to the change.
    Table(TableId, RowId, ColId),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Key {
    /// Tokens of the whole document, from..to.
    Text(usize, usize),
    Lines(TableId, Picked),
    Cell(CellKey),
    Header(TableId),
}

/// One change to accept or reject. Good only for the document it was listed from.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub kind: ChangeKind,
    pub author: String,
    pub at: String,
    pub place: Place,
    /// The text added or taken away (a new paragraph as `¶`, an object by its
    /// name in brackets), or what the cell showed before.
    pub text: String,
    pub(super) key: Key,
}

impl Change {
    /// The changed cell.
    pub fn cell(&self) -> Option<CellKey> {
        if let Key::Cell(k) = self.key { Some(k) } else { None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("this text would have no paragraph to go to: answer the change next to it first")]
    NoHome,
    #[error("a table needs at least one row and one column: answer its other changes first")]
    EmptyTable,
    #[error("this change is no longer there")]
    Stale,
}

/// What a token is part of: tokens in a row that answer the same are one change.
fn part(t: &Token) -> Option<(ChangeKind, &Stamp)> {
    match (&t.mark, &t.was) {
        (Mark::Ins(s), _) => Some((ChangeKind::Inserted, s)),
        (Mark::Gone(s), _) => Some((ChangeKind::Deleted, s)),
        (Mark::Same, Some((s, _))) => Some((ChangeKind::Formatted, s)),
        _ => None,
    }
}

fn word_for(doc: &Document, review: &Review, w: &What, out: &mut String) {
    match w {
        What::Item(Item::Ch(c, _)) => out.push(*c),
        What::Item(Item::Note(t)) => *out += &format!("[note: {t}]"),
        What::Item(_) => *out += "[field]",
        What::Block(_, kind) => match kind {
            BlockKind::Paragraph { .. } | BlockKind::Heading { .. } => out.push('¶'),
            BlockKind::Table { table } => {
                let t = doc.tables.get(table).or_else(|| review.rest.gone_tables.get(table));
                *out += &format!("[table {}]", t.map_or("", |t| &t.name));
            }
            BlockKind::Chart { .. } => *out += "[chart]",
            BlockKind::Columns { .. } => *out += "[two columns]",
            BlockKind::PageBreak => *out += "[page break]",
            BlockKind::Image { .. } => *out += "[picture]",
            BlockKind::Contents { .. } => *out += "[contents]",
            BlockKind::SectionBreak { .. } => *out += "[section break]",
            BlockKind::Shape { .. } => *out += "[shape]",
        },
    }
}

/// Builds the text changes while the tokens go by.
struct Texts<'a> {
    doc: &'a Document,
    review: &'a Review,
    out: Vec<Change>,
    /// The change the last token was part of (table changes may be listed after it).
    open: Option<usize>,
    /// How many tokens and characters have gone by, and the block we are in.
    n: usize,
    offset: usize,
    block: Option<BlockId>,
}

impl Texts<'_> {
    fn pos(&self) -> DocPos {
        match self.block.or(self.doc.blocks.first().map(|b| b.id)) {
            Some(b) => DocPos::new(b, self.offset),
            None => DocPos::new(BlockId(0), 0),
        }
    }

    fn token(&mut self, t: &Token) {
        if let (What::Block(id, _), true) = (&t.what, t.live()) {
            (self.block, self.offset) = (Some(*id), 0);
        }
        let start = self.pos();
        if let (What::Item(_), true) = (&t.what, t.live()) {
            self.offset += 1;
        }
        let end = self.pos();
        self.n += 1;
        let Some((kind, by)) = part(t) else { return self.open = None };
        let joined = self.open.filter(|&i| self.out[i].kind == kind && self.out[i].author == by.author());
        let at = joined.unwrap_or(self.out.len());
        if joined.is_none() {
            self.out.push(Change {
                kind,
                author: by.author().into(),
                at: by.at().into(),
                place: Place::Text(DocRange::new(start, end)),
                text: String::new(),
                key: Key::Text(self.n - 1, self.n),
            });
        }
        self.open = Some(at);
        let c = &mut self.out[at];
        if c.text.chars().count() < 200 {
            word_for(self.doc, self.review, &t.what, &mut c.text);
        }
        if by.at() > c.at.as_str() {
            c.at = by.at().into();
        }
        if let (Key::Text(_, to), Place::Text(r)) = (&mut c.key, &mut c.place) {
            *to = self.n;
            r.focus = end;
        }
    }
}

fn line_changes<T: Copy + PartialEq>(list: &[(T, Mark)]) -> Vec<(bool, Stamp, Vec<T>, Option<T>)> {
    let mut out: Vec<(bool, Stamp, Vec<T>, Option<T>)> = Vec::new();
    let mut open = false;
    let mut last_live = None;
    for (id, m) in list {
        let (new, by) = match m {
            Mark::Same => {
                (last_live, open) = (Some(*id), false);
                continue;
            }
            Mark::Ins(s) => (true, s),
            Mark::Gone(s) => (false, s),
        };
        match out.last_mut() {
            Some((n, b, ids, _)) if open && *n == new && b.author() == by.author() => ids.push(*id),
            _ => out.push((new, by.clone(), vec![*id], if new { Some(*id) } else { last_live })),
        }
        if new {
            last_live = Some(*id);
        }
        open = true;
    }
    out
}

fn table_changes(doc: &Document, review: &Review, id: TableId, out: &mut Vec<Change>) {
    let Some(t) = doc.tables.get(&id) else { return };
    let (Some(&r0), Some(c0)) = (t.rows.first(), t.columns.first().map(|c| c.id)) else { return };
    let track = review.tables.get(&id);
    if let Some(track) = track {
        if track.header.is_some() && !track.rows_wait() {
            out.push(Change {
                kind: ChangeKind::Formatted,
                author: String::new(),
                at: String::new(),
                place: Place::Table(id, r0, c0),
                text: "header rows".into(),
                key: Key::Header(id),
            });
        }
        for (new, by, rows, near) in line_changes(&track.rows) {
            out.push(Change {
                kind: if new { ChangeKind::RowsAdded } else { ChangeKind::RowsDeleted },
                author: by.author().into(),
                at: by.at().into(),
                place: Place::Table(id, near.unwrap_or(r0), c0),
                text: count(rows.len(), "row"),
                key: Key::Lines(id, Picked { rows, cols: Vec::new() }),
            });
        }
        for (new, by, cols, near) in line_changes(&track.cols) {
            out.push(Change {
                kind: if new { ChangeKind::ColumnsAdded } else { ChangeKind::ColumnsDeleted },
                author: by.author().into(),
                at: by.at().into(),
                place: Place::Table(id, r0, near.unwrap_or(c0)),
                text: count(cols.len(), "column"),
                key: Key::Lines(id, Picked { rows: Vec::new(), cols }),
            });
        }
    }
    let from = (id, RowId(0), ColId(0));
    let mut cells: Vec<_> = review
        .cells
        .range(from..)
        .take_while(|(k, _)| k.0 == id)
        // A cell in a row or column taken away has its turn if that comes back.
        .filter_map(|(k, c)| Some(((t.row_index(k.1)?, t.col_index(k.2)?), *k, c)))
        .collect();
    cells.sort_by_key(|c| c.0);
    out.extend(cells.into_iter().map(|(_, k, c)| Change {
        kind: ChangeKind::CellChanged,
        author: c.by.author().into(),
        at: c.by.at().into(),
        place: Place::Table(k.0, k.1, k.2),
        text: c.shown.clone(),
        key: Key::Cell(k),
    }));
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// Every change waiting for an answer, in document order; changes in data
/// tables without a place on the page come last.
pub fn changes(doc: &Document) -> Vec<Change> {
    let Some(review) = doc.review.as_deref().filter(|r| !r.is_clean()) else { return Vec::new() };
    let mut w = Texts { doc, review, out: Vec::new(), open: None, n: 0, offset: 0, block: None };
    for t in text::tokens(review, &[], true) {
        w.token(&t);
    }
    let mut seen = BTreeSet::new();
    for b in &doc.blocks {
        if review.blocks.contains_key(&b.id) {
            for t in text::tokens(review, std::slice::from_ref(b), false) {
                w.token(&t);
            }
        } else {
            // Nothing here: step over it.
            let len = crate::range::para_of(&b.kind).map_or(0, crate::Paragraph::char_len);
            (w.block, w.offset, w.open) = (Some(b.id), len, None);
            w.n += 1 + w.offset;
        }
        if let BlockKind::Table { table } = b.kind {
            seen.insert(table);
            table_changes(doc, review, table, &mut w.out);
        }
    }
    for id in doc.tables.keys().filter(|id| !seen.contains(id)) {
        table_changes(doc, review, *id, &mut w.out);
    }
    w.out
}

/// Groups of tokens that are one change.
fn groups(toks: &[Token]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let Some((kind, by)) = part(t) else { continue };
        match out.last_mut() {
            Some(g) if g.1 == i && part(&toks[i - 1]).is_some_and(|(k, b)| k == kind && b.author() == by.author()) => g.1 = i + 1,
            _ => out.push((i, i + 1)),
        }
    }
    out
}

/// `from..to` and what has to be answered with it:
/// - the other half of every block moved in it (or the block would be lost or doubled),
/// - when deleted text comes back, the start of the paragraph it was in.
fn with_company(toks: &[Token], from: usize, to: usize, accept: bool) -> Vec<bool> {
    let groups = groups(toks);
    let group = |i: usize| groups.iter().find(|g| (g.0..g.1).contains(&i)).copied().unwrap_or((i, i + 1));
    // The deleted paragraph start that each deleted character is under.
    let mut start = None;
    let under: Vec<Option<usize>> = toks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if let What::Block(..) = t.what {
                start = (!t.live()).then_some(i);
                return None;
            }
            start.filter(|_| !t.live())
        })
        .collect();
    let mut picked = vec![false; toks.len()];
    let mut todo = vec![(from, to)];
    while let Some((a, b)) = todo.pop() {
        for i in a..b {
            if std::mem::replace(&mut picked[i], true) {
                continue;
            }
            if let (Some(s), false) = (under[i], accept)
                && !picked[s]
            {
                todo.push((s, s + 1));
            }
            let What::Block(id, _) = &toks[i].what else { continue };
            let twin = |t: &Token| matches!(&t.what, What::Block(x, _) if x == id) && t.live() != toks[i].live();
            if let Some(j) = toks.iter().position(twin) {
                todo.extend([group(i), group(j)]);
            }
        }
    }
    picked
}

fn answer_text(doc: &mut Document, review: &mut Review, mut toks: Vec<Token>, mut picked: Vec<bool>, accept: bool) -> Result<(), Refused> {
    if accept {
        // A paragraph that goes for good takes its deleted text along when
        // there is no text before it that could take it.
        let mut home = false;
        let mut going = false;
        for (t, p) in toks.iter().zip(&mut picked) {
            if let What::Block(_, k) = &t.what {
                going = !t.live() && *p && !home;
                if t.live() {
                    home = crate::range::para_of(k).is_some();
                }
            } else if going && !t.live() {
                *p = true;
            }
        }
    }
    let fresh = tables::fresh(doc, review);
    let moved: BTreeSet<BlockId> = {
        let ids = |live: bool| toks.iter().filter(move |t| t.live() == live).filter_map(|t| if let What::Block(id, _) = t.what { Some(id) } else { None }).collect::<BTreeSet<_>>();
        ids(true).intersection(&ids(false)).copied().collect()
    };
    let mut out = Vec::with_capacity(toks.len());
    let mut gone_tables = Vec::new();
    for (mut t, p) in toks.drain(..).zip(picked) {
        if p {
            match (&t.mark, accept) {
                (Mark::Ins(_), true) => {
                    t.mark = Mark::Same;
                    if let What::Block(id, _) = &t.what {
                        review.rest.placed.remove(id);
                    }
                }
                (Mark::Ins(_), false) => {
                    if let What::Block(id, BlockKind::Table { table }) = &t.what
                        && fresh.contains(table)
                        && !moved.contains(id)
                    {
                        gone_tables.push(*table);
                    }
                    continue;
                }
                (Mark::Gone(_), true) => continue,
                (Mark::Gone(_), false) => t.mark = Mark::Same,
                (Mark::Same, _) => {
                    if !accept && let Some((_, was)) = &t.was {
                        t.what = match (&t.what, was) {
                            (What::Block(id, _), Was::Kind(k)) => What::Block(*id, k.clone()),
                            _ => text::base(&t),
                        };
                    }
                    t.was = None;
                }
            }
        }
        out.push(t);
    }
    let (blocks, head, tracks) = text::rebuild(&out).ok_or(Refused::NoHome)?;
    if blocks.is_empty() {
        return Err(Refused::NoHome);
    }
    // A block whose text is the same keeps its runs as they were written.
    let old = std::mem::take(&mut doc.blocks);
    let mut old: std::collections::HashMap<BlockId, crate::Block> = old.into_iter().map(|b| (b.id, b)).collect();
    let normal = |b: &crate::Block| crate::range::para_of(&b.kind).map(|p| crate::range::runs(&crate::range::items(p)));
    doc.blocks = blocks
        .into_iter()
        .map(|b| match old.remove(&b.id) {
            Some(o) if text::bare(&o.kind) == text::bare(&b.kind) && normal(&o) == normal(&b) => o,
            _ => b,
        })
        .collect();
    (review.head, review.blocks) = (head, tracks);
    for t in gone_tables {
        doc.tables.remove(&t);
    }
    let (mut need_tables, mut need_charts) = (BTreeSet::new(), BTreeSet::new());
    doc.blocks.iter().for_each(|b| tables::kind_refs(&b.kind, &mut need_tables, &mut need_charts));
    for id in need_tables {
        if doc.tables.contains_key(&id) {
            continue;
        }
        let Some(mut t) = review.rest.gone_tables.remove(&id) else { continue };
        let name = t.name.clone();
        let mut n = 2;
        while doc.table_by_name(&t.name).is_some() {
            t.name = format!("{name}_{n}");
            n += 1;
        }
        doc.tables.insert(id, t);
    }
    for id in need_charts {
        if !doc.charts.contains_key(&id)
            && let Some(c) = review.rest.gone_charts.remove(&id)
        {
            doc.charts.insert(id, c);
        }
    }
    Ok(())
}

/// Delete new rows and columns the way the app does, so ranges let go of them.
fn drop_new(doc: &mut Document, review: &mut Review, table: TableId, p: &Picked) -> Result<(), Refused> {
    let t = doc.tables.get(&table).ok_or(Refused::Stale)?;
    if p.rows.len() >= t.rows.len() && !p.rows.is_empty() || p.cols.len() >= t.columns.len() && !p.cols.is_empty() {
        return Err(Refused::EmptyTable);
    }
    let mut cmds = restructure::on_delete(doc, table, &p.rows, &p.cols);
    cmds.extend(p.rows.iter().map(|&row| Command::DeleteRow { table, row }));
    cmds.extend(p.cols.iter().map(|&col| Command::DeleteColumn { table, col }));
    let was_on = std::mem::replace(&mut review.on, true);
    doc.review = Some(Box::new(std::mem::take(review)));
    let done = super::apply(doc, Command::Batch(cmds), &Stamp::new("", ""), &|_| String::new());
    *review = *doc.review.take().unwrap_or_default();
    review.on = was_on;
    done.map(|_| ()).map_err(|_| Refused::Stale)
}

fn answer(doc: &mut Document, review: &mut Review, change: &Change, accept: bool) -> Result<(), Refused> {
    match &change.key {
        Key::Text(from, to) => {
            let toks = text::tokens(review, &doc.blocks, true);
            if *to > toks.len() || !groups(&toks).contains(&(*from, *to)) {
                return Err(Refused::Stale);
            }
            let picked = with_company(&toks, *from, *to, accept);
            answer_text(doc, review, toks, picked, accept)?;
        }
        Key::Lines(table, p) => {
            if accept {
                tables::accept_lines(doc, review, *table, p);
            } else if matches!(change.kind, ChangeKind::RowsAdded | ChangeKind::ColumnsAdded) {
                drop_new(doc, review, *table, p)?;
            } else {
                tables::restore_lines(doc, review, *table, p);
            }
            tables::answer_header(doc, review, *table, !accept);
        }
        Key::Header(table) => tables::answer_header(doc, review, *table, !accept),
        Key::Cell(key) => {
            if accept {
                review.cells.remove(key);
            } else {
                tables::restore_cell(doc, review, *key);
            }
        }
    }
    tables::tidy(doc, review);
    Ok(())
}

fn swapped(doc: &Document, f: impl FnOnce(&mut Document, &mut Review) -> Result<(), Refused>) -> Result<Command, Refused> {
    let mut new = doc.clone();
    let mut review = *new.review.take().unwrap_or_default();
    f(&mut new, &mut review)?;
    new.review = (review.on || !review.is_clean()).then(|| Box::new(review));
    Ok(Command::Swap { swap: Box::new(Swap::between(doc, &new)) })
}

/// The command that accepts or rejects one of [`changes`].
pub fn resolve(doc: &Document, change: &Change, accept: bool) -> Result<Command, Refused> {
    swapped(doc, |d, r| answer(d, r, change, accept))
}

fn reject_everything(doc: &mut Document, review: &mut Review) -> Result<(), Refused> {
    let toks = text::tokens(review, &doc.blocks, true);
    let picked = toks.iter().map(|t| part(t).is_some()).collect();
    answer_text(doc, review, toks, picked, false)?;
    tables::tidy(doc, review);
    let ids: Vec<TableId> = review.tables.keys().copied().collect();
    let pick = |t: &super::TableTrack, gone: bool| {
        let m = |m: &Mark| if gone { matches!(m, Mark::Gone(_)) } else { matches!(m, Mark::Ins(_)) };
        Picked {
            rows: t.rows.iter().filter(|x| m(&x.1)).map(|x| x.0).collect(),
            cols: t.cols.iter().filter(|x| m(&x.1)).map(|x| x.0).collect(),
        }
    };
    for id in &ids {
        let p = review.tables.get(id).map(|t| pick(t, true)).unwrap_or_default();
        tables::restore_lines(doc, review, *id, &p);
    }
    for id in &ids {
        let p = review.tables.get(id).map(|t| pick(t, false)).unwrap_or_default();
        if p != Picked::default() {
            drop_new(doc, review, *id, &p)?;
        }
        tables::answer_header(doc, review, *id, true);
    }
    let cells: Vec<CellKey> = review.cells.keys().copied().collect();
    for k in cells {
        tables::restore_cell(doc, review, k);
    }
    tables::tidy(doc, review);
    Ok(())
}

/// The command that accepts or rejects every change.
pub fn resolve_all(doc: &Document, accept: bool) -> Result<Command, Refused> {
    swapped(doc, |d, r| {
        if accept {
            *r = Review { on: r.on, ..Default::default() };
            return Ok(());
        }
        reject_everything(d, r)
    })
}

/// The document as it was before the changes that wait for an answer.
pub fn original(doc: &Document) -> Document {
    let mut out = doc.clone();
    if let Ok(cmd) = resolve_all(doc, false) {
        let _ = cmd.apply(&mut out);
    }
    out.review = None;
    out
}
