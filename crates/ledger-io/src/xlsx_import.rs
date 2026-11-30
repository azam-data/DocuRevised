//! Read sheets from an .xlsx workbook (P6-S1). Values only: numbers stay
//! numbers, dates stay dates, formulas are read as their last calculated value.

use std::path::Path;

use calamine::{Data, Reader, open_workbook_auto};
use ledger_model::CellInput;

/// One sheet's used range, top-left cell first. Blank cells are `CellInput::Blank`.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetData {
    pub name: String,
    pub rows: Vec<Vec<CellInput>>,
}

/// Largest sheet imported, in rows and columns (the table dialog's limits).
pub const MAX_ROWS: usize = 5000;
pub const MAX_COLS: usize = 100;

/// Read every sheet of the workbook. Sheets with no cells are left out.
pub fn read_xlsx(path: &Path) -> Result<Vec<SheetData>, String> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("Cannot read the workbook: {e}"))?;
    let mut out = Vec::new();
    for name in wb.sheet_names() {
        let range = wb.worksheet_range(&name).map_err(|e| format!("Cannot read sheet \"{name}\": {e}"))?;
        if range.is_empty() {
            continue;
        }
        let rows = range
            .rows()
            .take(MAX_ROWS)
            .map(|r| r.iter().take(MAX_COLS).map(cell_input).collect())
            .collect();
        out.push(SheetData { name, rows });
    }
    Ok(out)
}

fn cell_input(d: &Data) -> CellInput {
    match d {
        Data::Empty => CellInput::Blank,
        Data::Float(f) => CellInput::Number(*f),
        Data::Int(i) => CellInput::Number(*i as f64),
        Data::Bool(b) => CellInput::Bool(*b),
        Data::String(s) if s.trim().is_empty() => CellInput::Blank,
        Data::String(s) => CellInput::Text(s.clone()),
        Data::DateTime(dt) => match dt.as_datetime() {
            Some(n) => CellInput::Date(n.date()),
            None => CellInput::Number(dt.as_f64()),
        },
        Data::DateTimeIso(s) | Data::DurationIso(s) => CellInput::Text(s.clone()),
        Data::Error(e) => CellInput::Text(format!("{e:?}")),
    }
}
