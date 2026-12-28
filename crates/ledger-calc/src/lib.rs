//! The formula engine behind Ledger: IronCalc 0.9.1, one sheet per
//! computational table. Only this crate knows IronCalc (D2).
//!
//! [`Calc::sync`] brings the engine in line with a document and recalculates.
//! Cells keep what the user typed; computed values live here, beside the model.
//! Rounding (D3): a formula in a cell whose format has fixed decimals is
//! rounded to those places inside the engine, so later formulas use the
//! rounded value; every other number is cut to 15 significant digits on the
//! way out, and `-0` comes out as `0`. Rounding is half away from zero.

pub mod catalog;
mod engine;
mod filters;
pub mod excel;
pub mod partial;
mod rewrite;
mod rules;
mod sheets;
pub mod show;
pub use rules::Look;
mod spill;

use std::collections::{BTreeMap, HashMap};

use ledger_model::{ColId, Document, RowId, TableId};

pub use engine::serial;

/// A cell, by stable ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellAt {
    pub table: TableId,
    pub row: RowId,
    pub col: ColId,
}

/// The result of a formula.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
    Error(CalcError),
}

/// An error result, with the cell it started in.
#[derive(Debug, Clone, PartialEq)]
pub struct CalcError {
    pub kind: ErrorKind,
    /// Where the error came from, when that cell is in a table.
    pub origin: Option<CellAt>,
    /// The engine's one-line reason.
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Div0,
    Ref,
    Cycle,
    Value,
    Name,
    NA,
    Num,
    Null,
    /// A formula that could not be read.
    Syntax,
    /// A function the engine does not have yet.
    NotImplemented,
    Spill,
    Calc,
}

impl ErrorKind {
    /// What the cell shows.
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::Div0 => "#DIV/0!",
            ErrorKind::Ref => "#REF!",
            ErrorKind::Cycle => "#CYCLE!",
            ErrorKind::Value => "#VALUE!",
            ErrorKind::Name => "#NAME?",
            ErrorKind::NA => "#N/A",
            ErrorKind::Num => "#NUM!",
            ErrorKind::Null => "#NULL!",
            ErrorKind::Syntax => "#ERROR!",
            ErrorKind::NotImplemented => "#N/IMPL!",
            ErrorKind::Spill => "#SPILL!",
            ErrorKind::Calc => "#CALC!",
        }
    }
}

/// The engine and the values it computed for a document's formula cells.
pub struct Calc {
    engine: engine::Engine,
    values: HashMap<CellAt, Value>,
    /// The formula cell that fills each cell a result spills into (D8).
    filled: HashMap<CellAt, CellAt>,
    /// Cells coloured by conditional formatting (P11-S7).
    looks: HashMap<CellAt, Look>,
    /// Rows hidden by a filter (P11-S8).
    hidden: filters::Hidden,
    /// Filtered tables that print every row.
    print_all: Vec<TableId>,
    /// Tables switched off from print (P11-S9).
    unprinted: Vec<TableId>,
    /// Bumped for a table whenever one of its formula values changes (P8-S2):
    /// lets the page source keep tables whose shown values did not move.
    table_rev: HashMap<TableId, u64>,
    rev: u64,
    /// The document's display unit as last synced (P9-S8).
    unit: Option<ledger_model::DisplayUnit>,
}

impl Calc {
    /// Load every computational table of `doc` and calculate.
    pub fn new(doc: &Document) -> Self {
        let mut calc = Self {
            engine: engine::Engine::new(),
            values: HashMap::new(),
            filled: HashMap::new(),
            looks: HashMap::new(),
            hidden: Default::default(),
            print_all: Vec::new(),
            unprinted: Vec::new(),
            table_rev: HashMap::new(),
            rev: 0,
            unit: None,
        };
        calc.update(doc);
        calc
    }

    /// Send what changed in `doc` since the last sync to the engine and
    /// recalculate. Tables added, deleted, renamed or made presentation reload
    /// every table; cell edits go to the engine one by one, and so do the cells
    /// that rows or columns inserted, deleted or moved put in another place
    /// (P15-S2). Returns true if anything was sent.
    ///
    /// Debug builds compare the result with a new calculation of the whole
    /// document and panic if one value differs.
    pub fn sync(&mut self, doc: &Document) -> bool {
        let changed = self.update(doc);
        #[cfg(debug_assertions)]
        if changed {
            self.check(doc);
        }
        changed
    }

    /// What was carried over from earlier syncs must equal a fresh calculation.
    #[cfg(debug_assertions)]
    fn check(&self, doc: &Document) {
        const MOST: usize = 20_000;
        if doc.tables.values().map(|t| t.cells.len()).sum::<usize>() > MOST || self.engine.volatile() {
            return;
        }
        let fresh = Calc::new(doc);
        for at in fresh.values.keys().chain(self.values.keys()) {
            assert_eq!(self.values.get(at), fresh.values.get(at), "stale value at {at:?}");
        }
        assert_eq!(self.filled, fresh.filled, "stale filled cells");
        assert_eq!(self.hidden, fresh.hidden, "stale hidden rows");
        assert!(self.looks == fresh.looks, "stale colours");
    }

    fn update(&mut self, doc: &Document) -> bool {
        // A new document display unit changes what every table shows.
        let unit_moved = self.unit != doc.meta.display_unit;
        if unit_moved {
            self.unit = doc.meta.display_unit;
            for t in doc.tables.keys() {
                self.rev += 1;
                self.table_rev.insert(*t, self.rev);
            }
        }
        let mut changed = self.engine.sync(doc);
        if changed {
            self.read_values();
        }
        // Filters look at calculated values, and SUBTOTAL at what they hide.
        let hidden = filters::evaluate(self, doc);
        if self.engine.set_hidden(&hidden) {
            changed = true;
            self.read_values();
        }
        let print_all: Vec<TableId> = doc.filters.iter().filter(|(_, f)| f.print_all).map(|(t, _)| *t).collect();
        if hidden != self.hidden || print_all != self.print_all {
            let moved = hidden.keys().chain(self.hidden.keys()).chain(&print_all).chain(&self.print_all).copied().collect();
            self.print_all = print_all;
            self.bump(moved);
            self.hidden = hidden;
            changed = true;
        }
        let unprinted: Vec<TableId> = doc.unprinted.iter().copied().collect();
        if unprinted != self.unprinted {
            let moved = unprinted.iter().chain(&self.unprinted).copied().collect();
            self.bump(moved);
            self.unprinted = unprinted;
            changed = true;
        }
        let looks = rules::evaluate(doc, &self.values);
        let moved: Vec<TableId> = looks
            .iter()
            .filter(|(at, l)| self.looks.get(at) != Some(l))
            .map(|(at, _)| at.table)
            .chain(self.looks.keys().filter(|at| !looks.contains_key(at)).map(|at| at.table))
            .collect();
        let recoloured = !moved.is_empty();
        self.bump(moved);
        self.looks = looks;
        unit_moved || changed || recoloured
    }

    fn read_values(&mut self) {
        let (values, filled) = self.engine.formula_values();
        let moved: Vec<TableId> = values
            .iter()
            .filter(|(at, v)| self.values.get(at) != Some(v))
            .map(|(at, _)| at.table)
            .chain(self.values.keys().filter(|at| !values.contains_key(at)).map(|at| at.table))
            .collect();
        self.bump(moved);
        self.values = values;
        self.filled = filled;
    }

    /// Whether a filter hides `row` of `table` (P11-S8).
    pub fn is_hidden(&self, table: TableId, row: RowId) -> bool {
        self.hidden.get(&table).is_some_and(|rows| rows.contains(&row))
    }

    /// Whether `row` goes to print and export: shown, or in a table that
    /// prints all its rows.
    pub fn prints_row(&self, table: TableId, row: RowId) -> bool {
        !self.is_hidden(table, row) || self.print_all.contains(&table)
    }

    /// Whether `table` goes on the page and into print.
    pub fn prints_table(&self, table: TableId) -> bool {
        !self.unprinted.contains(&table)
    }

    fn bump(&mut self, mut tables: Vec<TableId>) {
        tables.sort();
        tables.dedup();
        for t in tables {
            self.rev += 1;
            self.table_rev.insert(t, self.rev);
        }
    }

    /// The colours conditional formatting gives a cell (P11-S7).
    pub fn look(&self, table: TableId, row: RowId, col: ColId) -> Look {
        self.looks.get(&CellAt { table, row, col }).copied().unwrap_or_default()
    }

    /// The document's display unit (P9-S8), as last synced.
    pub fn doc_unit(&self) -> Option<ledger_model::DisplayUnit> {
        self.unit
    }

    /// A number that changes whenever a formula value of `table` changes.
    pub fn table_revision(&self, table: TableId) -> u64 {
        self.table_rev.get(&table).copied().unwrap_or(0)
    }

    /// The computed value of a formula cell or of a blank cell that a formula
    /// fills (D8). `None` for other cells and for cells of presentation tables.
    pub fn value(&self, table: TableId, row: RowId, col: ColId) -> Option<&Value> {
        self.values.get(&CellAt { table, row, col })
    }

    /// The formula cell whose result fills this blank cell.
    pub fn filled_from(&self, table: TableId, row: RowId, col: ColId) -> Option<CellAt> {
        self.filled.get(&CellAt { table, row, col }).copied()
    }

    /// Whether the cell's formula is one that can fill other cells, even if its
    /// result is a single value now.
    pub fn is_array(&self, table: TableId, row: RowId, col: ColId) -> bool {
        self.engine.is_array(CellAt { table, row, col })
    }

    /// Every computed value, for tests and diagnostics.
    pub fn values(&self) -> BTreeMap<CellAt, Value> {
        self.values.iter().map(|(k, v)| (*k, v.clone())).collect()
    }
}

/// Round to 15 significant digits, the precision Excel shows; `-0` becomes `0`.
pub fn snap15(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { 0.0 } else { x };
    }
    format!("{x:.14e}").parse().unwrap_or(x)
}
