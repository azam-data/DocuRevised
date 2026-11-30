//! Table editing on the session: insert a table, type into cells, insert and
//! delete rows and columns, header rows, rename, and convert between table
//! kinds. Every change is one undoable command. No egui here.

use chrono::NaiveDate;
use ledger_model::{
    BlockId, BlockKind, Cell, CellInput, ColId, Column, Command, Document, RowId, Table, TableId, TableKind, formula, restructure,
    valid_table_name,
};

use crate::session::{Notice, Session};

/// Largest table the Insert table dialog makes. More rows can be added later.
pub const MAX_NEW_ROWS: usize = 500;
pub const MAX_NEW_COLS: usize = 30;

/// What the Insert table dialog asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct NewTable {
    pub name: String,
    pub kind: TableKind,
    pub rows: usize,
    pub cols: usize,
    pub header_rows: u32,
}

/// What the Table properties dialog changes.
#[derive(Debug, Clone, PartialEq)]
pub struct TableProps {
    pub name: String,
    pub kind: TableKind,
    pub header_rows: u32,
}

/// What a cell holds after the user types `text` into it. Blank text clears the
/// cell (`None`). A presentation table keeps everything as text. A computational
/// table reads `=...` as a formula, `TRUE`/`FALSE`, numbers (commas between
/// digit groups allowed) and ISO dates (`2026-11-30`); anything else is text.
pub fn parse_input(text: &str, kind: TableKind) -> Option<CellInput> {
    if text.trim().is_empty() {
        return None;
    }
    if kind == TableKind::Presentation {
        return Some(CellInput::Text(text.to_string()));
    }
    let t = text.trim();
    if t.starts_with('=') && t.len() > 1 {
        return Some(CellInput::Formula(t.to_string()));
    }
    if t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false") {
        return Some(CellInput::Bool(t.eq_ignore_ascii_case("true")));
    }
    if let Some(n) = parse_number(t) {
        return Some(CellInput::Number(n));
    }
    if let Ok(d) = NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        return Some(CellInput::Date(d));
    }
    Some(CellInput::Text(text.to_string()))
}

/// A plain decimal number, optionally with commas between digits (`12,34,567.5`).
fn parse_number(t: &str) -> Option<f64> {
    let ok_chars = t.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | ',' | 'e' | 'E'));
    if !ok_chars || !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let b = t.as_bytes();
    let commas_ok = b.iter().enumerate().all(|(i, &c)| {
        c != b',' || (i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit())
    });
    if !commas_ok || t.contains(',') && t.split_once('.').is_some_and(|(_, frac)| frac.contains(',')) {
        return None;
    }
    t.replace(',', "").parse::<f64>().ok().filter(|n| n.is_finite())
}

/// The text shown in a cell's editor: what the user typed, as near as it is
/// stored. Formulas show their references as `A1` text (`table` is the cell's).
pub fn edit_text(doc: &Document, table: TableId, input: &CellInput) -> String {
    match input {
        CellInput::Blank => String::new(),
        CellInput::Number(n) => n.to_string(),
        CellInput::Text(s) => s.clone(),
        CellInput::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        CellInput::Date(d) => d.format("%Y-%m-%d").to_string(),
        CellInput::Formula(f) => formula::to_a1(doc, table, f),
    }
}

/// What typed text becomes in a cell of `table`: as [`parse_input`], with a
/// formula's references stored by id.
fn input_for(doc: &Document, table: TableId, kind: TableKind, text: &str) -> Option<CellInput> {
    match parse_input(text, kind)? {
        CellInput::Formula(f) => Some(CellInput::Formula(formula::from_a1(doc, table, &f))),
        other => Some(other),
    }
}

pub use ledger_model::formula::cell_name;

impl Session {
    /// The table that block `id` shows, if it is a table block.
    pub fn table_of_block(&self, id: BlockId) -> Option<TableId> {
        match self.doc.blocks.get(self.doc.block_index(id)?)?.kind {
            BlockKind::Table { table } => Some(table),
            _ => None,
        }
    }

    /// `Table1`, `Table2`, ...: the first name not used yet.
    pub fn suggest_table_name(&self) -> String {
        (1..).map(|n| format!("Table{n}")).find(|n| self.doc.table_by_name(n).is_none()).unwrap()
    }

    /// Why `name` cannot be used for table `id` (None for a new table), or None if it can.
    pub fn table_name_problem(&self, name: &str, id: Option<TableId>) -> Option<String> {
        if !valid_table_name(name) {
            return Some("Use letters, digits and _, starting with a letter.".into());
        }
        match self.doc.table_by_name(name) {
            Some(t) if Some(t.id) != id => Some(format!("A table named \"{}\" already exists.", t.name)),
            _ => None,
        }
    }

    /// Insert a new empty table after block `after` (at the end if None).
    /// Returns the new table block's id.
    pub fn insert_table(&mut self, after: Option<BlockId>, spec: &NewTable) -> Option<BlockId> {
        if let Some(problem) = self.table_name_problem(&spec.name, None) {
            self.notice = Some(Notice::Error(problem));
            return None;
        }
        let (rows, cols) = (spec.rows.clamp(1, MAX_NEW_ROWS), spec.cols.clamp(1, MAX_NEW_COLS));
        let index = match after.and_then(|a| self.doc.block_index(a)) {
            Some(i) => i + 1,
            None => self.doc.blocks.len(),
        };
        let ids = &mut self.doc.ids;
        let table = Table {
            id: ids.table(),
            name: spec.name.clone(),
            kind: spec.kind,
            rows: (0..rows).map(|_| ids.row()).collect(),
            columns: (0..cols).map(|_| Column::new(ids.col())).collect(),
            header_rows: spec.header_rows.min(rows as u32),
            style: Default::default(),
            merges: vec![],
            cells: Default::default(),
        };
        let block = ids.block();
        self.apply(Command::AddTable { index, block, table }).ok()?;
        Some(block)
    }

    /// Store what the user typed into a cell. Returns true if the cell changed.
    pub fn set_cell_text(&mut self, table: TableId, row: RowId, col: ColId, text: &str) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        let old = t.cell(row, col);
        let input = input_for(&self.doc, table, t.kind, text);
        let old_input = old.map(|c| &c.input).filter(|i| **i != CellInput::Blank);
        if old_input == input.as_ref() {
            return false;
        }
        // A cell keeps its own number format when its content changes.
        let format = old.and_then(|c| c.format.clone());
        // Clearing a cell keeps its own format as a blank cell.
        let cell = match input {
            Some(input) => Some(Cell { input, format }),
            None => format.map(|f| Cell { input: CellInput::Blank, format: Some(f) }),
        };
        self.apply(Command::SetCell { table, row, col, cell }).is_ok()
    }

    /// Clear every cell in `rows` × `cols` as one step. Returns true if any changed.
    pub fn clear_cells(&mut self, table: TableId, rows: &[RowId], cols: &[ColId]) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        let cmds: Vec<Command> = rows
            .iter()
            .flat_map(|r| cols.iter().map(move |c| (*r, *c)))
            .filter(|(r, c)| t.cell(*r, *c).is_some())
            .map(|(row, col)| Command::SetCell { table, row, col, cell: None })
            .collect();
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Insert an empty row at display position `at`. Returns its id.
    pub fn insert_row(&mut self, table: TableId, at: usize) -> Option<RowId> {
        let row = self.doc.ids.row();
        self.apply(Command::InsertRow { table, at, row, cells: vec![] }).ok()?;
        Some(row)
    }

    /// Insert an empty column at display position `at`. Returns its id.
    pub fn insert_column(&mut self, table: TableId, at: usize) -> Option<ColId> {
        let column = Column::new(self.doc.ids.col());
        let id = column.id;
        self.apply(Command::InsertColumn { table, at, column, cells: vec![] }).ok()?;
        Some(id)
    }

    /// Delete rows as one step. A table keeps at least one row; header rows that
    /// no longer exist are dropped from the header count.
    pub fn delete_rows(&mut self, table: TableId, rows: &[RowId]) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        if rows.is_empty() || rows.len() >= t.rows.len() {
            self.notice = Some(Notice::Error("A table needs at least one row: delete the table instead.".into()));
            return false;
        }
        let header_gone = rows.iter().filter(|r| t.row_index(**r).is_some_and(|i| i < t.header_rows as usize)).count();
        let mut cmds = restructure::on_delete(&self.doc, table, rows, &[]);
        cmds.extend(rows.iter().map(|&row| Command::DeleteRow { table, row }));
        if header_gone > 0 {
            let header_rows = t.header_rows - header_gone as u32;
            cmds.push(Command::SetTableProps { id: table, kind: t.kind, header_rows });
        }
        self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Delete columns as one step. A table keeps at least one column.
    pub fn delete_columns(&mut self, table: TableId, cols: &[ColId]) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        if cols.is_empty() || cols.len() >= t.columns.len() {
            self.notice = Some(Notice::Error("A table needs at least one column: delete the table instead.".into()));
            return false;
        }
        let mut cmds = restructure::on_delete(&self.doc, table, &[], cols);
        cmds.extend(cols.iter().map(|&col| Command::DeleteColumn { table, col }));
        self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Move the rows at display positions `top..=bottom` one place up or down,
    /// as one step. Header rows move only among header rows, body rows among
    /// body rows. References stay on the moved data.
    pub fn move_rows(&mut self, table: TableId, top: usize, bottom: usize, up: bool) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        let h = t.header_rows as usize;
        let Some(other) = neighbour(top, bottom, t.rows.len(), up).filter(|&n| (n < h) == (top < h) && (bottom < h) == (top < h)) else {
            return false;
        };
        let (row, to) = (t.rows[other], if up { bottom } else { top });
        let mut order = t.rows.clone();
        order.remove(other);
        order.insert(to, row);
        let mut cmds = restructure::on_move_rows(&self.doc, table, &t.rows[top..=bottom], &order);
        cmds.push(Command::MoveRow { table, row, to });
        self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Move the columns at display positions `left..=right` one place left or
    /// right, as one step. References stay on the moved data.
    pub fn move_columns(&mut self, table: TableId, left: usize, right: usize, back: bool) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        let Some(other) = neighbour(left, right, t.columns.len(), back) else {
            return false;
        };
        let (col, to) = (t.columns[other].id, if back { right } else { left });
        let mut order: Vec<ColId> = t.columns.iter().map(|c| c.id).collect();
        let moved = order[left..=right].to_vec();
        order.remove(other);
        order.insert(to, col);
        let mut cmds = restructure::on_move_columns(&self.doc, table, &moved, &order);
        cmds.push(Command::MoveColumn { table, col, to });
        self.apply(Command::Batch(cmds)).is_ok()
    }

    pub fn table_props(&self, table: TableId) -> Option<TableProps> {
        let t = self.doc.tables.get(&table)?;
        Some(TableProps { name: t.name.clone(), kind: t.kind, header_rows: t.header_rows })
    }

    /// Rename, set the header row count and change the kind, as one step.
    /// Computational to presentation keeps every cell's content as text (formulas
    /// keep their text until calculated values exist in P3); presentation to
    /// computational reads each text cell again as if typed (numbers, formulas).
    pub fn set_table_props(&mut self, table: TableId, props: &TableProps) -> bool {
        if let Some(problem) = self.table_name_problem(&props.name, Some(table)) {
            self.notice = Some(Notice::Error(problem));
            return false;
        }
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        let mut cmds = vec![];
        if props.name != t.name {
            cmds.push(Command::RenameTable { id: table, name: props.name.clone() });
        }
        let header_rows = props.header_rows.min(t.rows.len() as u32);
        if props.kind != t.kind || header_rows != t.header_rows {
            cmds.push(Command::SetTableProps { id: table, kind: props.kind, header_rows });
        }
        if props.kind != t.kind {
            for (&(row, col), cell) in &t.cells {
                let input = match props.kind {
                    TableKind::Presentation => Some(CellInput::Text(edit_text(&self.doc, table, &cell.input))),
                    TableKind::Computational => match &cell.input {
                        CellInput::Text(s) => input_for(&self.doc, table, TableKind::Computational, s),
                        other => Some(other.clone()),
                    },
                };
                if input.as_ref() != Some(&cell.input) {
                    let cell = input.map(|input| Cell { input, format: cell.format.clone() });
                    cmds.push(Command::SetCell { table, row, col, cell });
                }
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }
}

/// The line just before `first` (`back`) or just after `last`, if any. Moving
/// a block of lines one place is moving that neighbour to the block's other end.
fn neighbour(first: usize, last: usize, len: usize, back: bool) -> Option<usize> {
    if first > last || last >= len {
        None
    } else if back {
        first.checked_sub(1)
    } else {
        Some(last + 1).filter(|&n| n < len)
    }
}
