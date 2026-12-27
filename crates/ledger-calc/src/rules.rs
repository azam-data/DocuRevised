//! Which cells conditional formatting colours (P11-S7).

use std::collections::HashMap;

use ledger_model::formula::{Ref, map_refs};
use ledger_model::{CellInput, Document, Rgb, TableId, Test};

use crate::{CellAt, Value};

/// What the rules add to a cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub text: Option<Rgb>,
    pub fill: Option<Rgb>,
}

fn reference(stored: &str) -> Option<Ref> {
    let mut found = None;
    map_refs(stored, |r| {
        found = Some(*r);
        String::new()
    });
    found
}

/// The number a cell holds or calculates.
fn number(doc: &Document, values: &HashMap<CellAt, Value>, at: CellAt) -> Option<f64> {
    if let Some(v) = values.get(&at) {
        return match v {
            Value::Number(n) => Some(*n),
            _ => None,
        };
    }
    match doc.tables.get(&at.table)?.cell(at.row, at.col)?.input {
        CellInput::Number(n) => Some(n),
        _ => None,
    }
}

fn limit(doc: &Document, values: &HashMap<CellAt, Value>, text: &str) -> Option<f64> {
    match reference(text) {
        Some(r) => number(doc, values, CellAt { table: r.table?, row: r.start.0, col: r.start.1 }),
        None => text.trim().parse().ok(),
    }
}

/// Every coloured cell. A later rule wins, colour by colour.
pub(crate) fn evaluate(doc: &Document, values: &HashMap<CellAt, Value>) -> HashMap<CellAt, Look> {
    let mut out: HashMap<CellAt, Look> = HashMap::new();
    for rule in &doc.rules {
        let Some(range) = reference(&rule.range) else { continue };
        let Some(table): Option<TableId> = range.table else { continue };
        let Some(t) = doc.tables.get(&table) else { continue };
        let Some(((r0, r1), (c0, c1))) = range.span_in(t) else { continue };
        let at_least = |x: &str| limit(doc, values, x);
        for &row in t.rows.iter().take(r1 + 1).skip(r0) {
            for col in t.columns.iter().take(c1 + 1).skip(c0) {
                let at = CellAt { table, row, col: col.id };
                let Some(n) = number(doc, values, at) else { continue };
                let passes = match &rule.test {
                    Test::Negative => n < 0.0,
                    Test::Above(a) => at_least(a).is_some_and(|a| n > a),
                    Test::Below(a) => at_least(a).is_some_and(|a| n < a),
                    Test::Between(a, b) => {
                        at_least(a).zip(at_least(b)).is_some_and(|(a, b)| n >= a.min(b) && n <= a.max(b))
                    }
                };
                if passes {
                    let look = out.entry(at).or_default();
                    look.text = rule.text.or(look.text);
                    look.fill = rule.fill.or(look.fill);
                }
            }
        }
    }
    out
}
