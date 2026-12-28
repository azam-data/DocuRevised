//! References through structural edits.
//!
//! References name rows and columns by id, so inserting or renaming needs no
//! rewrite: a reference stays on its data, and a range (the block between its
//! two corners) grows when a row or column is inserted inside it. Two edits
//! rewrite range corners, in the same batch as the edit so one undo restores
//! both:
//! - Delete: a deleted corner moves inward to the nearest row or column of the
//!   range that stays. A single-cell reference to a deleted row or column, and
//!   a range that loses all its lines, become `#REF!` (D4).
//! - Charts follow the same rules for their range corners.
//! - Move: reordering lines inside a range keeps the range on the same block;
//!   a line that the move carries out past the range's end leaves it, and a line
//!   carried in does not join it. A range that moves whole follows its lines.

use crate::rules::Test;
use crate::formula::{map_refs, stored_ref, Ref};
use crate::chart::ChartRange;
use crate::{Cell, CellInput, ColId, Command, Document, RowId, TableId};

/// `SetCell` commands that pull range corners off the `rows` and `cols` about
/// to be deleted from `table`. Apply them before the deletes.
pub fn on_delete(doc: &Document, table: TableId, rows: &[RowId], cols: &[ColId]) -> Vec<Command> {
    rewrite(doc, table, |order, a, b| shrink(order, a, b, rows), |order, a, b| shrink(order, a, b, cols), |r, c| {
        rows.contains(&r) || cols.contains(&c)
    })
}

/// `SetCell` commands that keep ranges on their block when `table`'s rows
/// change from their current order to `new_order`, carrying `moved`.
pub fn on_move_rows(doc: &Document, table: TableId, moved: &[RowId], new_order: &[RowId]) -> Vec<Command> {
    rewrite(doc, table, |order, a, b| reorder(order, new_order, moved, a, b), |_, a, b| (a, b), |_, _| false)
}

/// As [`on_move_rows`], for columns.
pub fn on_move_columns(doc: &Document, table: TableId, moved: &[ColId], new_order: &[ColId]) -> Vec<Command> {
    rewrite(doc, table, |_, a, b| (a, b), |order, a, b| reorder(order, new_order, moved, a, b), |_, _| false)
}

/// Rewrite the corners of every range into `table`, in every formula of the
/// document, one axis at a time (`rows`, `cols` get the current display order
/// and the two corners). Formula cells for which `skip` holds are left alone.
fn rewrite(
    doc: &Document,
    table: TableId,
    rows: impl Fn(&[RowId], RowId, RowId) -> (RowId, RowId),
    cols: impl Fn(&[ColId], ColId, ColId) -> (ColId, ColId),
    skip: impl Fn(RowId, ColId) -> bool,
) -> Vec<Command> {
    let Some(target) = doc.tables.get(&table) else {
        return vec![];
    };
    let col_order: Vec<ColId> = target.columns.iter().map(|c| c.id).collect();
    let mut out = vec![];
    for chart in doc.charts.values().filter(|c| c.range.table == table) {
        let r = chart.range;
        let (top, bottom) = rows(&target.rows, r.top, r.bottom);
        let (left, right) = cols(&col_order, r.left, r.right);
        if (top, bottom, left, right) != (r.top, r.bottom, r.left, r.right) {
            let mut spec = chart.clone();
            spec.range = ChartRange { table, top, bottom, left, right };
            out.push(Command::SetChart { id: chart.id, chart: Some(Box::new(spec)) });
        }
    }
    // Named ranges follow the same rules as ranges written in formulas.
    let moved = |own: TableId, text: &str| {
        map_refs(text, |r| match r.end {
            Some(end) if r.table.unwrap_or(own) == table => {
                let (r0, r1) = rows(&target.rows, r.start.0, end.0);
                let (c0, c1) = cols(&col_order, r.start.1, end.1);
                stored_ref(&Ref { start: (r0, c0), end: Some((r1, c1)), ..*r })
            }
            _ => stored_ref(r),
        })
    };
    for (name, text) in &doc.names {
        let new = moved(table, text);
        if &new != text {
            out.push(Command::SetName { name: name.clone(), target: Some(new) });
        }
    }
    // So do the ranges and limit cells of conditional formatting.
    let mut rules = doc.rules.clone();
    for r in &mut rules {
        r.range = moved(table, &r.range);
        match &mut r.test {
            Test::Negative => {}
            Test::Above(a) | Test::Below(a) => *a = moved(table, a),
            Test::Between(a, b) => (*a, *b) = (moved(table, a), moved(table, b)),
        }
    }
    if rules != doc.rules {
        out.push(Command::SetRules { rules });
    }
    for t in doc.tables.values() {
        for (&(row, col), cell) in &t.cells {
            let CellInput::Formula(f) = &cell.input else {
                continue;
            };
            if t.id == table && skip(row, col) {
                continue;
            }
            let new = moved(t.id, f);
            if &new != f {
                let cell = Cell { input: CellInput::Formula(new), ..cell.clone() };
                out.push(Command::SetCell { table: t.id, row, col, cell: Some(cell) });
            }
        }
    }
    out
}

/// Display positions of corners `a` and `b` in `order`.
fn span<T: PartialEq>(order: &[T], a: &T, b: &T) -> Option<(usize, usize)> {
    Some((order.iter().position(|x| x == a)?, order.iter().position(|x| x == b)?))
}

/// Give the new corners the same sides as the old: `a` stays the low corner
/// if it was (`a_low`).
fn sides<T: Copy>(first: T, last: T, a_low: bool) -> (T, T) {
    if a_low { (first, last) } else { (last, first) }
}

/// New corners of a range along one axis once `gone` is deleted. Unchanged if
/// a corner is already missing or no line of the range stays.
pub(crate) fn shrink<T: Copy + PartialEq>(order: &[T], a: T, b: T, gone: &[T]) -> (T, T) {
    let Some((ia, ib)) = span(order, &a, &b) else {
        return (a, b);
    };
    let kept: Vec<T> = order[ia.min(ib)..=ia.max(ib)].iter().copied().filter(|x| !gone.contains(x)).collect();
    let (Some(&first), Some(&last)) = (kept.first(), kept.last()) else {
        return (a, b);
    };
    let (lo, hi) = sides(first, last, ia <= ib);
    (if gone.contains(&a) { lo } else { a }, if gone.contains(&b) { hi } else { b })
}

/// New corners of a range along one axis when `old` becomes `new`: the range's
/// lines that are still inside its old span of positions.
pub(crate) fn reorder<T: Copy + PartialEq>(old: &[T], new: &[T], moved: &[T], a: T, b: T) -> (T, T) {
    let Some((ia, ib)) = span(old, &a, &b) else {
        return (a, b);
    };
    let (lo, hi) = (ia.min(ib), ia.max(ib));
    let members = &old[lo..=hi];
    if members.iter().all(|x| moved.contains(x)) || new.len() != old.len() {
        return (a, b);
    }
    let kept: Vec<T> = new[lo..=hi].iter().copied().filter(|x| members.contains(x)).collect();
    match (kept.first(), kept.last()) {
        (Some(&first), Some(&last)) => sides(first, last, ia <= ib),
        _ => (a, b),
    }
}
