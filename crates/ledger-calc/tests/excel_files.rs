//! P11-S2/S3: workbooks saved by real Excel hold Excel's own result for every
//! formula. Each sheet becomes a Ledger table and the results are compared.
//! The workbooks are IronCalc's own test files (`tests/excel/`, MIT or
//! Apache-2.0, saved by Excel). Results that fill cells are compared cell by cell
//! (P11-S4); old {array formulas} are not, as Ledger has only the kind that spills.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ironcalc::base::cell::CellValue;
use ironcalc::base::types::{ArrayKind, Cell as Stored, FormulaValue, SpillValue};
use ironcalc::import::load_from_xlsx;
use ledger_calc::{Calc, Value};
use ledger_model::formula::from_a1;
use ledger_model::*;

/// Sheets larger than this are not test sheets.
const MAX_CELLS: usize = 100_000;

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else if p.extension().is_some_and(|x| x == "xlsx") {
            out.push(p);
        }
    }
}

struct Sheet {
    table: TableId,
    /// 0-based (row, column, formula with `=`, Excel's result).
    formulas: Vec<(usize, usize, String, Want)>,
}

/// Excel's cached result of a formula.
#[derive(Debug, Clone)]
enum Want {
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
}

fn set(doc: &mut Document, table: TableId, r: usize, c: usize, cell: CellInput) {
    let t = &doc.tables[&table];
    let (row, col) = (t.rows[r], t.columns[c].id);
    Command::SetCell { table, row, col, cell: Some(Cell::new(cell)) }.apply(doc).unwrap();
}

/// An error typed as a value: the formula that gives it.
fn error_input(code: &str) -> CellInput {
    CellInput::Formula(match code {
        "#DIV/0!" => "=1/0".into(),
        "#N/A" => "=NA()".into(),
        "#NUM!" => "=SQRT(-1)".into(),
        "#VALUE!" => "=1+\"a\"".into(),
        code => format!("={code}"),
    })
}

fn replace_any_case(text: &mut String, from: &str, to: &str) {
    while let Some(i) = text.to_ascii_lowercase().find(&from.to_ascii_lowercase()) {
        text.replace_range(i..i + from.len(), to);
    }
}

/// The furthest row and column (1-based) a formula's A1 references name.
fn reach(f: &str) -> (usize, usize) {
    let mut max = (1, 1);
    let chars: Vec<char> = f.chars().collect();
    let mut i = 0;
    let mut quoted = false;
    while i < chars.len() {
        let c = chars[i];
        quoted ^= c == '"';
        if quoted || !(c.is_ascii_alphanumeric() || c == '$' || c == '_' || c == '.') {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '$' | '_' | '.')) {
            i += 1;
        }
        let word: String = chars[start..i].iter().filter(|c| **c != '$').collect();
        let letters = word.chars().take_while(char::is_ascii_alphabetic).count();
        let row = word[letters..].parse::<usize>();
        if let (1..=2, Ok(row), false) = (letters, row, chars.get(i) == Some(&'(')) {
            let col = word[..letters].bytes().fold(0, |a, b| a * 26 + (b.to_ascii_uppercase() - b'A' + 1) as usize);
            max = (max.0.max(row.min(2000)), max.1.max(col.min(200)));
        }
    }
    max
}

/// The workbook as a Ledger document, one table per sheet, and the number of
/// old {array formulas} left out.
fn load(path: &Path) -> Option<(Document, Vec<Sheet>, usize)> {
    let model = load_from_xlsx(path.to_str()?, "en", "UTC", "en").ok()?;
    let names: Vec<String> = model.workbook.worksheets.iter().map(|w| w.get_name()).collect();
    let cells = model.get_all_cells();
    // Excel reads a cell past the used range as blank; a Ledger table ends, so
    // each table is made as large as any formula of the workbook reaches.
    let mut far = (1, 1);
    for c in &cells {
        if let Ok(Some(f)) = model.get_cell_formula(c.index, c.row, c.column) {
            let at = reach(&f);
            far = (far.0.max(at.0), far.1.max(at.1));
        }
    }
    let mut doc = Document::default();
    let mut ids = Vec::new();
    for n in 0..names.len() {
        let used = cells.iter().filter(|c| c.index as usize == n);
        let (rows, cols) = used.fold(far, |a, c| (a.0.max(c.row as usize), a.1.max(c.column as usize)));
        let (rows, cols) = if rows * cols > MAX_CELLS { (1, 1) } else { (rows, cols) };
        let id = doc.ids.table();
        let t = Table {
            id,
            // Ledger's table names are words: sheet n becomes `Sn`, in formulas too.
            name: format!("S{n}"),
            kind: TableKind::Computational,
            rows: (0..rows).map(|_| doc.ids.row()).collect(),
            columns: (0..cols).map(|_| Column::new(doc.ids.col())).collect(),
            header_rows: 0,
            style: TableStyle::default(),
            merges: vec![],
            cells: Default::default(),
        };
        let block = doc.ids.block();
        Command::AddTable { index: doc.blocks.len(), block, table: t }.apply(&mut doc).unwrap();
        ids.push(id);
    }
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(names[*i].len()));
    let mut sheets: Vec<Sheet> = ids.iter().map(|id| Sheet { table: *id, formulas: Vec::new() }).collect();
    let mut arrays = 0;
    for at in &cells {
        let n = at.index as usize;
        let (table, r, c) = (ids[n], at.row as usize - 1, at.column as usize - 1);
        if r >= doc.tables[&table].rows.len() || c >= doc.tables[&table].columns.len() {
            continue;
        }
        let ws = model.workbook.worksheet(at.index).ok()?;
        let cell = ws.cell(at.row, at.column)?;
        let spills = |c: &Stored| matches!(c, Stored::ArrayFormula { kind: ArrayKind::Dynamic, .. });
        if let Stored::SpillCell { a, v, .. } = cell.as_ref()
            && ws.cell(a.0, a.1).as_deref().is_some_and(spills)
        {
            let want = match v {
                SpillValue::Number(n) => Want::Number(*n),
                SpillValue::Text(t) => Want::Text(t.clone()),
                SpillValue::Boolean(b) => Want::Bool(*b),
                SpillValue::Error(e) => Want::Error(e.to_string()),
            };
            let from = model.get_cell_formula(at.index, a.0, a.1).ok()??;
            sheets[n].formulas.push((r, c, format!("filled by {from}"), want));
            continue;
        }
        let want = match cell.as_ref() {
            Stored::CellFormula { v, .. } | Stored::ArrayFormula { v, kind: ArrayKind::Dynamic, .. } => Some(match v {
                FormulaValue::Number(n) => Want::Number(*n),
                FormulaValue::Text(t) => Want::Text(t.clone()),
                FormulaValue::Boolean(b) => Want::Bool(*b),
                FormulaValue::Error { ei, .. } => Want::Error(ei.to_string()),
                FormulaValue::Unevaluated => continue,
            }),
            // Excel's own result stands in, so cells that use it can be checked.
            Stored::ArrayFormula { v, .. } => {
                arrays += 1;
                let input = match v {
                    FormulaValue::Number(n) => CellInput::Number(*n),
                    FormulaValue::Text(t) => CellInput::Text(t.clone()),
                    FormulaValue::Boolean(b) => CellInput::Bool(*b),
                    FormulaValue::Error { ei, .. } => error_input(&ei.to_string()),
                    FormulaValue::Unevaluated => continue,
                };
                set(&mut doc, table, r, c, input);
                continue;
            }
            _ => None,
        };
        if let Some(want) = want {
            let formula = model.get_cell_formula(at.index, at.row, at.column).ok()??;
            let mut text = formula.clone();
            for &m in &order {
                replace_any_case(&mut text, &format!("'{}'!", names[m].replace('\'', "''")), &format!("S{m}!"));
                replace_any_case(&mut text, &format!("{}!", names[m]), &format!("S{m}!"));
            }
            let stored = from_a1(&doc, table, &text);
            set(&mut doc, table, r, c, CellInput::Formula(stored));
            sheets[n].formulas.push((r, c, formula, want));
            continue;
        }
        let input = match model.get_cell_value_by_index(at.index, at.row, at.column).ok()? {
            CellValue::None => continue,
            CellValue::Number(n) => CellInput::Number(n),
            CellValue::Boolean(b) => CellInput::Bool(b),
            CellValue::String(s) if matches!(cell.as_ref(), Stored::ErrorCell { .. }) => error_input(&s),
            CellValue::String(s) => CellInput::Text(s),
        };
        set(&mut doc, table, r, c, input);
    }
    Some((doc, sheets, arrays))
}

/// Bessel functions and tangents near a pole agree to about seven figures;
/// everything else to eight or better.
fn close(a: f64, b: f64) -> bool {
    let size = a.abs().max(b.abs());
    let relative = if size > 1e9 { 1e-7 } else { 1e-8 };
    (a - b).abs() <= relative * size.max(1.0)
}

/// None when Ledger agrees with Excel, else what it gave.
fn differs(got: Option<&Value>, want: &Want) -> Option<String> {
    let same = match (got, want) {
        (Some(Value::Number(n)), Want::Number(w)) => close(*n, *w),
        (Some(Value::Text(s)), Want::Text(w)) => s == w,
        (Some(Value::Bool(b)), Want::Bool(w)) => b == w,
        (Some(Value::Error(e)), Want::Error(w)) => e.kind.code() == w,
        _ => false,
    };
    (!same).then(|| match got {
        Some(Value::Error(e)) => format!("{} {}", e.kind.code(), e.message),
        v => format!("{v:?}"),
    })
}

/// Each differing cell: `file\tsheet!cell\tformula`, with what Excel and Ledger gave.
fn run() -> (usize, BTreeMap<String, String>) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/excel");
    let mut paths = Vec::new();
    files(&root, &mut paths);
    paths.sort();
    let (mut total, mut out) = (0, BTreeMap::new());
    for path in paths {
        let file = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let Some((doc, sheets, _)) = load(&path) else {
            out.insert(format!("{file}\t-\t-"), "cannot be read".into());
            continue;
        };
        let calc = Calc::new(&doc);
        let loose = file.ends_with("BESSEL.xlsx");
        for sheet in sheets {
            let t = &doc.tables[&sheet.table];
            for (r, c, f, want) in &sheet.formulas {
                // The clock and random numbers cannot repeat Excel's.
                if ["NOW(", "TODAY(", "RAND(", "RANDBETWEEN(", "RANDARRAY("].iter().any(|v| f.to_ascii_uppercase().contains(v)) {
                    continue;
                }
                total += 1;
                let got = calc.value(t.id, t.rows[*r], t.columns[*c].id);
                if let (true, Some(Value::Number(n)), Want::Number(w)) = (loose, got, want)
                    && (n - w).abs() <= 1e-5 * w.abs().max(1.0)
                {
                    continue;
                }
                if let Some(got) = differs(got, want) {
                    let cell = ledger_model::formula::cell_name(*r, *c);
                    out.insert(format!("{file}\t{}!{cell}\t{f}", t.name), format!("Excel {want:?}, Ledger {got}"));
                }
            }
        }
    }
    (total, out)
}

/// Every result Excel saved is what Ledger calculates, but for the cells listed
/// in `tests/excel/differences.tsv` (`UPDATE_DIFFERENCES=1` rewrites it).
#[test]
fn results_match_excel() {
    let (total, out) = run();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/excel/differences.tsv");
    if std::env::var_os("UPDATE_DIFFERENCES").is_some() {
        let lines: Vec<String> = out.keys().cloned().collect();
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    }
    let known: BTreeSet<String> = std::fs::read_to_string(&path).unwrap_or_default().lines().map(String::from).collect();
    let new: Vec<String> = out.iter().filter(|(k, _)| !known.contains(*k)).map(|(k, v)| format!("{k}\t{v}")).collect();
    let gone: Vec<&String> = known.iter().filter(|k| !out.contains_key(*k)).collect();
    assert!(total > 60_000, "only {total} formulas were compared");
    assert!(new.is_empty(), "{} results no longer match Excel:\n{}", new.len(), new.join("\n"));
    assert!(gone.is_empty(), "these now match, take them out of differences.tsv: {gone:?}");
}
