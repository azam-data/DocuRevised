//! Errors and Trace Calculation (P11-S5): a plain sentence for each error, the
//! list of every error in the document, and what a cell uses or is used by.

use std::collections::{BTreeSet, HashSet};

use ledger_calc::{CalcError, CellAt, ErrorKind, Value, show};
use ledger_model::{BlockId, BlockKind, CellInput, TableKind, formula};

use super::Session;

/// The most cells one trace lists.
const TRACE_LIMIT: usize = 200;
/// The most cells listed under one cell.
const CHILD_LIMIT: usize = 30;

/// What went wrong, and what to do about it.
pub fn explain(kind: ErrorKind) -> (&'static str, &'static str) {
    match kind {
        ErrorKind::Div0 => ("the formula divides by zero or by a blank cell", "Fill in the divisor, or wrap the formula in IFERROR."),
        ErrorKind::Ref => ("a cell the formula uses no longer exists, or is outside its table", "Point the formula at a cell that exists."),
        ErrorKind::Cycle => ("the formula depends on its own result", "Change one formula in the loop so it stops using the others."),
        ErrorKind::Value => ("a value has the wrong type, such as text where a number is needed", "Check that the cells used hold numbers."),
        ErrorKind::Name => ("the formula uses a function or name that does not exist", "Check the spelling."),
        ErrorKind::NA => ("a value was not found", "Check what is looked up, or wrap the formula in IFNA."),
        ErrorKind::Num => ("a number is too large or not allowed here", "Check the numbers the formula is given."),
        ErrorKind::Null => ("two ranges that should overlap do not", "Put a comma or a colon between the ranges."),
        ErrorKind::Syntax => ("the formula could not be read", "Check brackets, commas and quotes."),
        ErrorKind::NotImplemented => ("Ledger does not have this function yet", "Use another function."),
        ErrorKind::Spill => ("the result does not fit", "Empty the cells in the way, or move the formula."),
        ErrorKind::Calc => ("the formula could not be calculated", "Check what the formula is given."),
    }
}

/// The engine's own reason says more than the plain sentence for these.
fn reason(e: &CalcError) -> String {
    use ErrorKind::*;
    if matches!(e.kind, Spill | NotImplemented | Syntax | Name | Calc) && !e.message.is_empty() {
        e.message.trim_end_matches('.').to_string()
    } else {
        explain(e.kind).0.to_string()
    }
}

/// A cell whose value is an error.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub at: CellAt,
    pub block: BlockId,
    /// `Rates!B4`.
    pub place: String,
    /// The note, as under the pointer.
    pub note: String,
    /// The error starts in this cell, and is not passed on from another.
    pub starts_here: bool,
}

/// One cell of a trace and what hangs from it.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceNode {
    pub at: CellAt,
    pub place: String,
    pub shows: String,
    pub error: bool,
    /// An error starts in this cell.
    pub source: bool,
    pub children: Vec<TraceNode>,
    /// Cells left out to keep the list readable.
    pub more: usize,
}

impl Session {
    /// `Rates!B4`, or `None` when the cell is gone.
    pub fn place_name(&self, at: CellAt) -> Option<String> {
        let t = self.doc.tables.get(&at.table)?;
        let cell = formula::cell_name(t.row_index(at.row)?, t.col_index(at.col)?);
        Some(format!("{}!{cell}", formula::sheet_name(&t.name)))
    }

    fn error_at(&self, at: CellAt) -> Option<&CalcError> {
        match self.calc().value(at.table, at.row, at.col) {
            Some(Value::Error(e)) => Some(e),
            _ => None,
        }
    }

    /// For a cell whose value is an error: the code, where it started, the
    /// reason and how to fix it.
    pub fn error_note(&self, table: ledger_model::TableId, row: ledger_model::RowId, col: ledger_model::ColId) -> Option<String> {
        let at = CellAt { table, row, col };
        let e = self.error_at(at)?;
        let origin = e.origin.filter(|o| self.place_name(*o).is_some());
        let place = origin.and_then(|o| {
            if o == at {
                return Some("in this cell".to_string());
            }
            let name = self.place_name(o)?;
            let short = name.rsplit_once('!').map(|(_, c)| c.to_string())?;
            Some(if o.table == table { format!("from {short}") } else { format!("from {name}") })
        });
        let mut reason = reason(e);
        if e.kind == ErrorKind::Cycle
            && let Some(path) = self.cycle_path(origin.unwrap_or(at)).or_else(|| self.cycle_path(at))
        {
            let names: Vec<String> = path.iter().filter_map(|c| self.place_name(*c)).collect();
            reason = format!("{reason} ({})", names.join(" \u{2192} "));
        }
        let fix = explain(e.kind).1;
        let code = e.kind.code();
        Some(match place {
            Some(p) => format!("{code} {p}: {reason}. {fix}"),
            None => format!("{code}: {reason}. {fix}"),
        })
    }

    /// The cells a cell's value comes from: those its formula refers to, or the
    /// formula that fills it. What OFFSET or INDIRECT reach is not listed.
    pub fn precedents(&self, at: CellAt) -> Vec<CellAt> {
        if let Some(from) = self.calc().filled_from(at.table, at.row, at.col) {
            return vec![from];
        }
        let Some(t) = self.doc.tables.get(&at.table) else { return vec![] };
        let Some(CellInput::Formula(f)) = t.cell(at.row, at.col).map(|c| &c.input) else { return vec![] };
        let mut out = vec![];
        let mut seen = HashSet::new();
        formula::map_refs(f, |r| {
            let table = r.table.unwrap_or(at.table);
            if let Some(t) = self.doc.tables.get(&table) {
                let pos = |(row, col)| Some((t.row_index(row)?, t.col_index(col)?));
                if let (Some(a), Some(b)) = (pos(r.start), pos(r.end.unwrap_or(r.start))) {
                    for row in &t.rows[a.0.min(b.0)..=a.0.max(b.0)] {
                        for col in &t.columns[a.1.min(b.1)..=a.1.max(b.1)] {
                            let c = CellAt { table, row: *row, col: col.id };
                            if seen.insert(c) {
                                out.push(c);
                            }
                        }
                    }
                }
            }
            String::new()
        });
        out
    }

    /// Every calculated cell, in the order of the tables' rows and columns.
    fn calculated(&self) -> Vec<CellAt> {
        let mut out = vec![];
        for t in self.doc.tables.values().filter(|t| t.kind == TableKind::Computational) {
            for &row in &t.rows {
                for col in &t.columns {
                    if self.calc().value(t.id, row, col.id).is_some() {
                        out.push(CellAt { table: t.id, row, col: col.id });
                    }
                }
            }
        }
        out
    }

    /// The calculated cells that use a cell.
    pub fn dependents(&self, at: CellAt) -> Vec<CellAt> {
        self.calculated().into_iter().filter(|c| self.precedents(*c).contains(&at)).collect()
    }

    /// The shortest loop from a cell back to itself, both ends included.
    pub fn cycle_path(&self, start: CellAt) -> Option<Vec<CellAt>> {
        let mut seen = BTreeSet::new();
        let mut queue = std::collections::VecDeque::from([vec![start]]);
        while let Some(path) = queue.pop_front() {
            for next in self.precedents(*path.last()?) {
                if next == start {
                    let mut path = path.clone();
                    path.push(start);
                    return Some(path);
                }
                if seen.insert(next) {
                    let mut longer = path.clone();
                    longer.push(next);
                    queue.push_back(longer);
                }
            }
        }
        None
    }

    /// Every cell of the document whose value is an error, those where an
    /// error starts first, each group in document order.
    pub fn problems(&self) -> Vec<Problem> {
        let mut out = vec![];
        for b in &self.doc.blocks {
            let BlockKind::Table { table } = b.kind else { continue };
            let Some(t) = self.doc.tables.get(&table) else { continue };
            for &row in &t.rows {
                for col in &t.columns {
                    let at = CellAt { table, row, col: col.id };
                    let Some(e) = self.error_at(at) else { continue };
                    let starts_here = e.origin.is_none_or(|o| o == at);
                    let (Some(place), Some(note)) = (self.place_name(at), self.error_note(table, row, col.id)) else { continue };
                    out.push(Problem { at, block: b.id, place, note, starts_here });
                }
            }
        }
        out.sort_by_key(|p| !p.starts_here);
        out
    }

    /// The tree of what a cell uses (`dependents` false) or what uses it. Errors
    /// come first under each cell; a cell already on the way down is not opened again.
    pub fn trace(&self, at: CellAt, dependents: bool) -> Option<TraceNode> {
        self.place_name(at)?;
        // For dependents, each cell's users are found once, not once per cell.
        let mut users: std::collections::HashMap<CellAt, Vec<CellAt>> = Default::default();
        if dependents {
            for c in self.calculated() {
                for p in self.precedents(c) {
                    users.entry(p).or_default().push(c);
                }
            }
        }
        let mut left = TRACE_LIMIT;
        Some(self.node(at, &|c| if dependents { users.get(&c).cloned().unwrap_or_default() } else { self.precedents(c) }, &mut vec![], &mut left))
    }

    fn node(&self, at: CellAt, next: &dyn Fn(CellAt) -> Vec<CellAt>, path: &mut Vec<CellAt>, left: &mut usize) -> TraceNode {
        *left = left.saturating_sub(1);
        let error = self.error_at(at);
        let shows = self.doc.tables.get(&at.table).map_or(String::new(), |t| show::cell_shown(self.calc(), t, at.row, at.col));
        let mut node = TraceNode {
            at,
            place: self.place_name(at).unwrap_or_default(),
            shows,
            error: error.is_some(),
            source: error.is_some_and(|e| e.origin.is_none_or(|o| o == at)),
            children: vec![],
            more: 0,
        };
        if path.contains(&at) {
            return node;
        }
        let mut cells = next(at);
        cells.sort_by_key(|c| self.error_at(*c).is_none());
        path.push(at);
        for (i, c) in cells.iter().enumerate() {
            if i == CHILD_LIMIT || *left == 0 {
                node.more = cells.len() - i;
                break;
            }
            node.children.push(self.node(*c, next, path, left));
        }
        path.pop();
        node
    }
}
