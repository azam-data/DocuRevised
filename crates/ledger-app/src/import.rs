//! Bringing data in from Excel (P6-S1): paste tab-separated text into a table,
//! and import sheets of an .xlsx workbook as new tables. No egui here.

use ledger_model::{Cell, CellInput, ColId, Column, Command, RowId, TableId, valid_table_name};

use crate::session::{Notice, Session};
use crate::table_edit::{MAX_NEW_COLS, MAX_NEW_ROWS, input_for};

/// Split text copied from Excel (tab between cells, line break between rows).
/// A cell in double quotes may hold tabs, line breaks and `""` for a quote.
/// A single trailing line break is dropped.
pub fn parse_tsv(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = vec![];
    let (mut row, mut cell) = (vec![], String::new());
    let (mut quoted, mut cell_start) = (false, true);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                }
            }
            '"' if cell_start => {
                quoted = true;
                cell_start = false;
            }
            '\t' if !quoted => {
                row.push(std::mem::take(&mut cell));
                cell_start = true;
            }
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                cell_start = true;
            }
            c => {
                cell.push(c);
                cell_start = false;
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// A table name made from a sheet name: other characters become `_`, and a
/// name that does not start with a letter gets `S` in front.
pub fn table_name_from_sheet(sheet: &str) -> String {
    let mut name: String = sheet.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if !name.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        name.insert(0, 'S');
    }
    debug_assert!(valid_table_name(&name));
    name
}

impl Session {
    /// Paste tab-separated `text` with its top-left cell on (`row`, `col`), by
    /// display position. The table grows to fit (up to the size limits); text
    /// that does not fit is cut off and the notice says so. One undo step.
    /// Returns true if anything changed.
    pub fn paste_tsv(&mut self, table: TableId, row: usize, col: usize, text: &str) -> bool {
        let data = parse_tsv(text);
        let width = data.iter().map(Vec::len).max().unwrap_or(0);
        if data.is_empty() || width == 0 {
            return false;
        }
        let Some(t) = self.doc.tables.get(&table) else { return false };
        let (n_rows, n_cols) = (t.rows.len(), t.columns.len());
        let want = (row + data.len(), col + width);
        let (rows_to, cols_to) = (want.0.min(MAX_NEW_ROWS.max(n_rows)), want.1.min(MAX_NEW_COLS.max(n_cols)));
        let mut cmds = vec![];
        let (mut rows, mut cols): (Vec<RowId>, Vec<ColId>) = (t.rows.clone(), t.columns.iter().map(|c| c.id).collect());
        let kind = t.kind;
        for at in n_cols..cols_to {
            let column = Column::new(self.doc.ids.col());
            cols.push(column.id);
            cmds.push(Command::InsertColumn { table, at, column, cells: vec![] });
        }
        for at in n_rows..rows_to {
            let id = self.doc.ids.row();
            rows.push(id);
            cmds.push(Command::InsertRow { table, at, row: id, cells: vec![] });
        }
        for (dr, line) in data.iter().enumerate() {
            for (dc, text) in line.iter().enumerate() {
                let (r, c) = (row + dr, col + dc);
                if r >= rows_to || c >= cols_to {
                    continue;
                }
                let (rid, cid) = (rows[r], cols[c]);
                let old = self.doc.tables[&table].cell(rid, cid).cloned();
                let format = old.as_ref().and_then(|c| c.format.clone());
                let cell = match input_for(&self.doc, table, kind, text) {
                    Some(input) => Some(Cell { format, ..Cell::new(input) }),
                    None => format.map(|f| Cell { format: Some(f), ..Cell::new(CellInput::Blank) }),
                };
                if cell != old {
                    cmds.push(Command::SetCell { table, row: rid, col: cid, cell });
                }
            }
        }
        let cut = want.0 > rows_to || want.1 > cols_to;
        let changed = !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok();
        if cut {
            self.notice = Some(Notice::Info("The pasted data was larger than the table limit; the rest was left out.".into()));
        }
        changed
    }
}
