//! From a point on a page to a place in the model, and back (P8-S2).
//!
//! Every glyph Typst lays out carries the span of the string literal it came
//! from and its byte offset inside that string. The span names the block's
//! file and the literal's position in it; the block's source map
//! ([`crate::Piece`]) says which characters of the model that literal holds.
//! Pictures and shapes (charts) only lead to their block.

use std::collections::HashMap;
use std::sync::Arc;

use ledger_model::{ColId, RowId};
use typst::foundations::Value;
use typst::introspection::{MetadataElem, Tag};
use typst::layout::{Frame, FrameItem, Point, Transform};
use typst::syntax::{FileId, Source, Span};

use crate::compile::prelude_id;
use crate::source::{Part, Target};

/// What a click landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Between two characters of a paragraph or heading: the caret goes to `offset`.
    Text { block: u64, offset: usize },
    /// A table cell.
    Cell { block: u64, row: RowId, col: ColId },
    /// A block that is selected as a whole (chart, two-column row).
    Block { block: u64 },
    /// A line of contents block `block` that leads to block `to` (P9-S5).
    Link { block: u64, to: u64 },
}

/// Where to draw the caret, in points from the page's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaretBox {
    pub page: usize,
    pub x: f32,
    pub top: f32,
    pub bottom: f32,
}

/// A block file as compiled: its parsed source and its map.
pub(crate) type Files = HashMap<FileId, (Source, Arc<Part>)>;

/// One glyph on a page, in page coordinates (points).
struct Glyph {
    x0: f64,
    x1: f64,
    top: f64,
    bottom: f64,
    span: Span,
    /// Byte offset of the glyph's first character in its string, and the bytes it covers.
    off: usize,
    len: usize,
}

/// A mark the prelude puts at the top left (`end` false) or bottom left of
/// the text area of a table row's first cell (P8-S6), in page points.
#[derive(Debug, Clone)]
struct RowMark {
    block: u64,
    row: u64,
    end: bool,
    x: f64,
    y: f64,
    /// Column widths, column ids and the cell insets (top marks only).
    cols: Vec<f64>,
    ids: Vec<u64>,
    inset: (f64, f64),
}

/// Every glyph, picture and shape of a frame, with absolute positions.
struct Items {
    glyphs: Vec<Glyph>,
    /// Pictures and shapes: (x0, y0, x1, y1, span).
    boxes: Vec<(f64, f64, f64, f64, Span)>,
    marks: Vec<RowMark>,
    /// Page break marks: (block, y) where the break ends the page.
    breaks: Vec<(u64, f64)>,
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

/// A row mark from a `metadata((ledger: "row", ...))` element, if that is what it is.
fn row_mark(value: &Value, x: f64, y: f64) -> Option<RowMark> {
    let Value::Dict(d) = value else { return None };
    let end = match d.get("ledger").ok()? {
        Value::Str(s) if s.as_str() == "row" => false,
        Value::Str(s) if s.as_str() == "row-end" => true,
        _ => return None,
    };
    let block = num(d.get("b").ok()?)? as u64;
    let row = num(d.get("r").ok()?)? as u64;
    let list = |key: &str| match d.get(key) {
        Ok(Value::Array(a)) => a.iter().filter_map(num).collect(),
        _ => Vec::new(),
    };
    let one = |key: &str| d.get(key).ok().and_then(num).unwrap_or(0.0);
    Some(RowMark {
        block,
        row,
        end,
        x,
        y,
        cols: list("cols"),
        ids: list("ids").into_iter().map(|v| v as u64).collect(),
        inset: (one("ix"), one("iy")),
    })
}

/// The block of a `metadata((ledger: "break", b: ...))` mark put before a page break (P8-S8).
fn break_mark(value: &Value) -> Option<u64> {
    let Value::Dict(d) = value else { return None };
    match d.get("ledger").ok()? {
        Value::Str(s) if s.as_str() == "break" => num(d.get("b").ok()?).map(|b| b as u64),
        _ => None,
    }
}

fn collect(frame: &Frame, ts: Transform, out: &mut Items) {
    for (pos, item) in frame.items() {
        let ts = ts.pre_concat(Transform::translate(pos.x, pos.y));
        match item {
            FrameItem::Group(g) => collect(&g.frame, ts.pre_concat(g.transform), out),
            FrameItem::Text(t) => {
                let size = t.size.to_pt();
                let m = t.font.metrics();
                let (asc, desc) = (m.ascender.get() * size, -m.descender.get() * size);
                let mut x = 0.0;
                for g in &t.glyphs {
                    let w = g.x_advance.get() * size;
                    let a = Point::new(typst::layout::Abs::pt(x), typst::layout::Abs::pt(-asc)).transform(ts);
                    let b = Point::new(typst::layout::Abs::pt(x + w), typst::layout::Abs::pt(desc)).transform(ts);
                    let range = g.range();
                    let len = t.text.get(range.clone()).map_or(range.len(), str::len);
                    out.glyphs.push(Glyph {
                        x0: a.x.to_pt().min(b.x.to_pt()),
                        x1: a.x.to_pt().max(b.x.to_pt()),
                        top: a.y.to_pt().min(b.y.to_pt()),
                        bottom: a.y.to_pt().max(b.y.to_pt()),
                        span: g.span.0,
                        off: g.span.1 as usize,
                        len,
                    });
                    x += w;
                }
            }
            FrameItem::Image(_, size, span) => {
                let a = Point::zero().transform(ts);
                let b = Point::new(size.x, size.y).transform(ts);
                out.boxes.push((a.x.to_pt(), a.y.to_pt(), b.x.to_pt(), b.y.to_pt(), *span));
            }
            FrameItem::Tag(Tag::Start(content, _)) => {
                if let Some(m) = content.to_packed::<MetadataElem>() {
                    let p = Point::zero().transform(ts);
                    if let Some(mark) = row_mark(&m.value, p.x.to_pt(), p.y.to_pt()) {
                        out.marks.push(mark);
                    } else if let Some(block) = break_mark(&m.value) {
                        out.breaks.push((block, p.y.to_pt()));
                    }
                }
            }
            FrameItem::Shape(_, _) | FrameItem::Link(..) | FrameItem::Tag(_) => {}
        }
    }
}

fn items(frame: &Frame) -> Items {
    let mut out = Items { glyphs: vec![], boxes: vec![], marks: vec![], breaks: vec![] };
    collect(frame, Transform::identity(), &mut out);
    out
}

/// A block file and one of its literals.
type Mapped<'a> = (&'a Part, &'a Target);

/// The block file and literal a span points into. Text from a call such as
/// `text(weight: "bold", "...")` carries the call's span: the literal is the
/// only one inside it.
fn piece_of(files: &Files, span: Span) -> Option<Mapped<'_>> {
    let (source, part) = files.get(&span.id()?)?;
    let range = source.find(span)?.range();
    let mut inside = part.map.iter().filter(|p| range.contains(&p.at));
    match (inside.next(), inside.next()) {
        (Some(piece), None) => Some((part, &piece.target)),
        _ => None,
    }
}

fn chars_in(s: &str, bytes: usize) -> usize {
    let mut b = bytes.min(s.len());
    while !s.is_char_boundary(b) {
        b -= 1;
    }
    s[..b].chars().count()
}

/// What is under `(x, y)` (points) on the page `frame`. A click beside a line
/// goes to the nearest character on that line; between lines, to the nearest line.
///
/// A point inside a table is that table's cell, from the prelude's row marks
/// (P8-S6). Other text drawn by the prelude (unit captions) carries the
/// prelude's spans or none; it leads to the block that starts above it
/// (`blocks`, this page's block starts).
pub(crate) fn hit(files: &Files, frame: &Frame, blocks: &[(u64, f32)], x: f64, y: f64) -> Option<Hit> {
    // Table cells first: an empty cell has no glyph to find (P8-S6).
    for t in tables(frame) {
        if let Some((row, col)) = t.cell_at(x as f32, y as f32) {
            return Some(Hit::Cell { block: t.block, row, col });
        }
    }
    let it = items(frame);
    let prelude = prelude_id();
    let block_above = |y: f64| blocks.iter().rev().find(|b| b.1 as f64 <= y + 0.5).or(blocks.first()).map(|b| b.0);
    for &(x0, y0, x1, y1, span) in &it.boxes {
        if (x0.min(x1)..=x0.max(x1)).contains(&x) && (y0.min(y1)..=y0.max(y1)).contains(&y) {
            let block = match span.id().and_then(|id| files.get(&id)) {
                Some((_, part)) => Some(part.block),
                // Pictures placed by the prelude (charts): the block they start in.
                None if span.id().is_none_or(|id| id == prelude) => block_above(y0.min(y1)),
                None => None,
            };
            if let Some(block) = block {
                return Some(Hit::Block { block });
            }
        }
    }
    let mut best: Option<(f64, &Glyph, Option<Mapped>)> = None;
    for g in &it.glyphs {
        let mapped = piece_of(files, g.span);
        // Header and footer text comes from `main.typ`: not part of any block.
        if mapped.is_none() && g.span.id().is_some_and(|id| id != prelude) {
            continue;
        }
        let dy = if y < g.top { g.top - y } else if y > g.bottom { y - g.bottom } else { 0.0 };
        let dx = if x < g.x0 { g.x0 - x } else if x > g.x1 { x - g.x1 } else { 0.0 };
        // A line away counts for more than any distance along the line.
        let d = dy * 10_000.0 + dx;
        if best.as_ref().is_none_or(|b| d < b.0) {
            best = Some((d, g, mapped));
        }
    }
    let (_, g, mapped) = best?;
    let Some((part, target)) = mapped else {
        return block_above((g.top + g.bottom) / 2.0).map(|block| Hit::Block { block });
    };
    let right_half = x > (g.x0 + g.x1) / 2.0;
    Some(match target {
        Target::Text { start, text } => {
            let off = if right_half { g.off + g.len } else { g.off };
            Hit::Text { block: part.block, offset: start + chars_in(text, off) }
        }
        Target::Field { at } => Hit::Text { block: part.block, offset: at + usize::from(right_half || g.off > 0) },
        Target::Cell { row, col, .. } => Hit::Cell { block: part.block, row: *row, col: *col },
        Target::Link { to } => Hit::Link { block: part.block, to: *to },
    })
}

/// Where the caret before character `offset` of `block` is drawn on `frame`,
/// if that character is on this page. `offset` at the end of a piece is drawn
/// after its last glyph.
pub(crate) fn caret(files: &Files, frame: &Frame, page: usize, block: u64, offset: usize) -> Option<CaretBox> {
    let it = items(frame);
    let mut after: Option<CaretBox> = None;
    for g in &it.glyphs {
        let Some((part, target)) = piece_of(files, g.span) else { continue };
        if part.block != block {
            continue;
        }
        let (start, len, at) = match target {
            Target::Text { start, text } => {
                if offset < *start || offset > start + text.chars().count() {
                    continue;
                }
                let byte = text.char_indices().nth(offset - start).map_or(text.len(), |(b, _)| b);
                (*start, text.len(), byte)
            }
            Target::Field { at } => {
                if offset != *at && offset != at + 1 {
                    continue;
                }
                (*at, usize::MAX, if offset == *at { 0 } else { usize::MAX })
            }
            Target::Cell { .. } | Target::Link { .. } => continue,
        };
        let _ = (start, len);
        let bx = |x: f64| CaretBox { page, x: x as f32, top: g.top as f32, bottom: g.bottom as f32 };
        if at >= g.off && at < g.off + g.len.max(1) {
            return Some(bx(g.x0));
        }
        if at >= g.off + g.len {
            // Keep the end of the last glyph before `at`, in case nothing starts there.
            after = Some(bx(g.x1));
        }
    }
    after
}

/// One glyph of a paragraph or heading on a page: the character it starts at
/// (a field's glyphs all carry the field's place) and its box in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphBox {
    pub block: u64,
    pub at: usize,
    pub x0: f32,
    pub x1: f32,
    pub top: f32,
    pub bottom: f32,
}

/// Every glyph of text blocks on `frame`, in drawing order (P8-S4). Table cells,
/// captions, headers and footers are left out.
pub(crate) fn glyph_boxes(files: &Files, frame: &Frame) -> Vec<GlyphBox> {
    let mut out = Vec::new();
    for g in items(frame).glyphs {
        let Some((part, target)) = piece_of(files, g.span) else { continue };
        let at = match target {
            Target::Text { start, text } => start + chars_in(text, g.off),
            Target::Field { at } => *at,
            Target::Cell { .. } | Target::Link { .. } => continue,
        };
        out.push(GlyphBox { block: part.block, at, x0: g.x0 as f32, x1: g.x1 as f32, top: g.top as f32, bottom: g.bottom as f32 });
    }
    out
}

/// A line's worth of glyphs of one block: the characters `from..to` it shows
/// and the box around them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineBox {
    pub block: u64,
    pub from: usize,
    pub to: usize,
    pub x0: f32,
    pub top: f32,
    pub x1: f32,
    pub bottom: f32,
}

/// Join neighbouring glyphs of the same block on the same line.
pub(crate) fn lines(glyphs: impl IntoIterator<Item = GlyphBox>) -> Vec<LineBox> {
    let mut out: Vec<LineBox> = Vec::new();
    for g in glyphs {
        if let Some(l) = out.last_mut()
            && l.block == g.block
            && (l.top - g.top).abs() < 0.5
            && (l.bottom - g.bottom).abs() < 0.5
            && g.x0 >= l.x0 - 0.5
        {
            l.from = l.from.min(g.at);
            l.to = l.to.max(g.at + 1);
            l.x0 = l.x0.min(g.x0);
            l.x1 = l.x1.max(g.x1);
            continue;
        }
        out.push(LineBox { block: g.block, from: g.at, to: g.at + 1, x0: g.x0, top: g.top, x1: g.x1, bottom: g.bottom });
    }
    out
}

/// Every text run of a frame, one per line.
pub(crate) fn text_of(frame: &Frame) -> String {
    fn walk(frame: &Frame, out: &mut String) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(g) => walk(&g.frame, out),
                FrameItem::Text(t) => {
                    out.push_str(&t.text);
                    out.push('\n');
                }
                _ => {}
            }
        }
    }
    let mut out = String::new();
    walk(frame, &mut out);
    out
}

/// One row of a table as drawn on a page (P8-S6): its id and its top and
/// bottom in points (cell borders, not the text).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowBox {
    pub row: RowId,
    pub top: f32,
    pub bottom: f32,
}

/// One column: its id and its left and right edges in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColBox {
    pub col: ColId,
    pub x0: f32,
    pub x1: f32,
}

/// A table's part on one page: the rows drawn there (repeated header rows
/// included, in drawing order) and the columns.
#[derive(Debug, Clone, PartialEq)]
pub struct TableBox {
    pub block: u64,
    pub rows: Vec<RowBox>,
    pub cols: Vec<ColBox>,
    /// The padding left and right of every cell, 0.75 of the table's font size.
    pub inset_x: f32,
}

impl TableBox {
    /// The rectangle around every row and column, in points: (x0, top, x1, bottom).
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        let x0 = self.cols.first().map_or(0.0, |c| c.x0);
        let x1 = self.cols.last().map_or(0.0, |c| c.x1);
        let top = self.rows.iter().map(|r| r.top).fold(f32::MAX, f32::min);
        let bottom = self.rows.iter().map(|r| r.bottom).fold(f32::MIN, f32::max);
        (x0, top, x1, bottom)
    }

    /// The row and column under `(x, y)`, if inside the table.
    pub fn cell_at(&self, x: f32, y: f32) -> Option<(RowId, ColId)> {
        let r = self.rows.iter().find(|r| (r.top..=r.bottom).contains(&y))?;
        let c = self.cols.iter().find(|c| (c.x0..=c.x1).contains(&x))?;
        Some((r.row, c.col))
    }
}

/// The tables on `frame`, from the prelude's row marks.
pub(crate) fn tables(frame: &Frame) -> Vec<TableBox> {
    let marks = items(frame).marks;
    let mut out: Vec<TableBox> = Vec::new();
    for (i, m) in marks.iter().enumerate() {
        if m.end || m.cols.is_empty() || m.cols.len() != m.ids.len() {
            continue;
        }
        // The bottom mark of the same row comes next among this row's marks.
        let Some(end) = marks[i + 1..].iter().find(|e| e.end && e.block == m.block && e.row == m.row) else { continue };
        let (ix, iy) = m.inset;
        let row = RowBox { row: RowId(m.row), top: (m.y - iy) as f32, bottom: (end.y + iy) as f32 };
        let x0 = m.x - ix;
        let mut x = x0;
        let cols: Vec<ColBox> = m
            .cols
            .iter()
            .zip(&m.ids)
            .map(|(w, id)| {
                let c = ColBox { col: ColId(*id), x0: x as f32, x1: (x + w) as f32 };
                x += w;
                c
            })
            .collect();
        // A new box when the block changes or the columns moved (another table instance).
        match out.last_mut() {
            Some(t) if t.block == m.block && t.cols.first().is_some_and(|c| (c.x0 - x0 as f32).abs() < 0.5) => t.rows.push(row),
            _ => out.push(TableBox { block: m.block, rows: vec![row], cols, inset_x: ix as f32 }),
        }
    }
    out
}

/// Where a chart (or other picture the prelude placed) is on a page: its
/// block and box in points (P8-S8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockBox {
    pub block: u64,
    pub x0: f32,
    pub top: f32,
    pub x1: f32,
    pub bottom: f32,
}

/// The pictures of blocks on `frame` (charts), with the block each belongs to.
/// `blocks` are this page's block starts, as for `hit`.
pub(crate) fn block_boxes(files: &Files, frame: &Frame, blocks: &[(u64, f32)]) -> Vec<BlockBox> {
    let prelude = prelude_id();
    let block_above = |y: f64| blocks.iter().rev().find(|b| b.1 as f64 <= y + 0.5).or(blocks.first()).map(|b| b.0);
    let mut out = Vec::new();
    for (x0, y0, x1, y1, span) in items(frame).boxes {
        let block = match span.id().and_then(|id| files.get(&id)) {
            Some((_, part)) => Some(part.block),
            None if span.id().is_none_or(|id| id == prelude) => block_above(y0.min(y1)),
            None => None,
        };
        if let Some(block) = block {
            out.push(BlockBox { block, x0: x0.min(x1) as f32, top: y0.min(y1) as f32, x1: x0.max(x1) as f32, bottom: y0.max(y1) as f32 });
        }
    }
    out
}

/// The page breaks on `frame`: block and y (points) where the page ends.
pub(crate) fn page_breaks(frame: &Frame) -> Vec<(u64, f32)> {
    items(frame).breaks.into_iter().map(|(b, y)| (b, y as f32)).collect()
}
