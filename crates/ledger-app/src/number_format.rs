//! Number formats on the session: what a cell shows, and setting a format on a
//! column (the default) or on cells (an override). No egui here.

use ledger_model::{Cell, CellInput, ColId, Command, RowId, Table, TableId};
use ledger_numfmt::{format_date, format_number, is_date_code};

use crate::session::Session;

/// What a cell shows. Blank shows nothing (never "0" or "-"). `format` is the
/// effective format code, if any. Formulas show their text until P3.
pub fn display(input: &CellInput, format: Option<&str>) -> String {
    match input {
        CellInput::Blank => String::new(),
        CellInput::Number(n) => format_number(*n, format.unwrap_or("General")),
        CellInput::Date(d) => format_date(*d, format.filter(|f| is_date_code(f)).unwrap_or("dd-mmm-yyyy")),
        CellInput::Text(s) => s.clone(),
        CellInput::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        CellInput::Formula(f) => f.clone(),
    }
}

/// The format a cell uses: its own, else its column's.
pub fn effective_format(t: &Table, row: RowId, col: ColId) -> Option<String> {
    t.cell(row, col)
        .and_then(|c| c.format.clone())
        .or_else(|| t.columns.iter().find(|c| c.id == col).and_then(|c| c.format.clone()))
}

/// Where a format applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatScope {
    /// The column default, for every cell without its own format.
    Columns,
    /// An override on the selected cells.
    Cells,
}

impl Session {
    /// Set (or with `None` clear) a format. One undoable step. A bad code is refused.
    /// Returns true if anything changed.
    pub fn set_number_format(
        &mut self,
        table: TableId,
        rows: &[RowId],
        cols: &[ColId],
        scope: FormatScope,
        code: Option<&str>,
    ) -> bool {
        let code = code.map(str::trim).filter(|c| !c.is_empty());
        if code.is_some_and(|c| ledger_numfmt::validate(c).is_err()) {
            return false;
        }
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        let new = code.map(String::from);
        let mut cmds = Vec::new();
        match scope {
            FormatScope::Columns => {
                for c in t.columns.iter().filter(|c| cols.contains(&c.id) && c.format != new) {
                    cmds.push(Command::SetColumn { table, column: ledger_model::Column { format: new.clone(), ..c.clone() } });
                }
            }
            FormatScope::Cells => {
                for &row in rows {
                    for &col in cols {
                        let old = t.cell(row, col);
                        if old.map(|c| &c.format) == Some(&new) || (old.is_none() && new.is_none()) {
                            continue;
                        }
                        // A blank cell keeps its format as a blank cell with that format.
                        let cell = Cell { input: old.map(|c| c.input.clone()).unwrap_or(CellInput::Blank), format: new.clone() };
                        let cell = (cell.input != CellInput::Blank || cell.format.is_some()).then_some(cell);
                        cmds.push(Command::SetCell { table, row, col, cell });
                    }
                }
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }
}
