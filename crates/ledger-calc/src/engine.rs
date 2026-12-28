//! The IronCalc side: one sheet per table, under the table's own name (INDIRECT
//! finds it by that), cells placed by display position, formulas rewritten from
//! ids to `'Rates'!B4` text when they are sent.

use crate::filters::Hidden;
use std::collections::BTreeSet;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use chrono::NaiveDate;
use ironcalc_base::Model;
use ironcalc_base::expressions::token::Error;
use ironcalc_base::types::{Cell, FormulaValue, SpillValue};
use ledger_model::formula::{REF_ERROR, Ref, cells_at, expand_names, map_refs, to_a1};
use ledger_model::{CellInput, ColId, Document, RowId, Table, TableId};

use crate::catalog::unsupported_in;
use crate::partial::{CUT_MESSAGE, is_cut};
use crate::rewrite::{Context, rewrite};
use crate::sheets::{Layout, Sheets, layouts};
use crate::spill;
use crate::{CalcError, CellAt, ErrorKind, Value, snap15};

/// What was last sent to the engine for one cell.
#[derive(Debug, Clone, PartialEq)]
enum Sent {
    Number(f64),
    Text(String),
    Bool(bool),
    /// Engine formula text without `=`, with references as positions, and the
    /// decimal places its result is rounded to.
    Formula(String, Option<i32>),
    /// A formula IronCalc would read only in part (`partial`), sent wrapped in
    /// parentheses so that it is a syntax error, also for the cells that use it.
    Cut(String),
    /// Calls an Excel function Ledger does not have: sent as the engine's
    /// "not implemented" error, so the cells that use it show it too.
    Unsupported(&'static str),
}

pub(crate) struct Engine {
    model: Model<'static>,
    /// The sheet of each computational table; its index is its place here.
    sheets: Sheets,
    /// Where each table's rows and columns are on its sheet, from `sheets`.
    places: HashMap<TableId, Place>,
    sent: HashMap<CellAt, Sent>,
    /// Whether a formula held a result that can fill cells after the last calculation.
    arrays: bool,
    /// Each computational table as last synced: an unchanged table is skipped (P8-S2).
    seen: HashMap<TableId, Table>,
    /// The report date's serial number, which TODAY() and NOW() give (P9-S7).
    today: Option<f64>,
    /// The named ranges as last synced: any change reloads every table.
    names: BTreeMap<String, String>,
    /// (sheet, row) hidden by a filter.
    hidden: BTreeSet<(u32, i32)>,
}

/// A table's sheet index, and the 1-based position of each row and column on it.
struct Place {
    sheet: u32,
    rows: HashMap<RowId, i32>,
    cols: HashMap<ColId, i32>,
}

fn places(sheets: &Sheets) -> HashMap<TableId, Place> {
    let place = |(i, (t, l)): (usize, (&TableId, &Layout))| {
        let rows = l.rows.iter().enumerate().map(|(i, r)| (*r, i as i32 + 1)).collect();
        let cols = l.cols.iter().enumerate().map(|(i, c)| (*c, i as i32 + 1)).collect();
        (*t, Place { sheet: i as u32, rows, cols })
    };
    sheets.iter().enumerate().map(place).collect()
}

/// An empty workbook in this computer's time zone, which TODAY() and NOW() use
/// when the document has no report date.
fn new_model() -> Model<'static> {
    static ZONE: OnceLock<String> = OnceLock::new();
    let zone = ZONE.get_or_init(|| iana_time_zone::get_timezone().unwrap_or_default());
    Model::new_empty("ledger", "en", zone, "en")
        .or_else(|_| Model::new_empty("ledger", "en", "UTC", "en"))
        .expect("IronCalc's built-in locale")
}

/// Excel's serial number of a date: days since 1899-12-30.
pub fn serial(d: NaiveDate) -> f64 {
    let base = NaiveDate::from_ymd_opt(1899, 12, 30).expect("valid date");
    (d - base).num_days() as f64
}

impl Engine {
    pub fn new() -> Self {
        Self { model: new_model(), sheets: Sheets::new(), places: HashMap::new(), sent: HashMap::new(), arrays: false, seen: HashMap::new(), today: None, names: BTreeMap::new(), hidden: BTreeSet::new() }
    }

    /// Bring the engine in line with `doc`; true if anything was sent.
    pub fn sync(&mut self, doc: &Document) -> bool {
        let layouts = layouts(doc);
        let today = report_serial(doc);
        if layouts != self.sheets && today == self.today && doc.names == self.names && self.reshape(&layouts, doc) {
            return true;
        }
        if layouts != self.sheets || today != self.today || doc.names != self.names {
            self.today = today;
            self.names = doc.names.clone();
            let wanted = wanted(doc, &layouts, today);
            self.reload(layouts, wanted, doc);
            self.remember(doc);
            return true;
        }
        // Same layout: a table's cells depend only on itself and the layouts (but
        // for FORMULATEXT), so only the tables that changed since are looked at.
        let mut changed = false;
        for t in doc.tables.values().filter(|t| layouts.contains_key(&t.id)) {
            if self.seen.get(&t.id) == Some(t) && !quotes_formulas(t) {
                continue;
            }
            if let Some(edited) = self.seen.get(&t.id).and_then(|old| plain_edits(old, t)) {
                changed |= self.send_plain(t, &edited);
                continue;
            }
            let mut want = HashMap::new();
            wanted_table(doc, t, &layouts, today, &mut want);
            for (at, s) in &want {
                if self.sent.get(at) != Some(s) {
                    self.send(*at, Some(s));
                    changed = true;
                }
            }
            let gone: Vec<CellAt> =
                self.sent.keys().filter(|at| at.table == t.id && !want.contains_key(at)).copied().collect();
            for at in gone {
                self.send(at, None);
                self.sent.remove(&at);
                changed = true;
            }
            self.sent.extend(want);
            changed |= spill::fence(&mut self.model, self.places[&t.id].sheet, t);
            self.seen.insert(t.id, t.clone());
        }
        if changed {
            // Of two formulas that want the same cells, the engine lets the one that
            // filled them first keep them. Starting over makes it the first in the
            // table, so a file opened again shows what was on screen.
            if self.evaluate() {
                let sent = std::mem::take(&mut self.sent);
                self.reload(layouts, sent, doc);
            }
        }
        changed
    }

    /// Send cells whose old and new content is no formula (P15-S3): in a big
    /// table, without working out what every other cell holds.
    fn send_plain(&mut self, t: &Table, edited: &[(RowId, ColId)]) -> bool {
        let mut changed = false;
        for &(row, col) in edited {
            let at = CellAt { table: t.id, row, col };
            let cell = t.cells.get(&(row, col));
            let want = cell.and_then(|c| plain(&c.input));
            if self.sent.get(&at) != want.as_ref() {
                self.send(at, want.as_ref());
                changed = true;
            }
            match want {
                Some(s) => self.sent.insert(at, s),
                None => self.sent.remove(&at),
            };
            if let Some(seen) = self.seen.get_mut(&t.id) {
                match cell {
                    Some(c) => seen.cells.insert((row, col), c.clone()),
                    None => seen.cells.remove(&(row, col)),
                };
            }
        }
        changed
    }

    fn remember(&mut self, doc: &Document) {
        self.seen = doc
            .tables
            .values()
            .filter(|t| self.sheets.contains_key(&t.id))
            .map(|t| (t.id, t.clone()))
            .collect();
    }

    /// Rows or columns were added, deleted or moved in tables that otherwise
    /// stayed (P15-S2): send only the cells whose place now holds something else.
    /// Compares by position, so what the engine holds in each place is what a new
    /// workbook would. False, with nothing changed, when only a reload is sure to
    /// be right: tables came, went or changed name, or results fill cells.
    fn reshape(&mut self, layouts: &Sheets, doc: &Document) -> bool {
        let names = |s: &Sheets| s.iter().map(|(t, l)| (*t, l.name.clone())).collect::<Vec<_>>();
        if self.arrays || names(layouts) != names(&self.sheets) {
            return false;
        }
        // What a table's cells send depends on itself and the tables they name.
        let moved: Vec<String> =
            layouts.iter().filter(|(t, l)| self.sheets.get(t) != Some(l)).map(|(t, _)| format!("[t{}!", t.0)).collect();
        let mut wanted = HashMap::new();
        let mut affected = HashSet::new();
        for (id, layout) in layouts {
            let t = &doc.tables[id];
            if self.sheets.get(id) != Some(layout) || self.seen.get(id) != Some(t) || quotes_formulas(t) || names_any(doc, t, &moved) {
                wanted_table(doc, t, layouts, self.today, &mut wanted);
                affected.insert(*id);
            }
        }
        let (old, same): (HashMap<_, _>, HashMap<_, _>) =
            std::mem::take(&mut self.sent).into_iter().partition(|(at, _)| affected.contains(&at.table));
        self.sent = same;
        let old: HashMap<_, _> = old.into_iter().filter_map(|(at, s)| Some((self.place(at)?, s))).collect();
        self.sheets = layouts.clone();
        self.places = places(&self.sheets);
        // The engine ignores what is sent to a cell inside the old closed edges.
        for id in &affected {
            spill::unfence(&mut self.model, self.places[id].sheet);
        }
        let mut kept = HashSet::with_capacity(wanted.len());
        for (at, s) in &wanted {
            let Some(place) = self.place(*at) else { continue };
            kept.insert(place);
            if old.get(&place) != Some(s) {
                self.send(*at, Some(s));
            }
        }
        for (sheet, row, col) in old.into_keys().filter(|p| !kept.contains(p)) {
            // The place was in use, so it is on the sheet.
            let _ = self.model.set_user_input(sheet, row, col, String::new());
        }
        for id in &affected {
            spill::fence(&mut self.model, self.places[id].sheet, &doc.tables[id]);
            self.seen.insert(*id, doc.tables[id].clone());
        }
        self.sent.extend(wanted);
        // As after a reload, filters start from what is calculated with every row shown.
        for (sheet, row) in std::mem::take(&mut self.hidden) {
            let _ = self.model.set_row_hidden(sheet, row, false);
        }
        self.evaluate();
        // A formula that can fill cells arrived with the change: start over.
        if self.arrays {
            let sent = std::mem::take(&mut self.sent);
            self.reload(layouts.clone(), sent, doc);
        }
        true
    }

    /// Calculate; true if a formula's result did not fit while another one's did.
    fn evaluate(&mut self) -> bool {
        self.model.evaluate();
        let (mut arrays, mut failed, mut filled) = (false, false, false);
        for at in self.sent.iter().filter(|(_, s)| matches!(s, Sent::Formula(..))).map(|(at, _)| *at) {
            if let Some(Cell::ArrayFormula { r, v, .. }) = self.cell(at) {
                arrays = true;
                failed |= matches!(v, FormulaValue::Error { ei: Error::SPILL, .. });
                filled |= r != (1, 1);
            }
        }
        self.arrays = arrays;
        failed && filled
    }

    /// Start a new workbook with every table and cell.
    fn reload(&mut self, layouts: Sheets, wanted: HashMap<CellAt, Sent>, doc: &Document) {
        self.model = new_model();
        for (i, layout) in layouts.values().enumerate() {
            let name = &layout.name;
            let ok = if i == 0 { self.model.rename_sheet("Sheet1", name) } else { self.model.add_sheet(name) };
            ok.expect("sheet names are valid and unique");
        }
        self.sheets = layouts;
        self.places = places(&self.sheets);
        for (at, s) in &wanted {
            self.send(*at, Some(s));
        }
        for id in self.sheets.keys() {
            spill::fence(&mut self.model, self.places[id].sheet, &doc.tables[id]);
        }
        self.sent = wanted;
        self.hidden.clear();
        self.evaluate();
    }

    /// Hide the filtered rows, so SUBTOTAL leaves them out; true when that
    /// changed and the workbook was calculated again.
    pub fn set_hidden(&mut self, hidden: &Hidden) -> bool {
        let mut want = BTreeSet::new();
        for (table, rows) in hidden {
            let Some(layout) = self.sheets.get(table) else { continue };
            let sheet = self.places[table].sheet;
            let at = layout.rows.iter().enumerate().filter(|(_, r)| rows.contains(r));
            want.extend(at.map(|(i, _)| (sheet, i as i32 + 1)));
        }
        if want == self.hidden {
            return false;
        }
        for &(sheet, row) in self.hidden.difference(&want) {
            // The sheet and row come from the current layout.
            let _ = self.model.set_row_hidden(sheet, row, false);
        }
        for &(sheet, row) in want.difference(&self.hidden) {
            let _ = self.model.set_row_hidden(sheet, row, true);
        }
        self.hidden = want;
        self.model.evaluate();
        true
    }

    /// Sheet index, row and column (1-based) of a cell.
    fn place(&self, at: CellAt) -> Option<(u32, i32, i32)> {
        let p = self.places.get(&at.table)?;
        Some((p.sheet, *p.rows.get(&at.row)?, *p.cols.get(&at.col)?))
    }

    /// What the engine holds for a cell.
    fn cell(&self, at: CellAt) -> Option<Cell> {
        let (sheet, row, col) = self.place(at)?;
        self.model.workbook.worksheet(sheet).ok()?.cell(row, col).as_deref().cloned()
    }

    fn send(&mut self, at: CellAt, s: Option<&Sent>) {
        let Some((sheet, row, col)) = self.place(at) else {
            return;
        };
        let m = &mut self.model;
        // Positions come from the current layout, so these calls cannot fail.
        let _ = match s {
            None => m.set_user_input(sheet, row, col, String::new()),
            Some(Sent::Number(n)) => m.update_cell_with_number(sheet, row, col, *n),
            Some(Sent::Text(t)) => m.update_cell_with_text(sheet, row, col, t),
            Some(Sent::Bool(b)) => m.update_cell_with_bool(sheet, row, col, *b),
            Some(Sent::Cut(f)) => m.set_user_input(sheet, row, col, f.clone()),
            Some(Sent::Formula(f, None)) => m.set_user_input(sheet, row, col, format!("={f}")),
            Some(Sent::Formula(f, Some(p))) => {
                let one = format!("=IF(ISNUMBER({f}),ROUND({f},{p}),{f})");
                let done = m.set_user_input(sheet, row, col, one);
                // The engine's ISNUMBER and ROUND take one value, so a result that can
                // be an array is rounded value by value.
                let array = m.workbook.worksheet(sheet).is_ok_and(|ws| {
                    matches!(ws.cell(row, col).as_deref(), Some(Cell::ArrayFormula { .. }))
                });
                if array {
                    let each = format!("=MAP({f},LAMBDA(_v,IF(ISNUMBER(_v),ROUND(_v,{p}),_v)))");
                    m.set_user_input(sheet, row, col, each)
                } else {
                    done
                }
            }
            Some(Sent::Unsupported(_)) => m.set_user_input(sheet, row, col, "=#N/IMPL!".into()),
        };
    }

    /// Whether a formula gives something else each time it is calculated.
    #[cfg(debug_assertions)]
    pub fn volatile(&self) -> bool {
        let moving = |f: &str| ["RAND", "NOW(", "TODAY("].iter().any(|n| f.to_ascii_uppercase().contains(n));
        self.sent.values().any(|s| matches!(s, Sent::Formula(f, _) if moving(f)))
    }

    /// The value of every formula cell and of every cell a formula fills, and
    /// which formula cell fills each of the latter.
    pub fn formula_values(&self) -> (HashMap<CellAt, Value>, HashMap<CellAt, CellAt>) {
        let (mut values, mut filled) = (HashMap::new(), HashMap::new());
        for (at, s) in &self.sent {
            match s {
                Sent::Formula(..) => {
                    let cell = self.cell(*at);
                    if let Some(Cell::ArrayFormula { r, .. }) = &cell
                        && *r != (1, 1)
                    {
                        self.fill(*at, *r, &mut values, &mut filled);
                    }
                    values.insert(*at, self.read(*at, cell));
                }
                Sent::Cut(_) | Sent::Unsupported(_) => {
                    values.insert(*at, self.read(*at, None));
                }
                _ => {}
            }
        }
        (values, filled)
    }

    /// The cells the formula at `anchor` fills: `width` by `height` from it.
    fn fill(
        &self,
        anchor: CellAt,
        (width, height): (i32, i32),
        values: &mut HashMap<CellAt, Value>,
        filled: &mut HashMap<CellAt, CellAt>,
    ) {
        let Some((sheet, row, col)) = self.place(anchor) else { return };
        let (Ok(ws), layout) = (self.model.workbook.worksheet(sheet), &self.sheets[&anchor.table]) else { return };
        for r in row..row + height {
            for c in col..col + width {
                let Some(Cell::SpillCell { v, .. }) = ws.cell(r, c).as_deref().cloned() else { continue };
                let (Some(&row), Some(&col)) = (layout.rows.get(r as usize - 1), layout.cols.get(c as usize - 1)) else {
                    continue;
                };
                let at = CellAt { table: anchor.table, row, col };
                let value = match v {
                    SpillValue::Number(n) => Value::Number(snap15(n)),
                    SpillValue::Text(t) => Value::Text(t),
                    SpillValue::Boolean(b) => Value::Bool(b),
                    SpillValue::Error(e) => {
                        Value::Error(CalcError { kind: kind(&e), origin: Some(anchor), message: String::new() })
                    }
                };
                values.insert(at, value);
                filled.insert(at, anchor);
            }
        }
    }

    /// Whether the engine treats the cell's formula as one that can fill cells.
    pub fn is_array(&self, at: CellAt) -> bool {
        matches!(self.cell(at), Some(Cell::ArrayFormula { .. }))
    }

    fn read(&self, at: CellAt, cell: Option<Cell>) -> Value {
        if matches!(self.sent.get(&at), Some(Sent::Cut(_))) {
            return Value::Error(CalcError { kind: ErrorKind::Syntax, origin: Some(at), message: CUT_MESSAGE.into() });
        }
        if let Some(Sent::Unsupported(name)) = self.sent.get(&at) {
            let message = format!("not supported yet: {name}");
            return Value::Error(CalcError { kind: ErrorKind::NotImplemented, origin: Some(at), message });
        }
        match &cell {
            Some(Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. }) => match v {
                FormulaValue::Number(n) => Value::Number(snap15(*n)),
                FormulaValue::Text(t) => Value::Text(t.clone()),
                FormulaValue::Boolean(b) => Value::Bool(*b),
                FormulaValue::Error { ei, d } => {
                    let origin = self.origin(&d.o);
                    let message = match origin.filter(|_| *ei == Error::SPILL) {
                        Some(o) => self.why_no_room(o).unwrap_or_else(|| d.m.clone()),
                        None => d.m.clone(),
                    };
                    Value::Error(CalcError { kind: kind(ei), origin, message })
                }
                FormulaValue::Unevaluated => Value::Error(CalcError {
                    kind: ErrorKind::Calc,
                    origin: Some(at),
                    message: "not calculated".into(),
                }),
            },
            Some(Cell::ErrorCell { ei, .. }) => {
                Value::Error(CalcError { kind: kind(ei), origin: Some(at), message: String::new() })
            }
            _ => Value::Text(String::new()),
        }
    }

    /// The note for a formula at `at` whose result does not fit.
    fn why_no_room(&self, at: CellAt) -> Option<String> {
        let (sheet, row, col) = self.place(at)?;
        Some(spill::why_no_room(self.model.workbook.worksheet(sheet).ok()?, self.seen.get(&at.table)?, row, col))
    }

    /// The cell an engine reference such as `Rates!C4` names.
    fn origin(&self, text: &str) -> Option<CellAt> {
        let (sheet, cell) = text.rsplit_once('!')?;
        let sheet = sheet.trim_matches('\'');
        let (&table, layout) = self.sheets.iter().find(|(_, l)| l.name == sheet)?;
        let (row, col) = parse_a1(cell)?;
        Some(CellAt { table, row: *layout.rows.get(row.checked_sub(1)?)?, col: *layout.cols.get(col.checked_sub(1)?)? })
    }
}

/// `C4` (with or without `$`) to 1-based (row, column).
fn parse_a1(s: &str) -> Option<(usize, usize)> {
    let s = s.replace('$', "");
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = s.split_at(split);
    if letters.is_empty() || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let col = letters.bytes().fold(0, |acc, b| acc * 26 + (b.to_ascii_uppercase() - b'A' + 1) as usize);
    Some((digits.parse().ok()?, col))
}

fn kind(e: &Error) -> ErrorKind {
    match e {
        Error::REF => ErrorKind::Ref,
        Error::NAME => ErrorKind::Name,
        Error::VALUE => ErrorKind::Value,
        Error::DIV => ErrorKind::Div0,
        Error::NA => ErrorKind::NA,
        Error::NUM => ErrorKind::Num,
        Error::ERROR => ErrorKind::Syntax,
        Error::NIMPL => ErrorKind::NotImplemented,
        Error::SPILL => ErrorKind::Spill,
        Error::CALC => ErrorKind::Calc,
        Error::CIRC => ErrorKind::Cycle,
        Error::NULL => ErrorKind::Null,
    }
}

/// What every non-blank cell of the computational tables should hold in the engine.
fn wanted(doc: &Document, layouts: &Sheets, today: Option<f64>) -> HashMap<CellAt, Sent> {
    let mut out = HashMap::new();
    for t in doc.tables.values().filter(|t| layouts.contains_key(&t.id)) {
        wanted_table(doc, t, layouts, today, &mut out);
    }
    out
}

/// The report date (P9-S7) as a serial number: TODAY() and NOW() give it, so a
/// report shows the same figures whenever it is opened or exported again.
fn report_serial(doc: &Document) -> Option<f64> {
    let (y, m, d) = ledger_model::dates::parse(doc.meta.report_date.as_deref()?)?;
    NaiveDate::from_ymd_opt(y, m, d).map(serial)
}

/// `TODAY()` and `NOW()` outside string literals replaced by `serial`.
pub(crate) fn fix_today(body: &str, serial: f64) -> String {
    let chars: Vec<char> = body.chars().collect();
    let mut out = String::with_capacity(body.len());
    let (mut i, mut in_str) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            in_str = !in_str;
        }
        if !in_str
            && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_' || chars[i - 1] == '.'))
            && let Some(end) = date_call(&chars, i)
        {
            out.push_str(&format!("{serial}"));
            i = end;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Where the call `TODAY()` or `NOW()` that starts at `i` ends.
fn date_call(chars: &[char], i: usize) -> Option<usize> {
    let word: String = chars[i..].iter().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '.')).collect();
    if !["TODAY", "NOW"].iter().any(|n| word.eq_ignore_ascii_case(n)) {
        return None;
    }
    let mut end = i + word.chars().count();
    for want in ['(', ')'] {
        while chars.get(end).is_some_and(|c| c.is_whitespace()) {
            end += 1;
        }
        if chars.get(end) != Some(&want) {
            return None;
        }
        end += 1;
    }
    Some(end)
}

/// Whether the table uses FORMULATEXT, so that it depends on what other tables
/// hold and not only on their values.
fn quotes_formulas(t: &Table) -> bool {
    t.cells.values().any(|c| matches!(&c.input, CellInput::Formula(f) if f.to_ascii_uppercase().contains("FORMULATEXT")))
}

/// Whether a formula of `t` refers to one of `tables`, given as `[t3!`.
fn names_any(doc: &Document, t: &Table, tables: &[String]) -> bool {
    t.cells.values().any(|c| match &c.input {
        CellInput::Formula(f) => {
            let f = expand_names(doc, f);
            tables.iter().any(|t| f.contains(t.as_str()))
        }
        _ => false,
    })
}

/// What a cell that is no formula sends; nothing when blank.
fn plain(input: &CellInput) -> Option<Sent> {
    match input {
        CellInput::Blank | CellInput::Formula(_) => None,
        CellInput::Number(n) => Some(Sent::Number(*n)),
        CellInput::Text(s) => Some(Sent::Text(s.clone())),
        CellInput::Bool(b) => Some(Sent::Bool(*b)),
        CellInput::Date(d) => Some(Sent::Number(serial(*d))),
    }
}

/// The cells that differ between `old` and `new`, when nothing else differs and
/// none of them held or holds a formula: then no other cell sends anything new.
fn plain_edits(old: &Table, new: &Table) -> Option<Vec<(RowId, ColId)>> {
    let Table { id, name, kind, rows, columns, header_rows, style, merges, cells } = new;
    let same = old.id == *id && old.name == *name && old.kind == *kind && old.rows == *rows && old.columns == *columns;
    if !same || old.header_rows != *header_rows || old.style != *style || old.merges != *merges || quotes_formulas(new) {
        return None;
    }
    let formula = |c: Option<&ledger_model::Cell>| c.is_some_and(|c| matches!(c.input, CellInput::Formula(_)));
    let mut out = vec![];
    let (mut a, mut b) = (old.cells.iter().peekable(), cells.iter().peekable());
    loop {
        let (key, was, is) = match (a.peek(), b.peek()) {
            (None, None) => return Some(out),
            (Some(&(k, v)), Some(&(l, w))) if k == l => {
                a.next();
                b.next();
                if v == w {
                    continue;
                }
                (*k, Some(v), Some(w))
            }
            (Some(&(k, v)), l) if l.is_none_or(|l| k < l.0) => {
                a.next();
                (*k, Some(v), None)
            }
            _ => {
                let (k, w) = b.next()?;
                (*k, None, Some(w))
            }
        };
        if formula(was) || formula(is) {
            return None;
        }
        out.push(key);
    }
}

/// What the non-blank cells of one computational table should hold.
fn wanted_table(doc: &Document, t: &Table, layouts: &Sheets, today: Option<f64>, out: &mut HashMap<CellAt, Sent>) {
    for (&(row, col), cell) in &t.cells {
        let sent = match &cell.input {
            CellInput::Formula(f) => {
                let format = cell.format.as_deref().or_else(|| {
                    t.columns.iter().find(|c| c.id == col).and_then(|c| c.format.as_deref())
                });
                let places = format.and_then(ledger_numfmt::fixed_places);
                match today {
                    Some(s) => engine_text(doc, t.id, &fix_today(f, s), layouts, places),
                    None => engine_text(doc, t.id, f, layouts, places),
                }
            }
            other => match plain(other) {
                Some(s) => s,
                None => continue,
            },
        };
        out.insert(CellAt { table: t.id, row, col }, sent);
    }
}

/// A stored formula as IronCalc reads it: `SUM(B2:B5)*'Rates'!C1`. In a cell with
/// fixed decimals a number result is rounded to them (text and errors pass).
/// A formula IronCalc would read only in part becomes `Sent::Cut`.
fn engine_text(doc: &Document, own: TableId, stored: &str, layouts: &Sheets, places: Option<i32>) -> Sent {
    let stored = &expand_names(doc, stored);
    if let Some(name) = unsupported_in(stored) {
        return Sent::Unsupported(name);
    }
    let shown = |r: &Ref| {
        let table = r.table.unwrap_or(own);
        match &doc.tables.get(&table)?.cell(r.start.0, r.start.1)?.input {
            CellInput::Formula(f) => Some(to_a1(doc, table, f)),
            _ => None,
        }
    };
    let Some(stored) = rewrite(stored, &Context { own, sheets: layouts, shown: &shown }) else {
        return Sent::Unsupported("AGGREGATE with a calculated function number or option");
    };
    let body = map_refs(&stored, |r| {
        let tid = r.table.unwrap_or(own);
        let Some(Layout { name, rows, cols, body }) = layouts.get(&tid) else {
            return REF_ERROR.into();
        };
        match cells_at(rows, cols, body.clone(), r) {
            // No sheet name in the own table, as typed: FORMULATEXT shows it.
            Some(range) if tid == own => range,
            Some(range) => format!("'{name}'!{range}"),
            None => REF_ERROR.into(),
        }
    });
    let body = body.trim().trim_start_matches('=');
    let sheets: Vec<String> = layouts.values().map(|l| l.name.clone()).collect();
    if is_cut(body, &sheets) {
        return Sent::Cut(format!("=({body})"));
    }
    Sent::Formula(body.to_string(), places)
}

#[cfg(test)]
mod today_tests {
    use super::fix_today;

    #[test]
    fn today_and_now_become_the_report_date_outside_strings() {
        assert_eq!(fix_today("=TODAY()-[r1c1]", 46022.0), "=46022-[r1c1]");
        assert_eq!(fix_today("=YEAR(now( ))", 1.0), "=YEAR(1)");
        assert_eq!(fix_today("=\"TODAY()\"&MYTODAY()", 1.0), "=\"TODAY()\"&MYTODAY()");
    }
}
