//! Number formats on the session: what a cell shows, and setting a format on a
//! column (the default) or on cells (an override). No egui here.

use ledger_model::{Cell, CellInput, ColId, Command, RowId, TableId};

pub use ledger_calc::show::{display, effective_format, shown, value_text};

use crate::session::Session;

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
                        let cell = Cell { input: old.map(|c| c.input.clone()).unwrap_or(CellInput::Blank), format: new.clone(), roll_clear: old.is_some_and(|c| c.roll_clear) };
                        let cell = (cell.input != CellInput::Blank || cell.format.is_some()).then_some(cell);
                        cmds.push(Command::SetCell { table, row, col, cell });
                    }
                }
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }
}
