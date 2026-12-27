//! Spreadsheet editing (P11-S6): fill down and right, copy and paste of cells
//! with relative formulas, sorting rows, and named ranges. Each is one undo step.

use std::cmp::Ordering;

use ledger_calc::{Value, show};
use ledger_model::formula::{body_rows, from_a1, shift, valid_range_name};
use ledger_model::{Cell, CellInput, ColId, Command, RowId, TableId, TableKind, restructure};

use super::{Notice, Session};

/// Cells copied from a table, kept so a paste can move their formulas with them.
#[derive(Debug, Clone, PartialEq)]
pub struct CellClip {
    /// What went to the system clipboard: a paste of this exact text is a paste of these cells.
    pub text: String,
    table: TableId,
    /// Display position of the top-left cell when copied.
    at: (usize, usize),
    cells: Vec<Vec<Option<Cell>>>,
    /// Cut, not copied: formulas keep pointing where they did.
    cut: bool,
}

impl Session {
    /// The cells of `rows` × `cols` as a clip and their shown text, tab separated.
    pub fn copy_cells(&self, table: TableId, rows: &[RowId], cols: &[ColId], cut: bool) -> Option<CellClip> {
        let t = self.doc.tables.get(&table)?;
        let at = (t.row_index(*rows.first()?)?, t.col_index(*cols.first()?)?);
        let text = rows
            .iter()
            .map(|&r| cols.iter().map(|&c| show::cell_shown(self.calc(), t, r, c)).collect::<Vec<_>>().join("\t"))
            .collect::<Vec<_>>()
            .join("\n");
        let cells = rows.iter().map(|&r| cols.iter().map(|&c| t.cell(r, c).cloned()).collect()).collect();
        Some(CellClip { text, table, at, cells, cut })
    }

    /// The content of a copied or filled cell, its formula moved by `by`, in
    /// the form `table` holds.
    fn moved(&self, from: TableId, to: TableId, cell: &Cell, by: (isize, isize)) -> Cell {
        let mut cell = cell.clone();
        if let CellInput::Formula(f) = &cell.input {
            // References into the formula's own table must name it when it moves tables.
            let text = if from == to {
                shift(&self.doc, from, f, by.0, by.1)
            } else {
                let shifted = shift(&self.doc, from, f, by.0, by.1);
                from_a1(&self.doc, to, &qualified(&self.doc, from, &shifted))
            };
            cell.input = CellInput::Formula(text);
        }
        cell
    }

    /// Paste `clip` with its top-left cell at display position (`row`, `col`).
    /// What would fall outside the table is left out.
    pub fn paste_cells(&mut self, table: TableId, row: usize, col: usize, clip: &CellClip) -> bool {
        let Some(t) = self.doc.tables.get(&table) else { return false };
        let by = if clip.cut { (0, 0) } else { (row as isize - clip.at.0 as isize, col as isize - clip.at.1 as isize) };
        let computational = t.kind == TableKind::Computational;
        let mut cmds = vec![];
        for (dr, line) in clip.cells.iter().enumerate() {
            for (dc, cell) in line.iter().enumerate() {
                let (Some(&r), Some(column)) = (t.rows.get(row + dr), t.columns.get(col + dc)) else { continue };
                let new = cell.as_ref().map(|c| {
                    let mut new = self.moved(clip.table, table, c, by);
                    // A presentation table holds text only: what was shown.
                    if !computational {
                        let shown = clip.text.lines().nth(dr).and_then(|l| l.split('\t').nth(dc)).unwrap_or_default();
                        new.input = CellInput::Text(shown.into());
                    }
                    new
                });
                if t.cell(r, column.id) != new.as_ref() {
                    cmds.push(Command::SetCell { table, row: r, col: column.id, cell: new });
                }
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Fill the selection from its first row (`down`) or first column. A single
    /// row or column is filled from the one above or to the left of it.
    pub fn fill(&mut self, table: TableId, rows: &[RowId], cols: &[ColId], down: bool) -> bool {
        let Some(t) = self.doc.tables.get(&table) else { return false };
        let rows: Vec<usize> = rows.iter().filter_map(|&r| t.row_index(r)).collect();
        let cols: Vec<usize> = cols.iter().filter_map(|&c| t.col_index(c)).collect();
        let (along, across) = if down { (&rows, &cols) } else { (&cols, &rows) };
        let Some(&first) = along.first() else { return false };
        let (source, targets) = match along.len() {
            1 => (first.checked_sub(1), &along[..]),
            _ => (Some(first), &along[1..]),
        };
        let Some(source) = source else { return false };
        let mut cmds = vec![];
        for &target in targets {
            for &other in across.iter() {
                let (from, to) = if down { ((source, other), (target, other)) } else { ((other, source), (other, target)) };
                let by = (to.0 as isize - from.0 as isize, to.1 as isize - from.1 as isize);
                let new = t.cell_at(from.0, from.1).map(|c| self.moved(table, table, c, by));
                let (r, c) = (t.rows[to.0], t.columns[to.1].id);
                if t.cell(r, c) != new.as_ref() {
                    cmds.push(Command::SetCell { table, row: r, col: c, cell: new });
                }
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Sort the body rows by the values in `col`: numbers and dates, then text,
    /// then TRUE and FALSE; blanks stay last either way. Header rows and the
    /// total row stay where they are.
    pub fn sort_rows(&mut self, table: TableId, col: ColId, ascending: bool) -> bool {
        let Some(t) = self.doc.tables.get(&table) else { return false };
        let body = body_rows(t);
        let key = |row: RowId| -> Option<Key> {
            let input = show::input_of(t, row, col);
            if let Some(v) = show::computed(self.calc(), t, row, col, input) {
                return match v {
                    Value::Number(n) => Some(Key::Number(*n)),
                    Value::Text(s) => Some(Key::Text(s.to_lowercase())),
                    Value::Bool(b) => Some(Key::Bool(*b)),
                    Value::Error(_) => None,
                };
            }
            match input {
                CellInput::Number(n) => Some(Key::Number(*n)),
                CellInput::Date(d) => Some(Key::Number(ledger_calc::serial(*d))),
                CellInput::Bool(b) => Some(Key::Bool(*b)),
                CellInput::Text(s) => Some(match ledger_numfmt::parse_plain_number(s.trim()) {
                    Some(n) => Key::Number(n),
                    None => Key::Text(s.to_lowercase()),
                }),
                _ => None,
            }
        };
        let mut sorted: Vec<(Option<Key>, RowId)> = t.rows[body.clone()].iter().map(|&r| (key(r), r)).collect();
        sorted.sort_by(|a, b| match (&a.0, &b.0) {
            (Some(x), Some(y)) if ascending => x.order(y),
            (Some(x), Some(y)) => y.order(x),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        });
        let mut order = t.rows.clone();
        order.splice(body.clone(), sorted.into_iter().map(|(_, r)| r));
        if order == t.rows {
            return false;
        }
        // No row is "moved": ranges stay on their block of positions.
        let mut cmds = restructure::on_move_rows(&self.doc, table, &[], &order);
        let mut now = t.rows.clone();
        for (to, row) in order.iter().enumerate() {
            if now[to] != *row {
                let from = now.iter().position(|r| r == row).expect("a row of the table");
                let row = now.remove(from);
                now.insert(to, row);
                cmds.push(Command::MoveRow { table, row, to });
            }
        }
        self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Name the block of cells `rows` × `cols` of `table`.
    pub fn define_name(&mut self, name: &str, table: TableId, rows: &[RowId], cols: &[ColId]) -> bool {
        let name = name.trim();
        if !valid_range_name(&self.doc, name) || self.doc.names.keys().any(|n| n.eq_ignore_ascii_case(name)) {
            self.notice = Some(Notice::Error(format!(
                "\"{name}\" cannot be used: a name starts with a letter, holds letters, digits, _ or ., is not a cell such as B2, and is used once."
            )));
            return false;
        }
        let (Some(t), Some(&r0), Some(&r1), Some(&c0), Some(&c1)) =
            (self.doc.tables.get(&table), rows.first(), rows.last(), cols.first(), cols.last())
        else {
            return false;
        };
        if t.kind != TableKind::Computational {
            return false;
        }
        let r = ledger_model::formula::Ref {
            table: Some(table),
            start: (r0, c0),
            end: ((r0, c0) != (r1, c1)).then_some((r1, c1)),
            abs: 0b1111,
        };
        let target = Some(ledger_model::formula::stored_ref(&r));
        self.apply(Command::SetName { name: name.into(), target }).is_ok()
    }

    pub fn remove_name(&mut self, name: &str) -> bool {
        self.doc.names.contains_key(name) && self.apply(Command::SetName { name: name.into(), target: None }).is_ok()
    }

    /// What a name stands for, as typed (`Rates!$B$2:$B$5`).
    pub fn name_text(&self, name: &str) -> Option<String> {
        let stored = self.doc.names.get(name)?;
        // No table has id 0, so every reference is written with its sheet.
        Some(ledger_model::formula::to_a1(&self.doc, TableId(0), stored))
    }

    /// The one cell a name stands for, if it is one cell.
    pub fn name_cell(&self, name: &str) -> Option<(TableId, RowId, ColId)> {
        let mut found = None;
        ledger_model::formula::map_refs(self.doc.names.get(name)?, |r| {
            found = r.table.filter(|_| r.end.is_none()).map(|t| (t, r.start.0, r.start.1));
            String::new()
        });
        found
    }
}

/// `stored`, a formula of table `from`, as text that means the same in any
/// table: every reference carries its sheet's name.
fn qualified(doc: &ledger_model::Document, from: TableId, stored: &str) -> String {
    let named = ledger_model::formula::map_refs(stored, |r| {
        ledger_model::formula::stored_ref(&ledger_model::formula::Ref { table: Some(r.table.unwrap_or(from)), ..*r })
    });
    ledger_model::formula::to_a1(doc, TableId(0), &named)
}

#[derive(Debug, Clone)]
enum Key {
    Number(f64),
    Text(String),
    Bool(bool),
}

impl Key {
    fn order(&self, other: &Key) -> Ordering {
        let rank = |k: &Key| match k {
            Key::Number(_) => 0,
            Key::Text(_) => 1,
            Key::Bool(_) => 2,
        };
        match (self, other) {
            (Key::Number(a), Key::Number(b)) => a.total_cmp(b),
            (Key::Text(a), Key::Text(b)) => a.cmp(b),
            (Key::Bool(a), Key::Bool(b)) => a.cmp(b),
            _ => rank(self).cmp(&rank(other)),
        }
    }
}
