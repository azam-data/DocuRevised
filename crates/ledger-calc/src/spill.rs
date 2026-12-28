//! Where a formula's result may not spill (D8, P11-S4). The engine knows only its
//! own endless sheet, so the cells a table keeps closed are marked as merged
//! cells there: the engine never spills over those, and they still read as blank.

use ironcalc_base::Model;
use ironcalc_base::types::{Cell, MergedCell, Worksheet};
use ledger_model::Table;
use ledger_model::formula::cell_name;

/// Close the cells around `t`, the ones a merged header cell covers and the
/// blank ones of its total row; true if that changed. Called after the table's
/// cells are sent and before the engine calculates.
pub(crate) fn fence(model: &mut Model<'static>, sheet: u32, t: &Table) -> bool {
    let (rows, cols) = (t.rows.len() as i32, t.columns.len() as i32);
    let one = |row, column| MergedCell { row, column, width: 1, height: 1 };
    let mut closed = vec![
        MergedCell { row: 1, column: cols + 1, width: 1, height: rows + 1 },
        MergedCell { row: rows + 1, column: 1, width: cols, height: 1 },
    ];
    for (r, first, last) in t.merged_spans() {
        closed.extend((first + 1..=last).map(|c| one(r as i32 + 1, c as i32 + 1)));
    }
    let Ok(ws) = model.workbook.worksheet_mut(sheet) else { return false };
    if has_total_row(t) {
        // Up to the first formula in the total row that can fill cells itself.
        let own = (1..=cols).find(|c| matches!(ws.cell(rows, *c).as_deref(), Some(Cell::ArrayFormula { .. })));
        closed.extend((1..=own.unwrap_or(cols)).map(|c| one(rows, c)));
    }
    let changed = ws.merged_cells != closed;
    ws.merged_cells = closed;
    changed
}

/// Open every cell again, before cells are sent to other places than before.
pub(crate) fn unfence(model: &mut Model<'static>, sheet: u32) {
    if let Ok(ws) = model.workbook.worksheet_mut(sheet) {
        ws.merged_cells.clear();
    }
}

fn has_total_row(t: &Table) -> bool {
    t.style.total_row && t.rows.len() > t.header_rows as usize
}

/// What stops the result of the formula at (`row`, `col`), 1-based.
pub(crate) fn why_no_room(ws: &Worksheet, t: &Table, row: i32, col: i32) -> String {
    let (rows, cols) = (t.rows.len() as i32, t.columns.len() as i32);
    let full = |r: i32, c: i32| !matches!(ws.cell(r, c).as_deref(), None | Some(Cell::EmptyCell { .. }));
    let name = |r: i32, c: i32| cell_name(r as usize - 1, c as usize - 1);
    let below = match (row + 1..=rows).find(|&r| full(r, col) || (r == rows && has_total_row(t))) {
        Some(r) if r == rows && has_total_row(t) => "the total row is in the way".to_string(),
        Some(r) => format!("{} is in use", name(r, col)),
        None => "the table ends".to_string(),
    };
    let right = match (col + 1..=cols).find(|&c| full(row, c) || ws.merged_cell_containing(row, c).is_some()) {
        Some(c) => format!("{} is in use", name(row, c)),
        None => "the table ends".to_string(),
    };
    format!("the result does not fit in the blank cells here (below, {below}; to the right, {right})")
}
