//! Records of rows, columns and cells, and of the ranges that row and column
//! deletions pull in (see "Automatic range changes" in the module's notes).

use std::collections::{BTreeMap, BTreeSet};

use super::ranges::*;
use super::{CellKey, CellTrack, GoneCol, GoneRow, Mark, Review, Seg, Stamp};
use crate::{Block, BlockId, BlockKind, Cell, CellInput, ChartId, ChartRange, ChartSpec, ColId, Column, ColumnItem, Command, Document, Rule, RowId, Table, TableId};

fn gone_ids<T: Copy>(list: &[(T, Mark)]) -> Vec<T> {
    list.iter().filter(|(_, m)| matches!(m, Mark::Gone(_))).map(|(id, _)| *id).collect()
}

/// The deletions that are waiting for an answer.
pub(super) fn pending(review: &Review) -> LineMap {
    review
        .tables
        .iter()
        .filter(|(_, t)| !t.gone_rows.is_empty() || !t.gone_cols.is_empty())
        .map(|(id, t)| {
            (*id, Lines {
                rows: t.rows.iter().map(|r| r.0).collect(),
                gone_rows: gone_ids(&t.rows),
                cols: t.cols.iter().map(|c| c.0).collect(),
                gone_cols: gone_ids(&t.cols),
            })
        })
        .collect()
}

/// A cell wherever it is: in the document, in a table taken away, or in a row or column taken away.
fn cell<'a>(doc: &'a Document, review: &'a Review, (t, r, c): CellKey) -> Option<&'a Cell> {
    let here = doc.tables.get(&t).or_else(|| review.rest.gone_tables.get(&t)).and_then(|t| t.cells.get(&(r, c)));
    here.or_else(|| {
        let track = review.tables.get(&t)?;
        let in_row = track.gone_rows.get(&r).and_then(|g| g.cells.iter().find(|x| x.0 == c).map(|x| &x.1));
        in_row.or_else(|| track.gone_cols.get(&c).and_then(|g| g.cells.iter().find(|x| x.0 == r).map(|x| &x.1)))
    })
}

fn input(doc: &Document, review: &Review, key: CellKey) -> CellInput {
    cell(doc, review, key).map_or(CellInput::Blank, |c| c.input.clone())
}

fn set_input(doc: &mut Document, review: &mut Review, (t, r, c): CellKey, new: CellInput) {
    if let Some(track) = review.tables.get_mut(&t) {
        let in_row = track.gone_rows.get_mut(&r).and_then(|g| g.cells.iter_mut().find(|x| x.0 == c).map(|x| &mut x.1));
        let there = match in_row {
            Some(x) => Some(x),
            None => track.gone_cols.get_mut(&c).and_then(|g| g.cells.iter_mut().find(|x| x.0 == r).map(|x| &mut x.1)),
        };
        if let Some(cell) = there {
            cell.input = new;
            return;
        }
    }
    let table = match doc.tables.get_mut(&t) {
        Some(t) => Some(t),
        None => review.rest.gone_tables.get_mut(&t),
    };
    let Some(table) = table.filter(|x| x.row_index(r).is_some() && x.col_index(c).is_some()) else { return };
    let cell = table.cells.entry((r, c)).or_insert_with(|| Cell::new(CellInput::Blank));
    cell.input = new;
    if cell.is_empty() {
        table.cells.remove(&(r, c));
    }
}

/// Tables that are new with their block: their cells, rows and columns are part of that change.
pub(super) fn fresh(doc: &Document, review: &Review) -> BTreeSet<TableId> {
    let moved = gone_blocks(review);
    doc.blocks
        .iter()
        .filter_map(|b| match b.kind {
            BlockKind::Table { table } => {
                let new = review.blocks.get(&b.id).is_some_and(|t| t.ins.is_some());
                (new && !review.rest.placed.contains(&b.id) && !moved.iter().any(|g| g.id == b.id)).then_some(table)
            }
            _ => None,
        })
        .collect()
}

fn gone_blocks(review: &Review) -> Vec<&Block> {
    let segs = review.blocks.values().flat_map(|t| &t.segs);
    review.head.iter().chain(segs).filter_map(|s| if let Seg::GoneBlock { block, .. } = s { Some(block) } else { None }).collect()
}

fn is_new<T: PartialEq>(list: &[(T, Mark)], id: T) -> bool {
    list.iter().any(|(x, m)| *x == id && matches!(m, Mark::Ins(_)))
}

/// The cell is in a row, column or table that is itself a change.
fn in_new(review: &Review, fresh: &BTreeSet<TableId>, (t, r, c): CellKey) -> bool {
    fresh.contains(&t) || review.tables.get(&t).is_some_and(|x| is_new(&x.rows, r) || is_new(&x.cols, c))
}

fn put<K: Ord, V>(map: &mut BTreeMap<K, V>, key: K, v: Option<V>) {
    match v {
        Some(v) => drop(map.insert(key, v)),
        None => drop(map.remove(&key)),
    }
}

/// The lines `lines` hold are gone, `dropped` among them for good: follow in
/// everything the review keeps. What the document holds stays as it is.
fn drop_for_good(doc: &Document, review: &mut Review, lines: &LineMap, dropped: &LineMap) {
    let step = Step { lines, dropped, moves: &BTreeMap::new() };
    for (key, full) in std::mem::take(&mut review.rest.full_cells) {
        let now = input(doc, review, key);
        put(&mut review.rest.full_cells, key, step.input(key.0, &now, Some(&full)).1);
    }
    for ((t, ..), c) in &mut review.cells {
        (c.was, c.full) = step.input(*t, &c.was, c.full.as_deref());
    }
    for (id, full) in std::mem::take(&mut review.rest.full_charts) {
        if let Some(c) = doc.charts.get(&id).or_else(|| review.rest.gone_charts.get(&id)) {
            put(&mut review.rest.full_charts, id, step.range(c.range, Some(full)).1);
        }
    }
    for (name, full) in std::mem::take(&mut review.rest.full_names) {
        if let Some(now) = doc.names.get(&name) {
            put(&mut review.rest.full_names, name, step.text(TableId(0), now, Some(&full)).1);
        }
    }
    if let Some(full) = review.rest.full_rules.take() {
        review.rest.full_rules = step.rules(&doc.rules, Some(&full)).1;
    }
}

/// The lines `back` have come back into the document; `gone` holds those still
/// gone. Every range that held them holds them again.
fn bring_back(doc: &mut Document, review: &mut Review, gone: &LineMap, back: &LineMap) {
    let none = Lines::default();
    let range = |full: ChartRange, now: ChartRange| {
        let b = back.get(&full.table).unwrap_or(&none);
        on_axes(gone, full, now, (&|l, c| widen(&l.rows, &l.gone_rows, &b.gone_rows, c), &|l, c| widen(&l.cols, &l.gone_cols, &b.gone_cols, c)))
    };
    let text = |own: TableId, full: &str, now: &str| on_pairs(own, full, now, &range);
    for (key, full) in std::mem::take(&mut review.rest.full_cells) {
        let CellInput::Formula(now) = input(doc, review, key) else { continue };
        let new = text(key.0, &full, &now);
        put(&mut review.rest.full_cells, key, (new != full).then_some(full));
        set_input(doc, review, key, CellInput::Formula(new));
    }
    for ((t, ..), c) in &mut review.cells {
        if let (CellInput::Formula(now), Some(full)) = (&mut c.was, &c.full) {
            *now = text(*t, full, now);
            if now == full {
                c.full = None;
            }
        }
    }
    for (id, full) in std::mem::take(&mut review.rest.full_charts) {
        let Some(c) = doc.charts.get_mut(&id).or_else(|| review.rest.gone_charts.get_mut(&id)) else { continue };
        c.range = range(full, c.range);
        let same = c.range == full;
        put(&mut review.rest.full_charts, id, (!same).then_some(full));
    }
    for (name, full) in std::mem::take(&mut review.rest.full_names) {
        let Some(now) = doc.names.get_mut(&name) else { continue };
        *now = text(TableId(0), &full, now);
        let same = *now == full;
        put(&mut review.rest.full_names, name, (!same).then_some(full));
    }
    if let Some(mut full) = review.rest.full_rules.take()
        && full.len() == doc.rules.len()
    {
        for (n, f) in rule_texts(&mut doc.rules).into_iter().zip(rule_texts(&mut full)) {
            *n = text(TableId(0), f, n);
        }
        review.rest.full_rules = (full != doc.rules).then_some(full);
    }
}

/// A kept range says something only while one of its corners waits to come back.
fn drop_settled(review: &mut Review) {
    let lines = pending(review);
    let waits = |own: TableId, text: &str| {
        let found = std::cell::Cell::new(false);
        map_ranges(own, text, &|r| {
            if let Some(l) = lines.get(&r.table) {
                let hit = [r.top, r.bottom].iter().any(|x| l.gone_rows.contains(x)) || [r.left, r.right].iter().any(|x| l.gone_cols.contains(x));
                found.set(found.get() || hit);
            }
            r
        });
        found.get()
    };
    let rest = &mut review.rest;
    rest.full_cells.retain(|k, f| waits(k.0, f));
    rest.full_names.retain(|_, f| waits(TableId(0), f));
    rest.full_charts.retain(|_, r| {
        lines.get(&r.table).is_some_and(|l| {
            l.gone_rows.contains(&r.top) || l.gone_rows.contains(&r.bottom) || l.gone_cols.contains(&r.left) || l.gone_cols.contains(&r.right)
        })
    });
    rest.full_rules = rest.full_rules.take().filter(|r| rule_texts(&mut r.clone()).iter().any(|f| waits(TableId(0), f)));
    for ((t, ..), c) in &mut review.cells {
        c.full = c.full.take().filter(|f| waits(*t, f));
    }
}

/// Drop records that no longer say anything.
pub(super) fn tidy(doc: &Document, review: &mut Review) {
    // Tables and charts are kept only for blocks that may come back.
    let mut tables = BTreeSet::new();
    let mut charts = BTreeSet::new();
    let kinds = gone_blocks(review).into_iter().map(|b| &b.kind).chain(review.blocks.values().filter_map(|t| t.was.as_ref().map(|w| &w.1)));
    for k in kinds {
        kind_refs(k, &mut tables, &mut charts);
    }
    review.rest.gone_tables.retain(|id, _| tables.contains(id) && !doc.tables.contains_key(id));
    review.rest.gone_charts.retain(|id, _| charts.contains(id) && !doc.charts.contains_key(id));
    // A table gone for good takes its pending deletions along.
    let mut lines = pending(review);
    lines.retain(|id, _| !doc.tables.contains_key(id) && !review.rest.gone_tables.contains_key(id));
    if !lines.is_empty() {
        drop_for_good(doc, review, &lines, &lines);
    }
    let Review { tables, cells, rest, .. } = review;
    let known = |t: &TableId| doc.tables.contains_key(t) || rest.gone_tables.contains_key(t);
    tables.retain(|id, t| {
        if !t.rows_wait() && doc.tables.get(id).or_else(|| rest.gone_tables.get(id)).is_none_or(|x| t.header == Some(x.header_rows)) {
            t.header = None;
        }
        known(id) && (t.header.is_some() || t.rows_wait() || t.cols.iter().any(|c| c.1 != Mark::Same))
    });
    cells.retain(|(t, ..), _| known(t));
    let stale: Vec<CellKey> = rest.full_cells.keys().filter(|(t, ..)| !known(t)).copied().collect();
    stale.iter().for_each(|k| {
        rest.full_cells.remove(k);
    });
    drop_settled(review);
    let done: Vec<CellKey> = review.cells.iter().filter(|(k, c)| input(doc, review, **k) == c.was && review.rest.full_cells.get(k) == c.full.as_ref()).map(|(k, _)| *k).collect();
    done.iter().for_each(|k| {
        review.cells.remove(k);
    });
}

pub(super) fn kind_refs(k: &BlockKind, tables: &mut BTreeSet<TableId>, charts: &mut BTreeSet<ChartId>) {
    match k {
        BlockKind::Table { table } => {
            tables.insert(*table);
        }
        BlockKind::Chart { chart } => {
            charts.insert(*chart);
        }
        BlockKind::Columns { left, right } => charts.extend([left, right].into_iter().flatten().filter_map(ColumnItem::chart)),
        _ => {}
    }
}

enum Op {
    RowIn(TableId, RowId, Option<RowId>),
    RowOut(TableId, RowId, Vec<(ColId, Cell)>),
    ColIn(TableId, ColId, Option<ColId>),
    ColOut(TableId, Column, Vec<(RowId, Cell)>),
}

struct Shape {
    rows: Vec<RowId>,
    cols: Vec<ColId>,
    header: u32,
}

/// One edit as seen from the inverses of its commands.
pub(super) struct Edit {
    before: BTreeMap<TableId, Shape>,
    ops: Vec<Op>,
    moved: BTreeSet<TableId>,
    /// The first old input of every cell set.
    cells: BTreeMap<CellKey, CellInput>,
    removed: Vec<Table>,
    charts: BTreeMap<ChartId, Option<ChartSpec>>,
    names: BTreeMap<String, Option<String>>,
    rules: Option<Vec<Rule>>,
    placed: Vec<BlockId>,
    blocks: bool,
    /// Tables whose number of header rows was set.
    headers: Vec<TableId>,
}

fn structure_of(c: &Command) -> Option<TableId> {
    match c {
        Command::InsertRow { table, .. }
        | Command::DeleteRow { table, .. }
        | Command::InsertColumn { table, .. }
        | Command::DeleteColumn { table, .. }
        | Command::MoveRow { table, .. }
        | Command::MoveColumn { table, .. } => Some(*table),
        _ => None,
    }
}

impl Edit {
    pub fn new(doc: &Document, parts: &[Command]) -> Self {
        let before = parts
            .iter()
            .filter_map(structure_of)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| {
                let t = doc.tables.get(&id)?;
                Some((id, Shape { rows: t.rows.clone(), cols: t.columns.iter().map(|c| c.id).collect(), header: t.header_rows }))
            })
            .collect();
        Edit {
            before,
            ops: Vec::new(),
            moved: BTreeSet::new(),
            cells: BTreeMap::new(),
            removed: Vec::new(),
            charts: BTreeMap::new(),
            names: BTreeMap::new(),
            rules: None,
            placed: Vec::new(),
            blocks: false,
            headers: Vec::new(),
        }
    }

    /// A command was applied; `inv` undoes it and so holds what was there.
    pub fn saw(&mut self, doc: &Document, inv: &Command) {
        match inv {
            Command::SetCell { table, row, col, cell } => {
                let old = cell.as_ref().map_or(CellInput::Blank, |c| c.input.clone());
                self.cells.entry((*table, *row, *col)).or_insert(old);
            }
            Command::DeleteRow { table, row } => {
                let next = doc.tables.get(table).and_then(|t| t.rows.get(t.row_index(*row)? + 1).copied());
                self.ops.push(Op::RowIn(*table, *row, next));
            }
            Command::InsertRow { table, row, cells, .. } => self.ops.push(Op::RowOut(*table, *row, cells.clone())),
            Command::DeleteColumn { table, col } => {
                let next = doc.tables.get(table).and_then(|t| t.columns.get(t.col_index(*col)? + 1).map(|c| c.id));
                self.ops.push(Op::ColIn(*table, *col, next));
            }
            Command::InsertColumn { table, column, cells, .. } => self.ops.push(Op::ColOut(*table, column.clone(), cells.clone())),
            Command::MoveRow { table, .. } | Command::MoveColumn { table, .. } => {
                self.moved.insert(*table);
            }
            Command::AddTable { table, .. } | Command::AddDataTable { table } => {
                self.blocks = true;
                self.removed.push(table.clone());
            }
            Command::UnplaceTable { id } => {
                self.blocks = true;
                self.placed.extend(doc.blocks.iter().find(|b| b.kind == BlockKind::Table { table: *id }).map(|b| b.id));
            }
            Command::SetChart { id, chart } => {
                self.charts.entry(*id).or_insert_with(|| chart.as_deref().cloned());
            }
            Command::SetTableProps { id, .. } => self.headers.push(*id),
            Command::SetName { name, target } => {
                self.names.entry(name.clone()).or_insert_with(|| target.clone());
            }
            Command::SetRules { rules } => {
                self.rules.get_or_insert_with(|| rules.clone());
            }
            Command::InsertBlock { .. }
            | Command::RemoveBlock { .. }
            | Command::MoveBlock { .. }
            | Command::SetBlock { .. }
            | Command::PlaceTable { .. }
            | Command::RemoveTable { .. } => self.blocks = true,
            _ => {}
        }
    }

    /// Bring the records up to date; the text records already are.
    pub fn finish(self, doc: &mut Document, review: &mut Review, stamp: &Stamp, shown: &dyn Fn(CellKey) -> String) {
        let on = review.on;
        if on {
            review.rest.placed.extend(&self.placed);
        }
        for t in self.removed {
            review.rest.gone_tables.insert(t.id, t);
        }
        for c in self.charts.values().flatten().filter(|c| !doc.charts.contains_key(&c.id)) {
            review.rest.gone_charts.insert(c.id, c.clone());
        }
        // Set by hand, it is the original's number too.
        for id in self.headers.iter().filter(|id| !self.before.contains_key(id)) {
            if let (Some(t), Some(now)) = (review.tables.get_mut(id), doc.tables.get(id)) {
                t.header = t.header.map(|_| now.header_rows);
            }
        }
        let shapes = !self.ops.is_empty() || !self.moved.is_empty();
        let refs = !self.cells.is_empty() || !self.charts.is_empty() || !self.names.is_empty() || self.rules.is_some();
        if !shapes && !refs {
            if self.blocks {
                review.rest.placed.retain(|b| doc.block_index(*b).is_some());
                tidy(doc, review);
            }
            return;
        }
        let fresh = fresh(doc, review);
        // Rows and columns that go without a record: new ones, or tracking is off.
        let mut dropped = LineMap::new();
        for (id, shape) in &self.before {
            if !fresh.contains(id) {
                let t = review.tables.entry(*id).or_default();
                fill(&mut t.rows, &shape.rows);
                t.header.get_or_insert(shape.header);
                fill(&mut t.cols, &shape.cols);
                dropped.insert(*id, Lines::default());
            }
        }
        for op in self.ops {
            let id = match &op {
                Op::RowIn(t, ..) | Op::RowOut(t, ..) | Op::ColIn(t, ..) | Op::ColOut(t, ..) => *t,
            };
            let (Some(d), Some(t)) = (dropped.get_mut(&id), review.tables.get_mut(&id)) else { continue };
            let new = if on { Mark::Ins(stamp.clone()) } else { Mark::Same };
            match op {
                Op::RowIn(_, row, next) => put_in(&mut t.rows, row, next, new),
                Op::ColIn(_, col, next) => put_in(&mut t.cols, col, next, new),
                Op::RowOut(_, row, cells) => {
                    if on && !is_new(&t.rows, row) {
                        set_mark(&mut t.rows, row, Mark::Gone(stamp.clone()));
                        let shape = &self.before[&id];
                        let header = shape.rows.iter().position(|r| *r == row).is_some_and(|i| i < shape.header as usize);
                        t.gone_rows.insert(row, GoneRow { header, cells });
                    } else {
                        d.gone_rows.push(row);
                    }
                }
                Op::ColOut(_, column, cells) => {
                    if on && !is_new(&t.cols, column.id) {
                        set_mark(&mut t.cols, column.id, Mark::Gone(stamp.clone()));
                        t.gone_cols.insert(column.id, GoneCol { column, cells });
                    } else {
                        d.gone_cols.push(column.id);
                    }
                }
            }
        }
        // Moves: the order before and after, gone lines in their place.
        let mut moves: BTreeMap<TableId, [Lines; 2]> = BTreeMap::new();
        for id in &self.moved {
            let (Some(t), Some(now)) = (review.tables.get_mut(id), doc.tables.get(id)) else { continue };
            let was = all_lines(t);
            follow(&mut t.rows, &now.rows);
            follow(&mut t.cols, &now.columns.iter().map(|c| c.id).collect::<Vec<_>>());
            let is = all_lines(t);
            moves.insert(*id, [was, is]);
        }
        // Every line that is gone now, those without a record included.
        dropped.retain(|_, d| !d.gone_rows.is_empty() || !d.gone_cols.is_empty());
        let mut lines = pending(review);
        for (id, d) in &dropped {
            if let Some(t) = review.tables.get(id) {
                let l = lines.entry(*id).or_insert_with(|| all_lines(t));
                l.gone_rows.extend(&d.gone_rows);
                l.gone_cols.extend(&d.gone_cols);
            }
        }
        let step = Step { lines: &lines, dropped: &dropped, moves: &moves };

        // Cells: those set, and with lines gone or moved every kept range.
        let mut keys: BTreeSet<CellKey> = self.cells.keys().copied().collect();
        if shapes {
            keys.extend(review.rest.full_cells.keys().copied());
            keys.extend(kept_cells(review));
            for ((t, ..), c) in &mut review.cells {
                (c.was, c.full) = step.input(*t, &c.was, c.full.as_deref());
            }
        }
        for key in keys {
            let live = doc.tables.get(&key.0).is_some_and(|t| t.row_index(key.1).is_some() && t.col_index(key.2).is_some());
            let now = input(doc, review, key);
            let old = self.cells.get(&key).unwrap_or(&now);
            // What the cell would hold had nobody typed in it.
            let (kept, full) = step.input(key.0, old, review.rest.full_cells.get(&key).map(String::as_str));
            if now == kept || (!live && now == *old) {
                put(&mut review.rest.full_cells, key, full);
                if !live {
                    set_input(doc, review, key, kept);
                }
                continue;
            }
            // A move rewrites ranges in ways of its own; that is no typing.
            let by_move = !moves.is_empty() && matches!((&now, old), (CellInput::Formula(_), CellInput::Formula(_)));
            let (mut now_full, mut then) = (None, now);
            if !live {
                (then, now_full) = step.input(key.0, &then, None);
                set_input(doc, review, key, then);
            }
            put(&mut review.rest.full_cells, key, now_full.take());
            if by_move {
                continue;
            }
            if !on || in_new(review, &fresh, key) {
                review.cells.remove(&key);
                continue;
            }
            let track = review.cells.entry(key).or_insert_with(|| CellTrack { by: stamp.clone(), was: kept, full, shown: shown(key) });
            track.by = stamp.clone();
        }

        let mut ids: BTreeSet<ChartId> = self.charts.keys().copied().collect();
        if shapes {
            ids.extend(review.rest.full_charts.keys());
        }
        for id in ids {
            let Some(now) = doc.charts.get(&id).or_else(|| review.rest.gone_charts.get(&id)).map(|c| c.range) else { continue };
            let old = self.charts.get(&id).map_or(Some(now), |c| c.as_ref().map(|c| c.range));
            let full = review.rest.full_charts.get(&id).copied();
            let kept = old.map(|old| step.range(old, full)).filter(|k| k.0 == now);
            put(&mut review.rest.full_charts, id, kept.and_then(|k| k.1));
        }
        let mut names: BTreeSet<String> = self.names.keys().cloned().collect();
        if shapes {
            names.extend(review.rest.full_names.keys().cloned());
        }
        for name in names {
            let now = doc.names.get(&name);
            let old = self.names.get(&name).map_or(now, |n| n.as_ref());
            let full = review.rest.full_names.get(&name).map(String::as_str);
            let kept = old.map(|old| step.text(TableId(0), old, full)).filter(|k| Some(&k.0) == now);
            put(&mut review.rest.full_names, name, kept.and_then(|k| k.1));
        }
        if self.rules.is_some() || shapes && review.rest.full_rules.is_some() {
            let old = self.rules.as_ref().unwrap_or(&doc.rules);
            let (kept, full) = step.rules(old, review.rest.full_rules.as_deref());
            review.rest.full_rules = full.filter(|_| kept == doc.rules);
        }
        forget(review, &dropped);
        review.rest.placed.retain(|b| doc.block_index(*b).is_some());
        tidy(doc, review);
    }
}

/// The cells kept in rows, columns and tables taken away.
fn kept_cells(review: &Review) -> Vec<CellKey> {
    let mut keys: Vec<CellKey> = Vec::new();
    for (id, t) in &review.tables {
        keys.extend(t.gone_rows.iter().flat_map(|(r, g)| g.cells.iter().map(|(c, _)| (*id, *r, *c))));
        keys.extend(t.gone_cols.iter().flat_map(|(c, g)| g.cells.iter().map(|(r, _)| (*id, *r, *c))));
    }
    for (id, t) in &review.rest.gone_tables {
        keys.extend(t.cells.keys().map(|(r, c)| (*id, *r, *c)));
    }
    keys
}

fn all_lines(t: &super::TableTrack) -> Lines {
    Lines { rows: t.rows.iter().map(|r| r.0).collect(), cols: t.cols.iter().map(|c| c.0).collect(), ..Default::default() }
}

/// An empty list stands for "every line, unchanged".
fn fill<T: Copy>(list: &mut Vec<(T, Mark)>, now: &[T]) {
    if list.is_empty() {
        list.extend(now.iter().map(|id| (*id, Mark::Same)));
    }
}

fn put_in<T: Copy + PartialEq>(list: &mut Vec<(T, Mark)>, id: T, next: Option<T>, mark: Mark) {
    let at = next.and_then(|n| list.iter().position(|x| x.0 == n)).unwrap_or(list.len());
    list.insert(at, (id, mark));
}

fn set_mark<T: Copy + PartialEq>(list: &mut [(T, Mark)], id: T, mark: Mark) {
    if let Some(x) = list.iter_mut().find(|x| x.0 == id) {
        x.1 = mark;
    }
}

/// Put the live lines in the order `now`; gone ones stay behind the line they followed.
fn follow<T: Copy + Ord>(list: &mut Vec<(T, Mark)>, now: &[T]) {
    let mut before: Vec<(T, Mark)> = Vec::new();
    let mut after: BTreeMap<T, Vec<(T, Mark)>> = BTreeMap::new();
    let mut marks: BTreeMap<T, Mark> = BTreeMap::new();
    let mut last = None;
    for (id, m) in std::mem::take(list) {
        if matches!(m, Mark::Gone(_)) {
            last.map_or(&mut before, |l| after.entry(l).or_default()).push((id, m));
        } else {
            last = Some(id);
            marks.insert(id, m);
        }
    }
    *list = before;
    for id in now {
        list.push((*id, marks.remove(id).unwrap_or_default()));
        list.extend(after.remove(id).unwrap_or_default());
    }
}

/// Take the lines in `dropped` out of the records.
fn forget(review: &mut Review, dropped: &LineMap) {
    for (id, d) in dropped.iter() {
        let Some(t) = review.tables.get_mut(id) else { continue };
        t.rows.retain(|r| !d.gone_rows.contains(&r.0));
        t.cols.retain(|c| !d.gone_cols.contains(&c.0));
        t.gone_rows.retain(|r, _| !d.gone_rows.contains(r));
        t.gone_cols.retain(|c, _| !d.gone_cols.contains(c));
        t.gone_rows.values_mut().for_each(|g| g.cells.retain(|c| !d.gone_cols.contains(&c.0)));
        t.gone_cols.values_mut().for_each(|g| g.cells.retain(|r| !d.gone_rows.contains(&r.0)));
        let stays = |k: &CellKey| k.0 != *id || !(d.gone_rows.contains(&k.1) || d.gone_cols.contains(&k.2));
        review.cells.retain(|k, _| stays(k));
        review.rest.full_cells.retain(|k, _| stays(k));
    }
}

/// Rows and columns, some of a table's.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Picked {
    pub rows: Vec<RowId>,
    pub cols: Vec<ColId>,
}

/// Accept the picked lines of `table`: new ones stay, gone ones are forgotten.
pub(super) fn accept_lines(doc: &mut Document, review: &mut Review, table: TableId, p: &Picked) {
    let Some(t) = review.tables.get_mut(&table) else { return };
    let mut d = Lines::default();
    if let Some(h) = &mut t.header {
        let first = t.rows.iter().filter(|r| !matches!(r.1, Mark::Ins(_))).take(*h as usize);
        *h -= first.filter(|r| p.rows.contains(&r.0)).count() as u32;
    }
    for (id, m) in t.rows.iter_mut().filter(|r| p.rows.contains(&r.0)) {
        if matches!(m, Mark::Gone(_)) { d.gone_rows.push(*id) } else { *m = Mark::Same }
    }
    for (id, m) in t.cols.iter_mut().filter(|c| p.cols.contains(&c.0)) {
        if matches!(m, Mark::Gone(_)) { d.gone_cols.push(*id) } else { *m = Mark::Same }
    }
    if d.gone_rows.is_empty() && d.gone_cols.is_empty() {
        return;
    }
    let dropped = LineMap::from([(table, d)]);
    let lines = pending(review);
    drop_for_good(doc, review, &lines, &dropped);
    forget(review, &dropped);
}

/// Put back the picked gone lines of `table`, and every range that held them.
pub(super) fn restore_lines(doc: &mut Document, review: &mut Review, table: TableId, p: &Picked) {
    let (Some(t), Some(track)) = (doc.tables.get_mut(&table), review.tables.get_mut(&table)) else { return };
    let gone = |m: &Mark| matches!(m, Mark::Gone(_));
    let back = LineMap::from([(table, Lines { gone_rows: p.rows.clone(), gone_cols: p.cols.clone(), ..Default::default() })]);
    for id in &p.cols {
        let Some(at) = track.cols.iter().position(|c| c.0 == *id && gone(&c.1)) else { continue };
        let Some(g) = track.gone_cols.remove(id) else { continue };
        track.cols[at].1 = Mark::Same;
        let live = track.cols[..at].iter().filter(|c| !gone(&c.1)).count();
        t.columns.insert(live.min(t.columns.len()), g.column);
        for (row, cell) in g.cells {
            match track.gone_rows.get_mut(&row) {
                Some(r) => r.cells.push((*id, cell)),
                None if t.row_index(row).is_some() => drop(t.cells.insert((row, *id), cell)),
                None => {}
            }
        }
    }
    for id in &p.rows {
        let Some(at) = track.rows.iter().position(|r| r.0 == *id && gone(&r.1)) else { continue };
        let Some(g) = track.gone_rows.remove(id) else { continue };
        track.rows[at].1 = Mark::Same;
        let live = track.rows[..at].iter().filter(|r| !gone(&r.1)).count();
        t.rows.insert(live.min(t.rows.len()), *id);
        t.header_rows += u32::from(g.header);
        for (col, cell) in g.cells {
            match track.gone_cols.get_mut(&col) {
                Some(c) => c.cells.push((*id, cell)),
                None if t.col_index(col).is_some() => drop(t.cells.insert((*id, col), cell)),
                None => {}
            }
        }
    }
    let mut still = pending(review);
    if let Some(t) = review.tables.get(&table) {
        still.entry(table).or_insert_with(|| all_lines(t));
    }
    bring_back(doc, review, &still, &back);
}

/// Put back what the cell held.
pub(super) fn restore_cell(doc: &mut Document, review: &mut Review, key: CellKey) {
    let Some(c) = review.cells.remove(&key) else { return };
    put(&mut review.rest.full_cells, key, c.full);
    set_input(doc, review, key, c.was);
}

/// The table's number of header rows once its rows are answered: with
/// `original`, what it was.
pub(super) fn answer_header(doc: &mut Document, review: &mut Review, table: TableId, original: bool) {
    let Some(track) = review.tables.get_mut(&table).filter(|t| !t.rows_wait()) else { return };
    if let (Some(h), Some(t), true) = (track.header.take(), doc.tables.get_mut(&table), original) {
        t.header_rows = h;
    }
}
