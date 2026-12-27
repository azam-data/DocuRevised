//! The engine's sheets: one per computational table, under the table's name.

use std::collections::BTreeMap;

use ledger_model::{ColId, Document, RowId, TableId, TableKind};

/// A table's sheet name, and its rows and columns in display order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Layout {
    pub name: String,
    pub rows: Vec<RowId>,
    pub cols: Vec<ColId>,
    /// The rows a whole column means (P11-S6).
    pub body: std::ops::Range<usize>,
}

pub(crate) type Sheets = BTreeMap<TableId, Layout>;

/// Excel's and IronCalc's limit for a sheet name.
const MAX_NAME: usize = 31;

pub(crate) fn layouts(doc: &Document) -> Sheets {
    let mut out = Sheets::new();
    for t in doc.tables.values().filter(|t| t.kind == TableKind::Computational) {
        let plain = t.name.len() <= MAX_NAME && ledger_model::valid_table_name(&t.name);
        let taken = |n: &str| out.values().any(|l: &Layout| l.name.eq_ignore_ascii_case(n));
        // A name the engine cannot use gets one that no table can have (it starts
        // with `_`); only INDIRECT and FORMULATEXT would notice.
        let name = if plain && !taken(&t.name) { t.name.clone() } else { format!("_{}", t.id.0) };
        out.insert(t.id, Layout { name, rows: t.rows.clone(), cols: t.columns.iter().map(|c| c.id).collect(), body: ledger_model::formula::body_rows(t) });
    }
    out
}
