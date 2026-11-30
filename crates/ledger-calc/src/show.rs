//! What a cell shows, for the screen and the PDF alike (P4-S1): its value under
//! its number format, and its automatic alignment. Both the editor and
//! `ledger-layout` call these, so screen and print cannot disagree.

use ledger_model::{CellInput, ColId, Document, HAlign, RowId, Table, TableId, TableKind};
use ledger_numfmt::{format_date, format_number, is_date_code, parse_plain_number};

use crate::{Calc, Value};

/// What the cell at (`row`, `col`) of `t` shows: its input under its effective
/// format, or for a formula its computed value (an error shows its code).
pub fn shown(calc: &Calc, t: &Table, row: RowId, col: ColId, input: &CellInput) -> String {
    let format = effective_format(t, row, col);
    match (input, calc.value(t.id, row, col)) {
        (CellInput::Formula(_), Some(v)) => value_text(v, format.as_deref()),
        _ => display(input, format.as_deref()),
    }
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
    match t.cell(row, col) {
        _ if t.row_index(row).is_none() || t.col_index(col).is_none() => "#REF!".into(),
        Some(cell) => shown(calc, t, row, col, &cell.input),
        None => String::new(),
    }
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
        CellInput::Blank => false,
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
