//! Roll forward to the next month (P9-S7): a new document from this one with
//! the report date advanced, the cells marked "clear on roll forward" emptied
//! and, if asked, last month's values kept as "Previous" columns. Then the
//! issues left to fix and a comparison with last month. No egui here.

use ledger_calc::{Calc, Value, show};
use ledger_model::{
    BlockId, BlockKind, Cell, CellInput, ColId, Column, Command, Document, RowId, TableId, TableKind, captions, dates,
};

use super::{Notice, Session};

/// The New period dialog's choices.
#[derive(Debug, Clone, PartialEq)]
pub struct RollOptions {
    /// The new report date, `YYYY-MM-DD`.
    pub report_date: String,
    /// Keep last month's values of each column with inputs to clear as a
    /// "Previous" column next to it.
    pub keep_previous: bool,
}

/// Something to fix after a roll forward.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub table: TableId,
    pub row: RowId,
    pub col: ColId,
    /// The table block, to go to.
    pub block: Option<BlockId>,
    /// "Deposits B4: input is blank" and the like.
    pub text: String,
}

/// A value or paragraph that differs from last month.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// Where: "Deposits B4" or "Paragraph 3".
    pub place: String,
    pub before: String,
    pub after: String,
    pub block: Option<BlockId>,
}

/// The header text a Previous column gets.
pub const PREVIOUS: &str = "Previous";

/// The report date one month after the document's (or after today's month end
/// when it has none).
pub fn next_report_date(doc: &Document) -> String {
    doc.meta.report_date.as_deref().and_then(dates::next_month).unwrap_or_else(|| {
        use chrono::Datelike;
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let today = chrono::DateTime::from_timestamp(secs, 0).unwrap_or_default().date_naive();
        dates::iso(today.year(), today.month(), dates::days_in(today.year(), today.month()))
    })
}

/// "B4": a cell's A1 name.
fn a1(r: usize, c: usize) -> String {
    let mut name = String::new();
    let mut n = c + 1;
    while n > 0 {
        name.insert(0, (b'A' + ((n - 1) % 26) as u8) as char);
        n = (n - 1) / 26;
    }
    format!("{name}{}", r + 1)
}

fn table_block(doc: &Document, table: TableId) -> Option<BlockId> {
    doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Table { table: t } if t == table)).map(|b| b.id)
}

/// What a cell holds as a plain value for the Previous column.
fn previous_input(calc: &Calc, table: TableId, row: RowId, col: ColId, input: &CellInput) -> CellInput {
    match input {
        CellInput::Formula(_) => match calc.value(table, row, col) {
            Some(Value::Number(n)) => CellInput::Number(*n),
            Some(Value::Text(t)) => CellInput::Text(t.clone()),
            Some(Value::Bool(b)) => CellInput::Bool(*b),
            Some(Value::Error(e)) => CellInput::Text(e.kind.code().into()),
            None => CellInput::Blank,
        },
        other => other.clone(),
    }
}

/// The document of the next period: `doc` with the new report date, the
/// marked cells cleared (they keep their format and mark) and, with
/// `keep_previous`, a Previous column after each column that has marked cells.
pub fn rolled(doc: &Document, calc: &Calc, opts: &RollOptions) -> Document {
    let mut next = doc.clone();
    next.meta.report_date = Some(opts.report_date.trim().to_string());
    let ids: Vec<TableId> = next.tables.keys().copied().collect();
    for id in ids {
        let Some(t) = next.tables.get(&id) else { continue };
        let marked: Vec<ColId> =
            t.columns.iter().filter(|c| t.rows.iter().any(|&r| t.cell(r, c.id).is_some_and(|x| x.roll_clear))).map(|c| c.id).collect();
        let mut previous = Vec::new();
        if opts.keep_previous {
            for &col in &marked {
                let new_col = next.ids.col();
                previous.push((col, new_col));
            }
        }
        let Some(t) = next.tables.get_mut(&id) else { continue };
        for (col, new_col) in previous {
            let Some(at) = t.col_index(col) else { continue };
            let column = Column { id: new_col, ..t.columns[at].clone() };
            t.columns.insert(at + 1, column);
            for (r, &row) in t.rows.clone().iter().enumerate() {
                let header = t.header_rows as usize;
                let input = if r < header {
                    if r + 1 == header { CellInput::Text(PREVIOUS.into()) } else { CellInput::Blank }
                } else {
                    t.cell(row, col).map_or(CellInput::Blank, |c| previous_input(calc, id, row, col, &c.input))
                };
                let format = t.cell(row, col).and_then(|c| c.format.clone());
                if input != CellInput::Blank || format.is_some() {
                    t.cells.insert((row, new_col), Cell { input, format, roll_clear: false });
                }
            }
        }
        for cell in t.cells.values_mut().filter(|c| c.roll_clear) {
            cell.input = CellInput::Blank;
        }
    }
    next
}

impl Session {
    /// Mark (or, when every given cell is marked, unmark) cells as inputs to
    /// clear on roll forward. One undo step.
    pub fn toggle_roll_clear(&mut self, table: TableId, rows: &[RowId], cols: &[ColId]) -> bool {
        let Some(t) = self.doc.tables.get(&table) else { return false };
        let all = rows.iter().all(|&r| cols.iter().all(|&c| t.cell(r, c).is_some_and(|x| x.roll_clear)));
        let mut cmds = vec![];
        for &row in rows {
            for &col in cols {
                let old = t.cell(row, col).cloned().unwrap_or_else(|| Cell::new(CellInput::Blank));
                let cell = Cell { roll_clear: !all, ..old };
                let keep = cell.roll_clear || cell.input != CellInput::Blank || cell.format.is_some();
                cmds.push(Command::SetCell { table, row, col, cell: keep.then_some(cell) });
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Replace the session with the next period's document (unsaved, no file
    /// name yet, so saving asks for one and last month's file stays as it is).
    pub fn roll_forward(&mut self, opts: &RollOptions) -> bool {
        if dates::parse(&opts.report_date).is_none() {
            self.notice = Some(Notice::Error(format!(
                "\"{}\" is not a date: write it as YYYY-MM-DD, such as 2026-12-31.",
                opts.report_date.trim()
            )));
            return false;
        }
        let next = rolled(&self.doc, self.calc(), opts);
        self.replace_with(next);
        true
    }

    /// Inputs to clear that are still blank, and cells showing an error.
    pub fn roll_issues(&self) -> Vec<Issue> {
        let doc = &self.doc;
        let mut out = vec![];
        for b in &doc.blocks {
            let BlockKind::Table { table } = b.kind else { continue };
            let Some(t) = doc.tables.get(&table) else { continue };
            for (r, &row) in t.rows.iter().enumerate() {
                for (c, col) in t.columns.iter().enumerate() {
                    let Some(cell) = t.cell(row, col.id) else { continue };
                    let place = format!("{} {}", t.name, a1(r, c));
                    let text = if cell.roll_clear && cell.input == CellInput::Blank {
                        format!("{place}: input is blank")
                    } else if t.kind == TableKind::Computational && show::is_error(self.calc(), table, row, col.id) {
                        format!("{place}: shows {}", show::shown(self.calc(), t, row, col.id, &cell.input))
                    } else {
                        continue;
                    };
                    out.push(Issue { table, row, col: col.id, block: Some(b.id), text });
                }
            }
        }
        out
    }

    /// What changed since `old` (last month's document): cell values shown
    /// differently and paragraphs with other text, matched by their ids.
    pub fn compare_with(&self, old: &Document) -> Vec<Change> {
        let doc = &self.doc;
        let old_calc = Calc::new(old);
        let mut out = vec![];
        let mut para = 0;
        for b in &doc.blocks {
            match &b.kind {
                BlockKind::Table { table } => {
                    let (Some(t), Some(o)) = (doc.tables.get(table), old.tables.get(table)) else { continue };
                    for (r, &row) in t.rows.iter().enumerate() {
                        for (c, col) in t.columns.iter().enumerate() {
                            if o.row_index(row).is_none() || o.col_index(col.id).is_none() {
                                continue;
                            }
                            let now = t.cell(row, col.id).map_or(String::new(), |x| show::shown(self.calc(), t, row, col.id, &x.input));
                            let then = o.cell(row, col.id).map_or(String::new(), |x| show::shown(&old_calc, o, row, col.id, &x.input));
                            if now != then {
                                out.push(Change { place: format!("{} {}", t.name, a1(r, c)), before: then, after: now, block: Some(b.id) });
                            }
                        }
                    }
                }
                BlockKind::Paragraph { para: p } | BlockKind::Heading { para: p, .. } => {
                    para += 1;
                    let now = captions::plain_text(p);
                    let then = old.block_index(b.id).map(|i| &old.blocks[i]).and_then(|ob| match &ob.kind {
                        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => Some(captions::plain_text(para)),
                        _ => None,
                    });
                    if then.as_ref() != Some(&now) {
                        let place = format!("Paragraph {para}");
                        out.push(Change { place, before: then.unwrap_or_default(), after: now, block: Some(b.id) });
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The table block of an issue's or change's table, to go to.
    pub fn block_of_table(&self, table: TableId) -> Option<BlockId> {
        table_block(&self.doc, table)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a1_names() {
        assert_eq!(super::a1(0, 0), "A1");
        assert_eq!(super::a1(3, 1), "B4");
        assert_eq!(super::a1(9, 27), "AB10");
    }
}
