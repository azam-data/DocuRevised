//! Table width and style on the session: column weights, fit to content,
//! alignment, font size, borders, shading, unit caption and merged header
//! cells. Every change is one undoable command. No egui here.

use ledger_model::{ColId, Column, Command, HAlign, Merge, RowId, TableId, TableStyle};

use crate::grid::TableAction;
use crate::session::{Notice, Session};

/// The Table menu: label and action; `None` is a separator.
pub const MENU_ITEMS: [(&str, Option<TableAction>); 26] = [
    ("Insert row above", Some(TableAction::InsertRowAbove)),
    ("Insert row below", Some(TableAction::InsertRowBelow)),
    ("Insert column left", Some(TableAction::InsertColumnLeft)),
    ("Insert column right", Some(TableAction::InsertColumnRight)),
    ("Delete rows", Some(TableAction::DeleteRows)),
    ("Delete columns", Some(TableAction::DeleteColumns)),
    ("", None),
    ("Move rows up", Some(TableAction::MoveRowsUp)),
    ("Move rows down", Some(TableAction::MoveRowsDown)),
    ("Move columns left", Some(TableAction::MoveColumnsLeft)),
    ("Move columns right", Some(TableAction::MoveColumnsRight)),
    ("", None),
    ("Merge header cells", Some(TableAction::MergeCells)),
    ("Unmerge cells", Some(TableAction::UnmergeCells)),
    ("", None),
    ("Align columns automatically", Some(TableAction::Align(None))),
    ("Align columns left", Some(TableAction::Align(Some(HAlign::Left)))),
    ("Align columns center", Some(TableAction::Align(Some(HAlign::Center)))),
    ("Align columns right", Some(TableAction::Align(Some(HAlign::Right)))),
    ("", None),
    ("Fit column widths to content", Some(TableAction::FitWidths)),
    ("", None),
    ("Fill down", Some(TableAction::FillDown)),
    ("Fill right", Some(TableAction::FillRight)),
    ("Sort rows A to Z", Some(TableAction::SortAscending)),
    ("Sort rows Z to A", Some(TableAction::SortDescending)),
];

impl Session {
    /// Set every column's weight (`None` = fit to content), as one step.
    pub fn set_column_weights(&mut self, table: TableId, weights: &[Option<u32>]) -> bool {
        self.change_columns(table, |i, c| Column { weight: weights.get(i).copied().flatten(), ..c.clone() })
    }

    /// Back to the default: every column fits its content.
    pub fn fit_columns(&mut self, table: TableId) -> bool {
        self.change_columns(table, |_, c| Column { weight: None, ..c.clone() })
    }

    /// Alignment of the given columns (`None` = automatic).
    pub fn set_column_align(&mut self, table: TableId, cols: &[ColId], align: Option<HAlign>) -> bool {
        self.change_columns(table, |_, c| if cols.contains(&c.id) { Column { align, ..c.clone() } } else { c.clone() })
    }

    fn change_columns(&mut self, table: TableId, f: impl Fn(usize, &Column) -> Column) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        let cmds: Vec<Command> = t
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| (f(i, c), c))
            .filter(|(new, old)| new != *old)
            .map(|(column, _)| Command::SetColumn { table, column })
            .collect();
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }

    /// Font size, borders, shading and unit caption, as one step. The font size
    /// is clamped to 7 to 24 pt; an empty caption is removed.
    pub fn set_table_style(&mut self, table: TableId, style: &TableStyle) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        let mut style = style.clone();
        style.font_pt = style.font_pt.map(|p| p.clamp(TableStyle::MIN_FONT_PT, TableStyle::MAX_FONT_PT));
        style.unit = style.unit.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
        style != t.style && self.apply(Command::SetTableStyle { id: table, style }).is_ok()
    }

    /// Merge the selected columns in each selected row into one cell. Only
    /// header rows merge. A merge it overlaps is replaced. The covered cells keep
    /// their content (hidden), so unmerging shows it again.
    pub fn merge_cells(&mut self, table: TableId, rows: &[RowId], cols: &[ColId]) -> bool {
        let Some(t) = self.doc.tables.get(&table) else {
            return false;
        };
        if cols.len() < 2 {
            self.notice = Some(Notice::Error("Select two or more columns to merge.".into()));
            return false;
        }
        if rows.iter().any(|r| t.row_index(*r).is_none_or(|i| i >= t.header_rows as usize)) {
            self.notice = Some(Notice::Error("Only header rows can have merged cells.".into()));
            return false;
        }
        let mut merges = self.without_merges(table, rows, cols);
        merges.extend(rows.iter().map(|&row| Merge { row, col: cols[0], span: cols.len() as u32 }));
        self.apply(Command::SetMerges { id: table, merges }).is_ok()
    }

    /// Remove the merges in the selected rows that touch the selected columns.
    pub fn unmerge_cells(&mut self, table: TableId, rows: &[RowId], cols: &[ColId]) -> bool {
        let merges = self.without_merges(table, rows, cols);
        let changed = self.doc.tables.get(&table).is_some_and(|t| t.merges != merges);
        changed && self.apply(Command::SetMerges { id: table, merges }).is_ok()
    }

    /// The table's merges minus those in `rows` that overlap `cols`.
    fn without_merges(&self, table: TableId, rows: &[RowId], cols: &[ColId]) -> Vec<Merge> {
        let Some(t) = self.doc.tables.get(&table) else {
            return vec![];
        };
        let sel: Vec<usize> = cols.iter().filter_map(|c| t.col_index(*c)).collect();
        let (lo, hi) = (sel.iter().copied().min().unwrap_or(0), sel.iter().copied().max().unwrap_or(0));
        t.merges
            .iter()
            .filter(|m| {
                let Some(first) = t.col_index(m.col) else {
                    return true;
                };
                let last = first + m.span.max(1) as usize - 1;
                !(rows.contains(&m.row) && first <= hi && lo <= last)
            })
            .copied()
            .collect()
    }
}
