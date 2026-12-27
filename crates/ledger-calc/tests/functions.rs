//! The function coverage suite (P11-S1): every example runs through Ledger's
//! tables, and `docs/FUNCTIONS.md` matches what the engine has. Cases are in
//! `tests/functions/*.txt`; figures are made up or Microsoft's own examples.
//!
//! A case is one line: `NAME | data | formula | expected`.
//! `data` fills columns from row 1 (`A=1,2,3; B="x",TRUE`), and may be empty.
//! `expected` is a number (compared to the decimals written), `"text"`,
//! `TRUE`, `FALSE` or an error code such as `#N/A`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use ledger_calc::catalog::{self, Status};
use ledger_calc::{Calc, ErrorKind, Value};
use ledger_model::formula::from_a1;
use ledger_model::*;

/// Volatile, or needing something a test cell cannot give.
const NO_CASE: &[&str] = &[
    "NOW", "TODAY", "RAND", "RANDARRAY", "RANDBETWEEN", "HYPERLINK", "INFO", "FORECAST.ETS",
    "FORECAST.ETS.CONFINT", "FORECAST.ETS.SEASONALITY", "FORECAST.ETS.STAT",
];

const ROWS: usize = 40;
const COLS: usize = 12;

struct Case {
    at: String,
    name: String,
    data: Vec<(usize, usize, String)>,
    formula: String,
    expected: String,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Split at `sep` outside double quotes, brackets and array braces.
fn split(s: &str, sep: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let (mut quoted, mut braces) = (false, 0);
    for c in s.chars() {
        quoted ^= c == '"';
        match c {
            '{' | '(' if !quoted => braces += 1,
            '}' | ')' if !quoted => braces -= 1,
            _ => {}
        }
        if c == sep && !quoted && braces == 0 {
            out.push(String::new());
        } else {
            out.last_mut().expect("never empty").push(c);
        }
    }
    out.iter().map(|p| p.trim().to_string()).collect()
}

fn cases() -> Vec<Case> {
    let mut files: Vec<_> = fs::read_dir(root().join("tests/functions")).unwrap().map(|e| e.unwrap().path()).collect();
    files.retain(|f| f.extension().is_some_and(|x| x == "txt"));
    files.sort();
    let mut out = Vec::new();
    for file in files {
        for (i, line) in fs::read_to_string(&file).unwrap().lines().enumerate() {
            if line.is_empty() || line.starts_with("# ") {
                continue;
            }
            let at = format!("{}:{}", file.file_name().unwrap().to_string_lossy(), i + 1);
            // A formula may hold `|` only inside quotes, which `split` keeps.
            let parts = split(line, '|');
            assert_eq!(parts.len(), 4, "{at}: a case has four parts");
            let mut data = Vec::new();
            for column in split(&parts[1], ';').iter().filter(|c| !c.is_empty()) {
                let (letter, values) = column.split_once('=').unwrap_or_else(|| panic!("{at}: {column}"));
                let c = (letter.trim().as_bytes()[0] - b'A') as usize;
                for (r, v) in split(values, ',').into_iter().enumerate() {
                    data.push((r, c, v));
                }
            }
            out.push(Case { at, name: parts[0].clone(), data, formula: parts[2].clone(), expected: parts[3].clone() });
        }
    }
    out
}

fn input(doc: &Document, t: TableId, text: &str) -> CellInput {
    if text.starts_with('=') {
        CellInput::Formula(from_a1(doc, t, text))
    } else if let Some(s) = text.strip_prefix('"') {
        CellInput::Text(s.trim_end_matches('"').into())
    } else if text == "TRUE" || text == "FALSE" {
        CellInput::Bool(text == "TRUE")
    } else if text.is_empty() {
        CellInput::Blank
    } else {
        CellInput::Number(text.parse().unwrap_or_else(|_| panic!("not a value: {text}")))
    }
}

/// Rows and columns after the formula's cell, for a result of several values.
const ROOM: usize = 20;

/// The value of the case's formula, placed after the data's last row and column.
fn run(case: &Case) -> Value {
    let mut doc = Document::default();
    let id = doc.ids.table();
    let t = Table {
        id,
        name: "Data".into(),
        kind: TableKind::Computational,
        rows: (0..ROWS + ROOM).map(|_| doc.ids.row()).collect(),
        columns: (0..COLS + ROOM).map(|_| Column::new(doc.ids.col())).collect(),
        header_rows: 0,
        style: TableStyle::default(),
        merges: vec![],
        cells: Default::default(),
    };
    let block = doc.ids.block();
    Command::AddTable { index: doc.blocks.len(), block, table: t }.apply(&mut doc).unwrap();
    let (last_row, last_col) = (doc.tables[&id].rows[ROWS - 1], doc.tables[&id].columns[COLS - 1].id);
    let mut set = |r: usize, c: usize, text: &str| {
        let cell = Some(Cell::new(input(&doc, id, text)));
        let (row, col) = (doc.tables[&id].rows[r], doc.tables[&id].columns[c].id);
        Command::SetCell { table: id, row, col, cell }.apply(&mut doc).unwrap();
    };
    for (r, c, v) in &case.data {
        set(*r, *c, v);
    }
    set(ROWS - 1, COLS - 1, &case.formula);
    Calc::new(&doc).value(id, last_row, last_col).cloned().expect("a formula has a value")
}

fn matches(value: &Value, expected: &str) -> bool {
    match value {
        Value::Error(e) => e.kind.code() == expected,
        Value::Bool(b) => expected == if *b { "TRUE" } else { "FALSE" },
        // Excel's pages do not mark text results (`BASE` gives "111"), and lose
        // the spaces at either end.
        Value::Text(s) => match expected.strip_prefix('"').and_then(|e| e.strip_suffix('"')) {
            Some(text) => text.trim() == s.trim(),
            None => expected == s.replace(',', ""),
        },
        Value::Number(n) => expected.parse::<f64>().is_ok_and(|want| {
            let (mantissa, exp) = expected.split_once(['e', 'E']).unwrap_or((expected, "0"));
            let places = mantissa.split_once('.').map_or(0, |(_, d)| d.len()) as i32 - exp.parse::<i32>().unwrap();
            // Half a unit of the last place written; a whole one for long
            // decimals, which some pages cut off instead of rounding.
            let unit = if places >= 6 { 1.0 } else { 0.5001 };
            let tolerance = if places == 0 { want.abs() * 1e-12 + 1e-9 } else { unit * 10f64.powi(-places) };
            (n - want).abs() <= tolerance
        }),
    }
}

/// The cases Ledger is known not to match: `kind | NAME formula | reason` in
/// `differences.tsv`. `ledger` is a real gap; `page` is a slip on Microsoft's
/// page or in taking its example over.
fn differences() -> Vec<(String, String, String)> {
    let text = fs::read_to_string(root().join("tests/functions/differences.tsv")).unwrap();
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut p = l.split('\t').map(str::to_string);
            let mut next = || p.next().unwrap_or_else(|| panic!("three columns: {l}"));
            (next(), next(), next())
        })
        .collect()
}

/// Function name to what differs, for `docs/FUNCTIONS.md`.
fn notes() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (kind, key, reason) in differences() {
        if kind == "ledger" {
            let name = key.split(' ').next().expect("a name").to_string();
            out.entry(name).or_insert(reason);
        }
    }
    out
}

#[test]
fn examples_give_excels_results() {
    let cases = cases();
    let known: BTreeSet<String> = differences().into_iter().map(|d| d.1).collect();
    let supported: BTreeSet<&str> = catalog::functions()
        .filter(|(f, n)| catalog::status(f, n) == Status::Supported)
        .map(|(_, n)| n)
        .collect();
    let without: Vec<&str> = supported
        .iter()
        .copied()
        .filter(|n| !NO_CASE.contains(n) && !cases.iter().any(|c| c.name == *n))
        .collect();
    assert!(without.is_empty(), "no case for {without:?}");
    let mut failures = Vec::new();
    let mut seen = BTreeSet::new();
    for case in cases.iter().filter(|c| supported.contains(c.name.as_str())) {
        let value = run(case);
        let key = format!("{} {}", case.name, case.formula);
        let listed = known.contains(&key);
        if !matches(&value, &case.expected) && listed {
            seen.insert(key);
        } else if !matches(&value, &case.expected) {
            let got = match &value {
                Value::Error(e) => format!("{} {}", e.kind.code(), e.message),
                v => format!("{v:?}"),
            };
            failures.push(format!("{} {} {}: expected {}, got {got}", case.at, case.name, case.formula, case.expected));
        }
    }
    assert!(failures.is_empty(), "{} of {} failed\n{}", failures.len(), cases.len(), failures.join("\n"));
    let stale: Vec<&String> = known.difference(&seen).collect();
    assert!(stale.is_empty(), "these now match Excel, take them out of differences.tsv: {stale:?}");
}

#[test]
fn the_list_holds_every_engine_function_once() {
    let mut names: Vec<&str> = catalog::functions().map(|(_, n)| n).collect();
    let supported = catalog::functions().filter(|(f, n)| catalog::status(f, n) == Status::Supported).count();
    let total = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), total, "a name is listed twice");
    // IronCalc 0.9.1 has 497 functions; an upgrade changes this on purpose.
    assert_eq!(supported, 498); // 497 of the engine's, and AGGREGATE
}

#[test]
fn a_missing_function_is_named_and_spreads_to_its_users() {
    let case = Case {
        at: String::new(),
        name: String::new(),
        data: vec![(0, 0, "=GROUPBY(B1,B2,SUM)".into())],
        formula: "=A1+1".into(),
        expected: String::new(),
    };
    let Value::Error(e) = run(&case) else { panic!("expected an error") };
    assert_eq!(e.kind, ErrorKind::NotImplemented);
    let direct = Case { formula: "=GROUPBY(B1,B2,SUM)".into(), data: vec![], ..case };
    let Value::Error(e) = run(&direct) else { panic!("expected an error") };
    assert_eq!(e.message, "not supported yet: GROUPBY");
}

#[test]
fn functions_md_is_current() {
    let path = root().join("../../docs/FUNCTIONS.md");
    let want = catalog::markdown(&notes());
    if std::env::var_os("UPDATE_DOCS").is_some() {
        fs::write(&path, &want).unwrap();
    }
    let have = fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(have == want, "docs/FUNCTIONS.md is stale: run with UPDATE_DOCS=1");
}
