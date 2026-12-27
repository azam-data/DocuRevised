//! What a cell shows, for the screen and the PDF alike (P4-S1): its value under
//! its number format, and its automatic alignment. Both the editor and
//! `ledger-layout` call these, so screen and print cannot disagree.

use ledger_model::{CellInput, ColId, Document, HAlign, RowId, Table, TableId, TableKind};
use ledger_numfmt::{format_date, format_number, is_date_code, parse_plain_number};

use crate::{Calc, Value};

/// What the cell at (`row`, `col`) of `t` shows: its input under its effective
/// format, or for a formula and for a blank cell a formula fills (D8) the computed
/// value (an error shows its code).
pub fn shown(calc: &Calc, t: &Table, row: RowId, col: ColId, input: &CellInput) -> String {
    let format = shown_format(calc, t, row, col);
    let factor = unit_factor(calc, t, row, format.as_deref());
    match (input, computed(calc, t, row, col, input)) {
        (_, Some(Value::Number(n))) if factor != 1.0 => value_text(&Value::Number(n / factor), format.as_deref()),
        (_, Some(v)) => value_text(v, format.as_deref()),
        (CellInput::Number(n), _) if factor != 1.0 => display(&CellInput::Number(n / factor), format.as_deref()),
        _ => display(input, format.as_deref()),
    }
}

/// What the cell shows, also when the table holds nothing there.
pub fn cell_shown(calc: &Calc, t: &Table, row: RowId, col: ColId) -> String {
    shown(calc, t, row, col, input_of(t, row, col))
}

/// The cell's input; blank when the table holds nothing there.
pub fn input_of(t: &Table, row: RowId, col: ColId) -> &CellInput {
    t.cell(row, col).map_or(&CellInput::Blank, |c| &c.input)
}

/// The calculated value a cell shows: a formula's, or one that fills a blank cell.
pub fn computed<'a>(calc: &'a Calc, t: &Table, row: RowId, col: ColId, input: &CellInput) -> Option<&'a Value> {
    matches!(input, CellInput::Formula(_) | CellInput::Blank).then(|| calc.value(t.id, row, col)).flatten()
}

/// The cell's effective format; a cell filled by a formula that has none uses
/// the formula cell's.
pub fn shown_format(calc: &Calc, t: &Table, row: RowId, col: ColId) -> Option<String> {
    effective_format(t, row, col).or_else(|| {
        let from = calc.filled_from(t.id, row, col)?;
        effective_format(t, from.row, from.col)
    })
}

/// What a body cell's numbers are divided by for the table's display unit
/// (P9-S8). Header rows, percentages and dates are never scaled.
pub fn unit_factor(calc: &Calc, t: &Table, row: RowId, format: Option<&str>) -> f64 {
    let unit = t.style.unit_in(calc.doc_unit());
    let body = t.row_index(row).is_some_and(|r| r >= t.header_rows as usize);
    if !body || format.is_some_and(|f| f.contains('%') || is_date_code(f)) {
        return 1.0;
    }
    unit.factor()
}

/// The number a cell shows, after its display unit and its format's fixed
/// decimal places: what a reader adds up (footing check, P9-S8).
pub fn shown_number(calc: &Calc, t: &Table, row: RowId, col: ColId) -> Option<f64> {
    let input = input_of(t, row, col);
    let n = match (input, computed(calc, t, row, col, input)) {
        (_, Some(Value::Number(n))) => *n,
        (CellInput::Number(n), _) => *n,
        _ => return None,
    };
    let format = shown_format(calc, t, row, col);
    let n = n / unit_factor(calc, t, row, format.as_deref());
    Some(match format.as_deref().and_then(ledger_numfmt::fixed_places) {
        Some(p) => round_half_away(n, p),
        None => crate::snap15(n),
    })
}

fn round_half_away(n: f64, places: i32) -> f64 {
    let m = 10f64.powi(places);
    let x = crate::snap15(n * m);
    x.signum() * (x.abs() + 0.5).floor() / m
}

/// How a cell is flagged (P9-S8): red for an error value, a check cell that is
/// not zero or a total that does not foot; green for a check cell at zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    None,
    Red,
    Green,
}

pub fn flag(calc: &Calc, t: &Table, row: RowId, col: ColId) -> Flag {
    if is_error(calc, t.id, row, col) {
        return Flag::Red;
    }
    if let Some(ok) = check_ok(calc, t, row, col) {
        return if ok { Flag::Green } else { Flag::Red };
    }
    if footing(calc, t, row, col).is_some() {
        return Flag::Red;
    }
    Flag::None
}

/// For a check cell: whether it shows zero. A blank or text check fails.
pub fn check_ok(calc: &Calc, t: &Table, row: RowId, col: ColId) -> Option<bool> {
    t.cell(row, col).filter(|c| c.check)?;
    Some(shown_number(calc, t, row, col).is_some_and(|n| n == 0.0))
}

/// For a total of a table with the footing check on: `(sum of the shown
/// numbers above, shown total)` when they differ.
pub fn footing(calc: &Calc, t: &Table, row: RowId, col: ColId) -> Option<(f64, f64)> {
    let header = t.header_rows as usize;
    let last = t.rows.len().checked_sub(1)?;
    if !(t.style.footing && t.style.total_row) || last <= header || t.rows[last] != row {
        return None;
    }
    let total = shown_number(calc, t, row, col)?;
    let sum: f64 = t.rows[header..last].iter().filter_map(|&r| shown_number(calc, t, r, col)).sum();
    let format = effective_format(t, row, col);
    let sum = match format.as_deref().and_then(ledger_numfmt::fixed_places) {
        Some(p) => round_half_away(sum, p),
        None => crate::snap15(sum),
    };
    ((sum - total).abs() > 1e-9 * total.abs().max(1.0)).then_some((sum, total))
}

/// A computed value under a format code.
pub fn value_text(v: &Value, format: Option<&str>) -> String {
    match v {
        Value::Number(n) => format_number(*n, format.unwrap_or("General")),
        Value::Text(s) => s.clone(),
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        Value::Error(e) => e.kind.code().into(),
    }
}

/// What a typed input shows. Blank shows nothing (never "0" or "-"). `format`
/// is the effective format code, if any. A formula with no value (it is not in
/// a computational table) shows nothing.
pub fn display(input: &CellInput, format: Option<&str>) -> String {
    match input {
        CellInput::Blank => String::new(),
        CellInput::Number(n) => format_number(*n, format.unwrap_or("General")),
        CellInput::Date(d) => format_date(*d, format.filter(|f| is_date_code(f)).unwrap_or("dd-mmm-yyyy")),
        CellInput::Text(s) => s.clone(),
        CellInput::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        CellInput::Formula(_) => String::new(),
    }
}

/// The format a cell uses: its own, else its column's.
pub fn effective_format(t: &Table, row: RowId, col: ColId) -> Option<String> {
    t.cell(row, col)
        .and_then(|c| c.format.clone())
        .or_else(|| t.columns.iter().find(|c| c.id == col).and_then(|c| c.format.clone()))
}

/// What an inline field shows. A cell or table that no longer exists shows `#REF!`.
pub fn field_text(doc: &Document, calc: &Calc, table: TableId, row: RowId, col: ColId) -> String {
    let Some(t) = doc.tables.get(&table) else {
        return "#REF!".into();
    };
    if t.row_index(row).is_none() || t.col_index(col).is_none() {
        return "#REF!".into();
    }
    cell_shown(calc, t, row, col)
}

/// Alignment of the cell at display position (`r`, `c`). Automatic: header rows
/// and merged cells centred, numbers right (in presentation tables, text that
/// reads as a number too), everything else left. A column's own alignment wins
/// except for merged cells. A formula with a text result goes left.
pub fn cell_align(calc: &Calc, t: &Table, r: usize, c: usize, input: &CellInput, merged: bool) -> HAlign {
    let col = &t.columns[c];
    let numeric = match input {
        CellInput::Number(_) | CellInput::Date(_) | CellInput::Bool(_) => true,
        CellInput::Formula(_) => !matches!(calc.value(t.id, t.rows[r], col.id), Some(Value::Text(_)) | None),
        CellInput::Text(s) => t.kind == TableKind::Presentation && parse_plain_number(s.trim()).is_some(),
        CellInput::Blank => matches!(calc.value(t.id, t.rows[r], col.id), Some(v) if !matches!(v, Value::Text(_))),
    };
    if merged {
        return HAlign::Center;
    }
    let auto = if r < t.header_rows as usize {
        HAlign::Center
    } else if numeric {
        HAlign::Right
    } else {
        HAlign::Left
    };
    col.align.unwrap_or(auto)
}

/// Whether the cell's computed value is an error (shown in red).
pub fn is_error(calc: &Calc, table: TableId, row: RowId, col: ColId) -> bool {
    matches!(calc.value(table, row, col), Some(Value::Error(_)))
}
