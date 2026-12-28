//! Copy and paste inside Ledger (P8-S3). A [`Fragment`] is a piece of a document
//! with everything in it: styled text, tables with their cells and formulas,
//! charts. It serialises to JSON, which is Ledger's own clipboard format; plain
//! text and HTML for other programs are made from it in `ledger-app`.
//!
//! Pasting gives tables, rows, columns and blocks new ids, rewrites the formulas
//! of a pasted table to point at its own new rows and columns, and makes the
//! table name unique.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::formula::{self, Ref};
use crate::range::{Item, items, para_of, runs, with_para};
use crate::{
    Block, BlockId, BlockKind, ChartId, ChartSpec, ColumnItem, Command, DocPos, DocRange, Document, IdGen, ImageSpec, Media, Paragraph, Table, TableId,
    valid_table_name,
};

/// One block of a fragment. Text blocks may be a piece of a paragraph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Piece {
    Text { heading: Option<u8>, para: Paragraph },
    Table { table: Box<Table> },
    Chart { chart: Box<ChartSpec> },
    Columns { left: Option<SidePiece>, right: Option<SidePiece> },
    PageBreak,
    /// A picture with its file, so it pastes into another document too (P9-S3).
    Image { image: ImageSpec, media: Option<Media> },
    /// A contents block (P9-S5).
    Contents { contents: crate::contents::ContentsKind },
    /// A section break (P9-S6).
    SectionBreak { page: Box<crate::PageSetup>, restart_at: Option<u32> },
    /// A shape (P9-S11).
    Shape { shape: crate::ShapeSpec },
}

/// One side of a copied two-column row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SidePiece {
    Chart { chart: Box<ChartSpec> },
    Image { image: ImageSpec, media: Option<Media> },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Fragment {
    pub pieces: Vec<Piece>,
    /// The targets of the hyperlinks in the text (P9-S11).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub links: std::collections::BTreeMap<u32, crate::Link>,
    /// When each comment marked in the text was made (P18-S1), to tell whether
    /// a mark pasted back still means the same comment.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub comments: std::collections::BTreeMap<u32, String>,
}

impl Fragment {
    /// Ledger's own clipboard format.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(s: &str) -> Option<Self> {
        serde_json::from_str(s).ok().filter(|f: &Fragment| !f.pieces.is_empty())
    }
}

fn piece_of(doc: &Document, b: &Block, a: usize, z: usize) -> Option<Piece> {
    Some(match &b.kind {
        BlockKind::Paragraph { para } => Piece::Text { heading: None, para: para.slice(a, z) },
        BlockKind::Heading { level, para } => Piece::Text { heading: Some(*level), para: para.slice(a, z) },
        BlockKind::Table { table } => Piece::Table { table: Box::new(doc.tables.get(table)?.clone()) },
        BlockKind::Chart { chart } => Piece::Chart { chart: Box::new(doc.charts.get(chart)?.clone()) },
        BlockKind::Columns { left, right } => {
            let side = |c: &Option<ColumnItem>| match c {
                Some(ColumnItem::Chart(c)) => doc.charts.get(c).cloned().map(|c| SidePiece::Chart { chart: Box::new(c) }),
                Some(ColumnItem::Image(i)) => Some(SidePiece::Image { image: i.clone(), media: doc.media.get(&i.media).cloned() }),
                None => None,
            };
            Piece::Columns { left: side(left), right: side(right) }
        }
        BlockKind::PageBreak => Piece::PageBreak,
        BlockKind::Image { image } => Piece::Image { image: image.clone(), media: doc.media.get(&image.media).cloned() },
        BlockKind::Contents { contents } => Piece::Contents { contents: *contents },
        BlockKind::SectionBreak { page, restart_at } => Piece::SectionBreak { page: page.clone(), restart_at: *restart_at },
        BlockKind::Shape { shape } => Piece::Shape { shape: shape.clone() },
    })
}

/// What the range holds, to copy. `None` for a caret.
pub fn copy_range(doc: &Document, range: DocRange) -> Option<Fragment> {
    let (s, e) = range.ordered(doc)?;
    if s == e {
        return None;
    }
    let (si, ei) = (doc.block_index(s.block)?, doc.block_index(e.block)?);
    let mut pieces = Vec::new();
    for i in si..=ei {
        let b = &doc.blocks[i];
        let len = para_of(&b.kind).map_or(1, Paragraph::char_len);
        let (a, z) = (if i == si { s.offset } else { 0 }, if i == ei { e.offset } else { len });
        // A table, chart or page break counts when the selection takes the whole of it.
        if para_of(&b.kind).is_none() && a >= z {
            continue;
        }
        pieces.extend(piece_of(doc, b, a, z));
    }
    let mut links = std::collections::BTreeMap::new();
    for_links(&mut pieces, &mut |id| {
        if let Some(l) = doc.links.get(id) {
            links.insert(*id, l.clone());
        }
    });
    let mut comments = std::collections::BTreeMap::new();
    for_styles(&mut pieces, &mut |s| {
        if let Some((id, c)) = s.comment.and_then(|id| Some((id, doc.comments.get(&id)?))) {
            comments.insert(id, c.created.clone());
        }
    });
    (!pieces.is_empty()).then_some(Fragment { pieces, links, comments })
}

/// Call `f` on the style of every text run in `pieces`.
fn for_styles(pieces: &mut [Piece], f: &mut dyn FnMut(&mut crate::TextStyle)) {
    for p in pieces {
        if let Piece::Text { para, .. } = p {
            for r in &mut para.runs {
                if let crate::Run::Text { style, .. } = r {
                    f(style);
                }
            }
        }
    }
}

fn for_links(pieces: &mut [Piece], f: &mut dyn FnMut(&mut u32)) {
    for_styles(pieces, &mut |s| {
        if let Some(id) = s.link.as_mut() {
            f(id);
        }
    });
}

/// Comment marks travel with a cut or a move, not with a copy: a mark stays
/// only when `doc` has that comment and no text carries it any more.
fn adopt_comments(doc: &Document, frag: &mut Fragment) {
    let used: std::collections::BTreeSet<u32> = crate::comments::marks(doc).into_iter().map(|m| m.0).collect();
    let ours = std::mem::take(&mut frag.comments);
    for_styles(&mut frag.pieces, &mut |s| {
        s.comment = s.comment.filter(|id| !used.contains(id) && doc.comments.get(id).is_some_and(|c| ours.get(id) == Some(&c.created)));
    });
}

/// The fragment with its links renumbered for `doc`, and the commands that add
/// the targets `doc` lacks. A link whose target is unknown is dropped.
fn adopt_links(doc: &Document, frag: &Fragment) -> (Fragment, Vec<Command>) {
    let mut frag = frag.clone();
    let mut cmds = Vec::new();
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut next = crate::links::next_id(doc);
    let links = std::mem::take(&mut frag.links);
    for p in &mut frag.pieces {
        let Piece::Text { para, .. } = p else { continue };
        for r in &mut para.runs {
            let crate::Run::Text { style, .. } = r else { continue };
            let Some(id) = style.link else { continue };
            style.link = links.get(&id).map(|target| {
                *map.entry(id).or_insert_with(|| {
                    if let Some((k, _)) = doc.links.iter().find(|(_, l)| *l == target) {
                        return *k;
                    }
                    let k = next;
                    next += 1;
                    cmds.push(Command::SetLink { id: k, link: Some(target.clone()) });
                    k
                })
            });
        }
    }
    (frag, cmds)
}

/// Old ids to new ones for the tables pasted so far.
#[derive(Default)]
struct Remap {
    tables: HashMap<TableId, TableId>,
    rows: HashMap<crate::RowId, crate::RowId>,
    cols: HashMap<crate::ColId, crate::ColId>,
}

impl Remap {
    fn corner(&self, (r, c): (crate::RowId, crate::ColId)) -> (crate::RowId, crate::ColId) {
        (self.rows.get(&r).copied().unwrap_or(r), self.cols.get(&c).copied().unwrap_or(c))
    }

    fn formula(&self, own_old: TableId, text: &str) -> String {
        formula::map_refs(text, |r| {
            let ours = r.table.is_none() || r.table == Some(own_old);
            let table = match r.table {
                Some(t) if ours => Some(self.tables.get(&t).copied().unwrap_or(t)),
                t => t,
            };
            let new = if ours || self.tables.contains_key(&r.table.unwrap_or(own_old)) {
                Ref { table, start: self.corner(r.start), end: r.end.map(|c| self.corner(c)), abs: r.abs }
            } else {
                *r
            };
            formula::stored_ref(&new)
        })
    }

    fn chart(&self, c: &ChartSpec, id: ChartId) -> ChartSpec {
        let mut c = c.clone();
        c.id = id;
        let Some(&t) = self.tables.get(&c.range.table) else { return c };
        c.range.table = t;
        c.range.top = self.rows.get(&c.range.top).copied().unwrap_or(c.range.top);
        c.range.bottom = self.rows.get(&c.range.bottom).copied().unwrap_or(c.range.bottom);
        c.range.left = self.cols.get(&c.range.left).copied().unwrap_or(c.range.left);
        c.range.right = self.cols.get(&c.range.right).copied().unwrap_or(c.range.right);
        let rows = |v: &mut Vec<crate::RowId>| v.iter_mut().for_each(|r| *r = self.rows.get(r).copied().unwrap_or(*r));
        let cols = |v: &mut Vec<crate::ColId>| v.iter_mut().for_each(|c| *c = self.cols.get(c).copied().unwrap_or(*c));
        rows(&mut c.skip_rows);
        cols(&mut c.skip_cols);
        cols(&mut c.line_series);
        cols(&mut c.dashed_series);
        c
    }
}

/// A copy of `t` with new ids and a free name; its formulas follow.
fn fresh_table(doc: &Document, ids: &mut IdGen, t: &Table, map: &mut Remap, taken: &mut Vec<String>) -> Table {
    let id = ids.table();
    map.tables.insert(t.id, id);
    for r in &t.rows {
        map.rows.insert(*r, ids.row());
    }
    for c in &t.columns {
        map.cols.insert(c.id, ids.col());
    }
    let mut out = t.clone();
    out.id = id;
    out.rows = t.rows.iter().map(|r| map.rows[r]).collect();
    for c in &mut out.columns {
        c.id = map.cols[&c.id];
    }
    for m in &mut out.merges {
        m.row = map.rows[&m.row];
        m.col = map.cols[&m.col];
    }
    out.cells = t
        .cells
        .iter()
        .map(|((r, c), cell)| {
            let mut cell = cell.clone();
            if let crate::CellInput::Formula(f) = &cell.input {
                cell.input = crate::CellInput::Formula(map.formula(t.id, f));
            }
            ((map.rows[r], map.cols[c]), cell)
        })
        .collect();
    let free = |n: &str, taken: &[String]| doc.table_by_name(n).is_none() && !taken.iter().any(|x| x.eq_ignore_ascii_case(n));
    if !(free(&t.name, taken) && valid_table_name(&t.name)) {
        let base = if valid_table_name(&t.name) { t.name.clone() } else { "Table".to_string() };
        out.name = (2..).map(|n| format!("{base}_{n}")).find(|n| free(n, taken)).unwrap_or(base);
    }
    taken.push(out.name.clone());
    out
}

/// Builds the commands that insert pieces as whole blocks.
struct Inserter<'a> {
    doc: &'a Document,
    ids: &'a mut IdGen,
    cmds: Vec<Command>,
    map: Remap,
    names: Vec<String>,
    /// Index in the document where the next block goes.
    at: usize,
}

impl Inserter<'_> {
    fn push(&mut self, kind: BlockKind) -> BlockId {
        let id = self.ids.block();
        self.cmds.push(Command::InsertBlock { index: self.at, block: Block { id, kind } });
        self.at += 1;
        id
    }

    fn chart(&mut self, c: &ChartSpec) -> ChartId {
        let id = self.ids.chart();
        let spec = self.map.chart(c, id);
        self.cmds.push(Command::SetChart { id, chart: Some(Box::new(spec)) });
        id
    }

    /// The picture file a pasted image needs, unless the document has it.
    fn media(&mut self, name: &str, media: &Option<Media>) {
        if let Some(m) = media
            && !self.doc.media.contains_key(name)
        {
            self.cmds.push(Command::PutMedia { name: name.to_string(), media: Some(m.clone()) });
        }
    }

    fn side(&mut self, s: &SidePiece) -> ColumnItem {
        match s {
            SidePiece::Chart { chart } => ColumnItem::Chart(self.chart(chart)),
            SidePiece::Image { image, media } => {
                self.media(&image.media, media);
                ColumnItem::Image(image.clone())
            }
        }
    }

    /// Insert one piece; returns the block and its length in positions.
    fn piece(&mut self, p: &Piece) -> (BlockId, usize) {
        match p {
            Piece::Text { heading, para } => {
                let kind = match heading {
                    Some(level) => BlockKind::Heading { level: *level, para: para.clone() },
                    None => BlockKind::Paragraph { para: para.clone() },
                };
                (self.push(kind), para.char_len())
            }
            Piece::Table { table } => {
                let t = fresh_table(self.doc, self.ids, table, &mut self.map, &mut self.names);
                let block = self.ids.block();
                self.cmds.push(Command::AddTable { index: self.at, block, table: t });
                self.at += 1;
                (block, 1)
            }
            Piece::Chart { chart } => {
                let id = self.chart(chart);
                (self.push(BlockKind::Chart { chart: id }), 1)
            }
            Piece::Columns { left, right } => {
                let l = left.as_ref().map(|c| self.side(c));
                let r = right.as_ref().map(|c| self.side(c));
                (self.push(BlockKind::Columns { left: l, right: r }), 1)
            }
            Piece::PageBreak => (self.push(BlockKind::PageBreak), 1),
            Piece::Contents { contents } => (self.push(BlockKind::Contents { contents: *contents }), 1),
            Piece::SectionBreak { page, restart_at } => {
                (self.push(BlockKind::SectionBreak { page: page.clone(), restart_at: *restart_at }), 1)
            }
            Piece::Image { image, media } => {
                self.media(&image.media, media);
                (self.push(BlockKind::Image { image: image.clone() }), 1)
            }
            Piece::Shape { shape } => (self.push(BlockKind::Shape { shape: shape.clone() }), 1),
        }
    }
}

/// Paste `frag` at `at`. Text goes into the paragraph at the caret (the first
/// piece joins the text before it, the last piece the text after it); tables,
/// charts and page breaks become blocks of their own. Returns the command and
/// the caret after what was pasted. `None` for an empty fragment or a missing block.
pub fn paste(doc: &Document, ids: &mut IdGen, at: DocPos, frag: &Fragment) -> Option<(Command, DocPos)> {
    let at = crate::range::clamp(doc, at)?;
    let pi = doc.block_index(at.block)?;
    let (mut frag, link_cmds) = adopt_links(doc, frag);
    adopt_comments(doc, &mut frag);
    let link_cmds = &link_cmds;
    let (first, rest) = frag.pieces.split_first()?;
    let host = &doc.blocks[pi];
    let mut ins = Inserter { doc, ids, cmds: link_cmds.clone(), map: Remap::default(), names: Vec::new(), at: pi + 1 };
    let caret;
    match para_of(&host.kind) {
        Some(p) => {
            let all = items(p);
            let (head, tail) = (all[..at.offset].to_vec(), all[at.offset..].to_vec());
            let join = |mut front: Vec<Item>, with: &Paragraph, back: &[Item]| {
                let n = front.len() + with.char_len();
                front.extend(items(with));
                front.extend_from_slice(back);
                (front, n)
            };
            match (first, rest.split_last()) {
                (Piece::Text { para, .. }, None) => {
                    let (all, n) = join(head, para, &tail);
                    ins.cmds.push(Command::SetBlock { id: host.id, kind: with_para(&host.kind, Paragraph { runs: runs(&all), ..p.clone() }) });
                    caret = DocPos::new(host.id, n);
                }
                (first, _) => {
                    // The host keeps its text before the caret, plus the first piece if it is text.
                    let mut start = head;
                    let rest_all: &[Piece] = if let Piece::Text { para, .. } = first {
                        start.extend(items(para));
                        rest
                    } else {
                        &frag.pieces
                    };
                    ins.cmds.push(Command::SetBlock { id: host.id, kind: with_para(&host.kind, Paragraph { runs: runs(&start), ..p.clone() }) });
                    let (tail_piece, middle) = rest_all.split_last()?;
                    for m in middle {
                        ins.piece(m);
                    }
                    match tail_piece {
                        Piece::Text { heading, para } => {
                            let (all, n) = join(Vec::new(), para, &tail);
                            let kind = match heading {
                                Some(l) => BlockKind::Heading { level: *l, para: Paragraph { runs: runs(&all), ..para.clone() } },
                                None => BlockKind::Paragraph { para: Paragraph { runs: runs(&all), ..para.clone() } },
                            };
                            caret = DocPos::new(ins.push(kind), n);
                        }
                        other => {
                            let (id, n) = ins.piece(other);
                            if !tail.is_empty() {
                                ins.push(BlockKind::Paragraph { para: Paragraph { runs: runs(&tail), ..p.clone() } });
                            }
                            caret = DocPos::new(id, n);
                        }
                    }
                }
            }
        }
        None => {
            ins.at = pi + usize::from(at.offset >= 1);
            let mut last = None;
            for piece in &frag.pieces {
                last = Some(ins.piece(piece));
            }
            let (id, n) = last?;
            caret = DocPos::new(id, n);
        }
    }
    Some((Command::Batch(ins.cmds), caret))
}

/// [`paste`] for text from another program: on an empty line the first
/// paragraph keeps its own heading level, alignment and list marker.
pub fn paste_rich(doc: &Document, ids: &mut IdGen, at: DocPos, frag: &Fragment) -> Option<(Command, DocPos)> {
    let (mut cmd, caret) = paste(doc, ids, at, frag)?;
    let host = &doc.blocks[doc.block_index(at.block)?];
    let empty = para_of(&host.kind).is_some_and(|p| p.char_len() == 0);
    if let (true, Some(Piece::Text { heading, para }), Command::Batch(cmds)) = (empty, frag.pieces.first(), &mut cmd) {
        for c in cmds {
            if let Command::SetBlock { id, kind } = c
                && *id == host.id
                && let Some(runs) = para_of(kind).map(|p| p.runs.clone())
            {
                let para = Paragraph { runs, ..para.clone() };
                *kind = match heading {
                    Some(level) => BlockKind::Heading { level: *level, para },
                    None => BlockKind::Paragraph { para },
                };
            }
        }
    }
    Some((cmd, caret))
}
