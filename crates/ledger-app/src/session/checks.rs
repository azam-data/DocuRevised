//! Finance checks and display units on the session (P9-S8): check cells,
//! the document's display unit, and the warnings an export shows first:
//! failing checks, totals that do not foot, errors and blank inputs.

use ledger_calc::show;
use ledger_model::{BlockKind, Cell, CellInput, ColId, Command, DisplayUnit, RowId, TableId};

use super::{Issue, Session};

impl Session {
    /// Mark (or, when every given cell is marked, unmark) check cells. One undo step.
    pub fn toggle_check(&mut self, table: TableId, rows: &[RowId], cols: &[ColId]) -> bool {
        let Some(t) = self.doc.tables.get(&table) else { return false };
        let all = rows.iter().all(|&r| cols.iter().all(|&c| t.cell(r, c).is_some_and(|x| x.check)));
        let mut cmds = vec![];
        for &row in rows {
            for &col in cols {
                let old = t.cell(row, col).cloned().unwrap_or_else(|| Cell::new(CellInput::Blank));
                let cell = Cell { check: !all, ..old };
                cmds.push(Command::SetCell { table, row, col, cell: (!cell.is_empty()).then_some(cell) });
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }

    /// The document's display unit; `Absolute` is stored as none.
    pub fn set_display_unit(&mut self, unit: DisplayUnit) -> bool {
        let unit = (unit != DisplayUnit::Absolute).then_some(unit);
        unit != self.doc.meta.display_unit && self.apply(Command::SetDisplayUnit { unit }).is_ok()
    }

    /// What an export warns about: check cells that are not zero, totals
    /// that do not foot, then error values and blank inputs.
    pub fn export_warnings(&self) -> Vec<Issue> {
        let doc = &self.doc;
        let calc = self.calc();
        let mut out = vec![];
        for b in &doc.blocks {
            let BlockKind::Table { table } = b.kind else { continue };
            let Some(t) = doc.tables.get(&table) else { continue };
            for (r, &row) in t.rows.iter().enumerate() {
                for (c, col) in t.columns.iter().enumerate() {
                    let place = format!("{} {}", t.name, super::roll::a1(r, c));
                    let format = show::effective_format(t, row, col.id);
                    let number = |n: f64| ledger_numfmt::format_number(n, format.as_deref().unwrap_or("General"));
                    let text = if show::check_ok(calc, t, row, col.id) == Some(false) {
                        let shows = t.cell(row, col.id).map(|x| show::shown(calc, t, row, col.id, &x.input)).unwrap_or_default();
                        format!("{place}: check is not zero ({})", if shows.is_empty() { "blank".into() } else { shows })
                    } else if let Some((sum, total)) = show::footing(calc, t, row, col.id) {
                        format!("{place}: total {} does not foot, the rows above add up to {}", number(total), number(sum))
                    } else {
                        continue;
                    };
                    out.push(Issue { cell: Some((table, row, col.id)), block: Some(b.id), text });
                }
            }
        }
        for i in self.roll_issues() {
            if !out.iter().any(|o| o.cell == i.cell) {
                out.push(i);
            }
        }
        for (block, prompt) in self.unfilled_prompts() {
            out.push(Issue { cell: None, block: Some(block), text: format!("Not written yet: \"{prompt}\"") });
        }
        out
    }
}
