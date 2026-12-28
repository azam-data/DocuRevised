//! What row and column changes do to the ranges that formulas, charts, names and
//! rules hold: every range is kept as a pair, as the user wrote it (full) and as
//! it is while lines are gone (now).

use std::collections::BTreeMap;

use crate::formula::{Ref, map_refs, stored_ref};
use crate::restructure::{reorder, shrink};
use crate::{CellInput, ChartRange, ColId, RowId, Rule, TableId, Test};

/// Rows and columns of one table that go, and the order they were in.
#[derive(Debug, Clone, Default)]
pub(super) struct Lines {
    pub(super) rows: Vec<RowId>,
    pub(super) gone_rows: Vec<RowId>,
    pub(super) cols: Vec<ColId>,
    pub(super) gone_cols: Vec<ColId>,
}

pub(super) type LineMap = BTreeMap<TableId, Lines>;

pub(super) fn map_ranges(own: TableId, text: &str, f: &dyn Fn(ChartRange) -> ChartRange) -> String {
    map_refs(text, |r| match r.end {
        Some(end) => {
            let table = r.table.unwrap_or(own);
            let n = f(ChartRange { table, top: r.start.0, bottom: end.0, left: r.start.1, right: end.1 });
            stored_ref(&Ref { start: (n.top, n.left), end: Some((n.bottom, n.right)), ..*r })
        }
        None => stored_ref(r),
    })
}

pub(super) fn rule_texts(rules: &mut [Rule]) -> Vec<&mut String> {
    let mut out = Vec::new();
    for r in rules {
        out.push(&mut r.range);
        match &mut r.test {
            Test::Negative => {}
            Test::Above(a) | Test::Below(a) => out.push(a),
            Test::Between(a, b) => out.extend([a, b]),
        }
    }
    out
}

pub(super) fn shrink_range(lines: &LineMap, r: ChartRange) -> ChartRange {
    let Some(l) = lines.get(&r.table) else { return r };
    let (top, bottom) = shrink(&l.rows, r.top, r.bottom, &l.gone_rows);
    let (left, right) = shrink(&l.cols, r.left, r.right, &l.gone_cols);
    ChartRange { table: r.table, top, bottom, left, right }
}

/// Walk from the line `from` to `to`, and stop early at a line for which `stop` holds.
pub(super) fn walk<T: Copy + PartialEq>(order: &[T], from: T, to: T, stop: &dyn Fn(T) -> bool) -> T {
    let at = |x: T| order.iter().position(|y| *y == x);
    let (Some(a), Some(b)) = (at(from), at(to)) else { return to };
    let found = if a <= b { order[a..=b].iter().find(|x| stop(**x)) } else { order[b..=a].iter().rev().find(|x| stop(**x)) };
    found.copied().unwrap_or(to)
}

/// The corners of a range on one axis as the user wrote them (`full`) and as
/// they are with lines gone (`now`).
pub(super) type Corners<T> = [(T, T); 2];

/// New full corners once `dropped` lines are gone for good: a corner on such a
/// line moves in to the next pending line, or to where the range is now.
/// Lines put in beside the range since do not join it.
pub(super) fn settle<T: Copy + PartialEq>(order: &[T], gone: &[T], dropped: &[T], c: Corners<T>) -> [T; 2] {
    let ([a, b], live) = ([c[0].0, c[1].0], !gone.contains(&c[0].1) && !gone.contains(&c[1].1));
    if !live {
        // The range is empty now; it can come back only with a line that waits.
        let at = |x: T| order.iter().position(|y| *y == x).unwrap_or(0);
        let waits = order[at(a).min(at(b))..].iter().take(at(a).abs_diff(at(b)) + 1).any(|x| gone.contains(x) && !dropped.contains(x));
        let (a, b) = if waits { shrink(order, a, b, dropped) } else { (c[0].1, c[1].1) };
        return [a, b];
    }
    c.map(|(full, now)| if dropped.contains(&full) { walk(order, full, now, &|x| gone.contains(&x) && !dropped.contains(&x)) } else { full })
}

/// New corners in force once the lines `back` have come back; `gone` are those still gone.
pub(super) fn widen<T: Copy + PartialEq>(order: &[T], gone: &[T], back: &[T], c: Corners<T>) -> [T; 2] {
    let was_gone = |x: &T| gone.contains(x) || back.contains(x);
    if was_gone(&c[0].1) || was_gone(&c[1].1) {
        let (a, b) = shrink(order, c[0].0, c[1].0, gone);
        return [a, b];
    }
    c.map(|(full, now)| if gone.contains(&full) { walk(order, full, now, &|x| back.contains(&x)) } else { full })
}

/// For every range of a formula, pair the full one with the one in force.
pub(super) fn on_pairs(own: TableId, full: &str, now: &str, f: &dyn Fn(ChartRange, ChartRange) -> ChartRange) -> String {
    let seen = std::cell::RefCell::new(Vec::new());
    map_ranges(own, now, &|r| {
        seen.borrow_mut().push(r);
        r
    });
    let next = std::cell::Cell::new(0);
    map_ranges(own, full, &|r| {
        let i = next.replace(next.get() + 1);
        match seen.borrow().get(i) {
            Some(n) if n.table == r.table => f(r, *n),
            _ => r,
        }
    })
}

pub(super) type AxisFn<'a> = (&'a dyn Fn(&Lines, Corners<RowId>) -> [RowId; 2], &'a dyn Fn(&Lines, Corners<ColId>) -> [ColId; 2]);

pub(super) fn on_axes(lines: &LineMap, full: ChartRange, now: ChartRange, (rows, cols): AxisFn) -> ChartRange {
    let Some(l) = lines.get(&full.table) else { return full };
    let [top, bottom] = rows(l, [(full.top, now.top), (full.bottom, now.bottom)]);
    let [left, right] = cols(l, [(full.left, now.left), (full.right, now.right)]);
    ChartRange { table: full.table, top, bottom, left, right }
}

/// What an edit does to every range, wherever it is written: in the document,
/// in lines and tables taken away, and in what changed cells held.
pub(super) struct Step<'a> {
    /// Every line that is gone after the edit, in the order before it.
    pub(super) lines: &'a LineMap,
    /// Those of them that go without a record.
    pub(super) dropped: &'a LineMap,
    pub(super) moves: &'a BTreeMap<TableId, [Lines; 2]>,
}

impl Step<'_> {
    pub(super) fn range(&self, now: ChartRange, full: Option<ChartRange>) -> (ChartRange, Option<ChartRange>) {
        let new = shrink_range(self.lines, now);
        let full = self.settled(full.unwrap_or(now), new);
        let (new, full) = (move_range(self.moves, new), move_range(self.moves, full));
        (new, (new != full).then_some(full))
    }

    pub(super) fn settled(&self, full: ChartRange, now: ChartRange) -> ChartRange {
        let none = Lines::default();
        let d = self.dropped.get(&full.table).unwrap_or(&none);
        on_axes(self.lines, full, now, (&|l, c| settle(&l.rows, &l.gone_rows, &d.gone_rows, c), &|l, c| settle(&l.cols, &l.gone_cols, &d.gone_cols, c)))
    }

    pub(super) fn text(&self, own: TableId, now: &str, full: Option<&str>) -> (String, Option<String>) {
        let new = map_ranges(own, now, &|r| shrink_range(self.lines, r));
        let full = on_pairs(own, full.unwrap_or(now), &new, &|f, n| self.settled(f, n));
        let moved = |t: &str| map_ranges(own, t, &|r| move_range(self.moves, r));
        let (new, full) = (moved(&new), moved(&full));
        let kept = (new != full).then_some(full);
        (new, kept)
    }

    pub(super) fn input(&self, own: TableId, now: &CellInput, full: Option<&str>) -> (CellInput, Option<String>) {
        match now {
            CellInput::Formula(f) => {
                let (now, full) = self.text(own, f, full);
                (CellInput::Formula(now), full)
            }
            i => (i.clone(), None),
        }
    }

    pub(super) fn rules(&self, now: &[Rule], full: Option<&[Rule]>) -> (Vec<Rule>, Option<Vec<Rule>>) {
        let (mut new, mut kept) = (now.to_vec(), full.filter(|f| f.len() == now.len()).unwrap_or(now).to_vec());
        for (n, f) in rule_texts(&mut new).into_iter().zip(rule_texts(&mut kept)) {
            let (a, b) = self.text(TableId(0), n, Some(f));
            *f = b.unwrap_or_else(|| a.clone());
            *n = a;
        }
        let full = (new != kept).then_some(kept);
        (new, full)
    }
}

pub(super) fn move_range(moves: &BTreeMap<TableId, [Lines; 2]>, r: ChartRange) -> ChartRange {
    let Some([was, is]) = moves.get(&r.table) else { return r };
    let (top, bottom) = reorder(&was.rows, &is.rows, &[], r.top, r.bottom);
    let (left, right) = reorder(&was.cols, &is.cols, &[], r.left, r.right);
    ChartRange { table: r.table, top, bottom, left, right }
}
