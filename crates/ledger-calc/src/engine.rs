//! The IronCalc side: sheets named by table id, cells placed by display
//! position, formulas rewritten from ids to `'t_3'!B4` text when they are sent.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use ironcalc_base::Model;
use ironcalc_base::expressions::token::Error;
use ironcalc_base::types::{Cell, FormulaValue};
use ledger_model::formula::{REF_ERROR, map_refs, range_at};
use ledger_model::{CellInput, ColId, Document, RowId, Table, TableId, TableKind};

use crate::catalog::unsupported_in;
use crate::partial::{CUT_MESSAGE, is_cut};
use crate::rewrite::rewrite;
use crate::{CalcError, CellAt, ErrorKind, Value, snap15};

/// What was last sent to the engine for one cell.
#[derive(Debug, Clone, PartialEq)]
enum Sent {
    Number(f64),
    Text(String),
    Bool(bool),
    /// Engine formula text, with references as positions and the ROUND wrapper.
    Formula(String),
    /// A formula IronCalc would read only in part (`partial`), sent wrapped in
    /// parentheses so that it is a syntax error, also for the cells that use it.
    Cut(String),
    /// Calls an Excel function Ledger does not have: sent as the engine's
    /// "not implemented" error, so the cells that use it show it too.
    Unsupported(&'static str),
}

/// A table's rows and columns in display order: its sheet's layout.
type Layout = (Vec<RowId>, Vec<ColId>);

pub(crate) struct Engine {
    model: Model<'static>,
    /// Sheet index and layout of each computational table, in table id order.
    sheets: BTreeMap<TableId, (u32, Layout)>,
    sent: HashMap<CellAt, Sent>,
    /// Each computational table as last synced: an unchanged table is skipped (P8-S2).
    seen: HashMap<TableId, Table>,
    /// The report date's serial number, which TODAY() and NOW() give (P9-S7).
    today: Option<f64>,
}

fn new_model() -> Model<'static> {
    Model::new_empty("ledger", "en", "UTC", "en").expect("IronCalc's built-in locale")
}

fn sheet_name(t: TableId) -> String {
    format!("t_{}", t.0)
}

/// Excel's serial number of a date: days since 1899-12-30.
pub fn serial(d: NaiveDate) -> f64 {
    let base = NaiveDate::from_ymd_opt(1899, 12, 30).expect("valid date");
    (d - base).num_days() as f64
}

impl Engine {
    pub fn new() -> Self {
        Self { model: new_model(), sheets: BTreeMap::new(), sent: HashMap::new(), seen: HashMap::new(), today: None }
    }

    /// Bring the engine in line with `doc`; true if anything was sent.
    pub fn sync(&mut self, doc: &Document) -> bool {
        let layouts: BTreeMap<TableId, Layout> = doc
            .tables
            .values()
            .filter(|t| t.kind == TableKind::Computational)
            .map(|t| (t.id, (t.rows.clone(), t.columns.iter().map(|c| c.id).collect())))
            .collect();
        let same_layout = layouts.len() == self.sheets.len()
            && layouts.iter().zip(&self.sheets).all(|((a, la), (b, (_, lb)))| a == b && la == lb);
        let today = report_serial(doc);
        if !same_layout || today != self.today {
            self.today = today;
            let wanted = wanted(doc, &layouts, today);
            self.reload(layouts, wanted);
            self.remember(doc);
            return true;
        }
        // Same layout: a table's cells depend only on itself and the layouts, so
        // only the tables that changed since the last sync are looked at.
        let mut changed = false;
        for t in doc.tables.values().filter(|t| layouts.contains_key(&t.id)) {
            if self.seen.get(&t.id) == Some(t) {
                continue;
            }
            // FORMULATEXT shows table names, so a rename changes what is read.
            changed |= self.seen.get(&t.id).is_some_and(|old| old.name != t.name);
            let mut want = HashMap::new();
            wanted_table(t, &layouts, today, &mut want);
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
            self.seen.insert(t.id, t.clone());
        }
        if changed {
            self.model.evaluate();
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

    /// Start a new workbook with every table and cell.
    fn reload(&mut self, layouts: BTreeMap<TableId, Layout>, wanted: HashMap<CellAt, Sent>) {
        self.model = new_model();
        self.sheets.clear();
        for (i, (tid, layout)) in layouts.into_iter().enumerate() {
            let name = sheet_name(tid);
            let ok = if i == 0 { self.model.rename_sheet("Sheet1", &name) } else { self.model.add_sheet(&name) };
            ok.expect("sheet names are unique");
            self.sheets.insert(tid, (i as u32, layout));
        }
        for (at, s) in &wanted {
            self.send(*at, Some(s));
        }
        self.sent = wanted;
        self.model.evaluate();
    }

    /// Sheet index, row and column (1-based) of a cell.
    fn place(&self, at: CellAt) -> Option<(u32, i32, i32)> {
        let (sheet, (rows, cols)) = self.sheets.get(&at.table)?;
        let r = rows.iter().position(|r| *r == at.row)?;
        let c = cols.iter().position(|c| *c == at.col)?;
        Some((*sheet, r as i32 + 1, c as i32 + 1))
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
            Some(Sent::Formula(f) | Sent::Cut(f)) => m.set_user_input(sheet, row, col, f.clone()),
            Some(Sent::Unsupported(_)) => m.set_user_input(sheet, row, col, "=#N/IMPL!".into()),
        };
    }

    /// The value of every formula cell.
    pub fn formula_values(&self) -> HashMap<CellAt, Value> {
        self.sent
            .iter()
            .filter(|(_, s)| matches!(s, Sent::Formula(_) | Sent::Cut(_) | Sent::Unsupported(_)))
            .map(|(at, _)| (*at, self.read(*at)))
            .collect()
    }

    fn read(&self, at: CellAt) -> Value {
        if matches!(self.sent.get(&at), Some(Sent::Cut(_))) {
            return Value::Error(CalcError { kind: ErrorKind::Syntax, origin: Some(at), message: CUT_MESSAGE.into() });
        }
        if let Some(Sent::Unsupported(name)) = self.sent.get(&at) {
            let message = format!("not supported yet: {name}");
            return Value::Error(CalcError { kind: ErrorKind::NotImplemented, origin: Some(at), message });
        }
        let Some((sheet, row, col)) = self.place(at) else {
            return Value::Text(String::new());
        };
        let Ok(ws) = self.model.workbook.worksheet(sheet) else {
            return Value::Text(String::new());
        };
        let cell = ws.cell(row, col);
        match cell.as_deref() {
            Some(Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. }) => match v {
                FormulaValue::Number(n) => Value::Number(snap15(*n)),
                FormulaValue::Text(t) => Value::Text(self.named(at, t)),
                FormulaValue::Boolean(b) => Value::Bool(*b),
                FormulaValue::Error { ei, d } => Value::Error(CalcError {
                    kind: kind(ei),
                    origin: self.origin(&d.o),
                    message: d.m.clone(),
                }),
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

    /// `t` with the engine's sheet names put back to table names, when the
    /// formula can show them (FORMULATEXT).
    fn named(&self, at: CellAt, t: &str) -> String {
        let shows = matches!(self.sent.get(&at), Some(Sent::Formula(f)) if f.to_ascii_uppercase().contains("FORMULATEXT"));
        if !shows {
            return t.to_string();
        }
        self.seen.values().fold(t.to_string(), |text, table| {
            let (sheet, name) = (sheet_name(table.id), format!("{}!", ledger_model::formula::sheet_name(&table.name)));
            text.replace(&format!("'{sheet}'!"), &name).replace(&format!("{sheet}!"), &name)
        })
    }

    /// The cell an engine reference such as `t_3!C4` names.
    fn origin(&self, text: &str) -> Option<CellAt> {
        let (sheet, cell) = text.rsplit_once('!')?;
        let table = TableId(sheet.trim_matches('\'').strip_prefix("t_")?.parse().ok()?);
        let (row, col) = parse_a1(cell)?;
        let (_, (rows, cols)) = self.sheets.get(&table)?;
        Some(CellAt { table, row: *rows.get(row.checked_sub(1)?)?, col: *cols.get(col.checked_sub(1)?)? })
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
fn wanted(doc: &Document, layouts: &BTreeMap<TableId, Layout>, today: Option<f64>) -> HashMap<CellAt, Sent> {
    let mut out = HashMap::new();
    for t in doc.tables.values().filter(|t| layouts.contains_key(&t.id)) {
        wanted_table(t, layouts, today, &mut out);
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
        if !in_str && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_' || chars[i - 1] == '.')) {
            let rest: String = chars[i..chars.len().min(i + 7)].iter().collect::<String>().to_ascii_uppercase();
            if let Some(n) = ["TODAY()", "NOW()"].iter().find(|t| rest.starts_with(**t)).map(|t| t.len()) {
                out.push_str(&format!("{serial}"));
                i += n;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// What the non-blank cells of one computational table should hold.
fn wanted_table(t: &Table, layouts: &BTreeMap<TableId, Layout>, today: Option<f64>, out: &mut HashMap<CellAt, Sent>) {
    for (&(row, col), cell) in &t.cells {
        let sent = match &cell.input {
            CellInput::Blank => continue,
            CellInput::Number(n) => Sent::Number(*n),
            CellInput::Text(s) => Sent::Text(s.clone()),
            CellInput::Bool(b) => Sent::Bool(*b),
            CellInput::Date(d) => Sent::Number(serial(*d)),
            CellInput::Formula(f) => {
                let format = cell.format.as_deref().or_else(|| {
                    t.columns.iter().find(|c| c.id == col).and_then(|c| c.format.as_deref())
                });
                let places = format.and_then(ledger_numfmt::fixed_places);
                match today {
                    Some(s) => engine_text(t.id, &fix_today(f, s), layouts, places),
                    None => engine_text(t.id, f, layouts, places),
                }
            }
        };
        out.insert(CellAt { table: t.id, row, col }, sent);
    }
}

/// A stored formula as IronCalc reads it: `=SUM(B2:B5)*'t_3'!C1`. In a cell with
/// fixed decimals a number result is rounded to them (text and errors pass).
/// A formula IronCalc would read only in part becomes `Sent::Cut`.
fn engine_text(own: TableId, stored: &str, layouts: &BTreeMap<TableId, Layout>, places: Option<i32>) -> Sent {
    if let Some(name) = unsupported_in(stored) {
        return Sent::Unsupported(name);
    }
    let Some(stored) = rewrite(stored) else {
        return Sent::Unsupported("AGGREGATE with a calculated function number or option");
    };
    let body = map_refs(&stored, |r| {
        let tid = r.table.unwrap_or(own);
        let Some((rows, cols)) = layouts.get(&tid) else {
            return REF_ERROR.into();
        };
        match range_at(rows, cols, r) {
            // No sheet name in the own table, as typed: FORMULATEXT shows it.
            Some(range) if tid == own => range,
            Some(range) => format!("'{}'!{range}", sheet_name(tid)),
            None => REF_ERROR.into(),
        }
    });
    let body = body.trim().trim_start_matches('=');
    let sheets: Vec<String> = layouts.keys().map(|t| sheet_name(*t)).collect();
    if is_cut(body, &sheets) {
        return Sent::Cut(format!("=({body})"));
    }
    Sent::Formula(match places {
        Some(p) => format!("=IF(ISNUMBER({body}),ROUND({body},{p}),{body})"),
        None => format!("={body}"),
    })
}

#[cfg(test)]
mod today_tests {
    use super::fix_today;

    #[test]
    fn today_and_now_become_the_report_date_outside_strings() {
        assert_eq!(fix_today("=TODAY()-[r1c1]", 46022.0), "=46022-[r1c1]");
        assert_eq!(fix_today("=YEAR(now())", 1.0), "=YEAR(1)");
        assert_eq!(fix_today("=\"TODAY()\"&MYTODAY()", 1.0), "=\"TODAY()\"&MYTODAY()");
    }
}
