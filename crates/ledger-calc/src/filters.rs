//! Which rows a filter hides (P11-S8).

use std::collections::{BTreeMap, BTreeSet};

use ledger_model::formula::body_rows;
use ledger_model::{Condition, Document, RowId, TableId};

use crate::{Calc, Value, show};

pub(crate) type Hidden = BTreeMap<TableId, BTreeSet<RowId>>;

pub(crate) fn evaluate(calc: &Calc, doc: &Document) -> Hidden {
    let mut out = Hidden::new();
    for (&id, filter) in &doc.filters {
        let Some(t) = doc.tables.get(&id) else { continue };
        let hidden: BTreeSet<RowId> = t.rows[body_rows(t)]
            .iter()
            .filter(|&&row| {
                filter.columns.iter().any(|(col, condition)| {
                    if t.col_index(*col).is_none() {
                        return false;
                    }
                    let text = show::cell_shown(calc, t, row, *col);
                    let number = || match calc.value(id, row, *col) {
                        Some(Value::Number(n)) => Some(*n),
                        Some(_) => None,
                        None => match t.cell(row, *col).map(|c| &c.input) {
                            Some(ledger_model::CellInput::Number(n)) => Some(*n),
                            _ => None,
                        },
                    };
                    let passes = match condition {
                        Condition::OneOf(values) => values.contains(&text),
                        Condition::Contains(part) => text.to_lowercase().contains(&part.to_lowercase()),
                        Condition::Above(x) => x.parse().ok().zip(number()).is_some_and(|(x, n): (f64, f64)| n > x),
                        Condition::Below(x) => x.parse().ok().zip(number()).is_some_and(|(x, n): (f64, f64)| n < x),
                    };
                    !passes
                })
            })
            .copied()
            .collect();
        if !hidden.is_empty() {
            out.insert(id, hidden);
        }
    }
    out
}
