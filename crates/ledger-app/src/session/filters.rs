//! Row filters (P11-S8): set and clear them.

use ledger_model::formula::body_rows;
use ledger_model::{ColId, Command, Condition, TableFilter, TableId};

use super::Session;

impl Session {
    fn set_filter(&mut self, table: TableId, filter: TableFilter) -> bool {
        let filter = Some(filter).filter(|f| !f.columns.is_empty());
        if self.doc.filters.get(&table) == filter.as_ref() {
            return false;
        }
        self.apply(Command::SetFilter { table, filter }).is_ok()
    }

    /// Filter by one column (`None` = show all its values again).
    pub fn set_column_filter(&mut self, table: TableId, col: ColId, condition: Option<Condition>) -> bool {
        let mut filter = self.doc.filters.get(&table).cloned().unwrap_or_default();
        filter.columns.retain(|(c, _)| *c != col);
        filter.columns.extend(condition.map(|c| (col, c)));
        self.set_filter(table, filter)
    }

    pub fn clear_filter(&mut self, table: TableId) -> bool {
        self.set_filter(table, TableFilter::default())
    }

    /// Whether a filtered table prints all its rows.
    pub fn set_print_all(&mut self, table: TableId, print_all: bool) -> bool {
        let Some(mut filter) = self.doc.filters.get(&table).cloned() else { return false };
        filter.print_all = print_all;
        self.set_filter(table, filter)
    }

    /// The different shown values of a column's body rows, in order of first use.
    pub fn column_values(&self, table: TableId, col: ColId) -> Vec<String> {
        let Some(t) = self.doc.tables.get(&table) else { return vec![] };
        let mut out: Vec<String> = vec![];
        for &row in &t.rows[body_rows(t)] {
            let text = ledger_calc::show::cell_shown(self.calc(), t, row, col);
            if !out.contains(&text) {
                out.push(text);
            }
        }
        out
    }
}
