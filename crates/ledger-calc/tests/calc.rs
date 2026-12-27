//! The engine adapter: totals, blank vs zero, rounding (D3), references by id.
//! Expected values are worked out by hand; all figures are made up.

use ledger_calc::{Calc, ErrorKind, Value};
use ledger_model::formula::from_a1;
use ledger_model::*;

/// An empty computational table of `rows` × `cols`, added to `doc`.
fn table(doc: &mut Document, name: &str, rows: usize, cols: usize) -> TableId {
    let id = doc.ids.table();
    let t = Table {
        id,
        name: name.into(),
        kind: TableKind::Computational,
        rows: (0..rows).map(|_| doc.ids.row()).collect(),
        columns: (0..cols).map(|_| Column::new(doc.ids.col())).collect(),
        header_rows: 0,
        style: TableStyle::default(),
        merges: vec![],
        cells: Default::default(),
    };
    let block = doc.ids.block();
    let index = doc.blocks.len();
    Command::AddTable { index, block, table: t }.apply(doc).unwrap();
    id
}

/// 1-based (row, column) of `B12`.
fn pos(a1: &str) -> (usize, usize) {
    let split = a1.find(|c: char| c.is_ascii_digit()).unwrap();
    let (letters, digits) = a1.split_at(split);
    let col = letters.bytes().fold(0, |acc, b| acc * 26 + (b - b'A' + 1) as usize);
    (digits.parse().unwrap(), col)
}

fn ids(doc: &Document, t: TableId, a1: &str) -> (RowId, ColId) {
    let (r, c) = pos(a1);
    let t = &doc.tables[&t];
    (t.rows[r - 1], t.columns[c - 1].id)
}

/// Type into a cell: a number, or a formula in A1 text; `format` is the cell's own.
fn set(doc: &mut Document, t: TableId, a1: &str, text: &str, format: Option<&str>) {
    let (row, col) = ids(doc, t, a1);
    let input = if text.starts_with('=') {
        CellInput::Formula(from_a1(doc, t, text))
    } else if text.is_empty() {
        CellInput::Blank
    } else {
        text.parse().map(CellInput::Number).unwrap_or_else(|_| CellInput::Text(text.into()))
    };
    let cell = Some(Cell { format: format.map(String::from), ..Cell::new(input) });
    Command::SetCell { table: t, row, col, cell }.apply(doc).unwrap();
}

fn value(calc: &Calc, doc: &Document, t: TableId, a1: &str) -> Value {
    let (row, col) = ids(doc, t, a1);
    calc.value(t, row, col).cloned().unwrap_or_else(|| panic!("{a1} has no value"))
}

fn num(calc: &Calc, doc: &Document, t: TableId, a1: &str) -> f64 {
    match value(calc, doc, t, a1) {
        Value::Number(n) => n,
        other => panic!("{a1}: expected a number, got {other:?}"),
    }
}

fn error(calc: &Calc, doc: &Document, t: TableId, a1: &str) -> ErrorKind {
    match value(calc, doc, t, a1) {
        Value::Error(e) => e.kind,
        other => panic!("{a1}: expected an error, got {other:?}"),
    }
}

fn named(doc: &Document, name: &str) -> TableId {
    doc.tables.values().find(|t| t.name == name).unwrap().id
}

#[test]
fn sample_totals_calculate() {
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let rates = named(&doc, "Rates");
    assert_eq!(num(&calc, &doc, rates, "B6"), 1_097_141.55);
    assert_eq!(num(&calc, &doc, rates, "C6"), 1.0);
    assert_eq!(num(&calc, &doc, rates, "F2"), 0.0);
    assert_eq!(num(&calc, &doc, rates, "F3"), 0.0025);
    assert_eq!(num(&calc, &doc, rates, "F5"), -0.0025);
    let m = named(&doc, "Maturity");
    let want = [(2255.75, 2635.5), (1150.75, 1580.25), (2530.75, 3090.0), (1940.0, 3375.75), (620.75, 1890.0)];
    for (i, (outflow, inflow)) in want.into_iter().enumerate() {
        assert_eq!(num(&calc, &doc, m, &format!("E{}", i + 3)), outflow, "outflow row {}", i + 3);
        assert_eq!(num(&calc, &doc, m, &format!("I{}", i + 3)), inflow, "inflow row {}", i + 3);
    }
    let d = named(&doc, "Deposits");
    assert_eq!(num(&calc, &doc, d, "B4"), 12_345_679.0);
}

#[test]
fn blank_is_not_zero_in_count_and_average() {
    let mut doc = Document::new("t");
    let t = table(&mut doc, "Data", 6, 3);
    set(&mut doc, t, "A1", "10", None);
    set(&mut doc, t, "A3", "20", None); // A2 blank
    set(&mut doc, t, "B1", "=COUNT(A1:A3)", None);
    set(&mut doc, t, "B2", "=AVERAGE(A1:A3)", None);
    set(&mut doc, t, "B3", "=COUNTBLANK(A1:A3)", None);
    let mut calc = Calc::new(&doc);
    assert_eq!(num(&calc, &doc, t, "B1"), 2.0);
    assert_eq!(num(&calc, &doc, t, "B2"), 15.0);
    assert_eq!(num(&calc, &doc, t, "B3"), 1.0);
    // A typed zero counts.
    set(&mut doc, t, "A2", "0", None);
    calc.sync(&doc);
    assert_eq!(num(&calc, &doc, t, "B1"), 3.0);
    assert_eq!(num(&calc, &doc, t, "B2"), 10.0);
}

/// The P0-S2 rounding cases, now through the adapter and cell formats.
#[test]
fn results_round_per_d3() {
    let mut doc = Document::new("t");
    let t = table(&mut doc, "Funcs", 12, 3);
    for r in 1..=10 {
        set(&mut doc, t, &format!("B{r}"), "0.1", None);
    }
    let two = Some("#,##0.00");
    let cases: [(&str, &str, Option<&str>, f64); 11] = [
        ("A1", "=0.1+0.2", None, 0.3),
        ("A2", "=1.1*1.1", None, 1.21),
        ("A3", "=SUM(B1:B10)-1", two, 0.0),
        ("A4", "=123456789.12+0.01-123456789.13", two, 0.0),
        ("A5", "=A4*1000000", two, 0.0), // uses the rounded A4
        ("A6", "=100000*0.0725/365*30", two, 595.89),
        ("A7", "=0.1+0.2", two, 0.3),
        ("A8", "=2.675*1", two, 2.68),
        ("A9", "=1.005*1", two, 1.01),
        ("A10", "=-2.5*1", Some("0"), -3.0),
        ("A11", "=0.0725-0.07", Some("0.00%"), 0.0025),
    ];
    for (c, f, fmt, _) in cases {
        set(&mut doc, t, c, f, fmt);
    }
    set(&mut doc, t, "A12", "=-0.004", two);
    set(&mut doc, t, "C1", "=IF(B1>0,\"yes\",\"no\")", two);
    let calc = Calc::new(&doc);
    for (c, f, _, want) in cases {
        assert_eq!(num(&calc, &doc, t, c), want, "{c} {f}");
    }
    let z = num(&calc, &doc, t, "A12");
    assert!(z == 0.0 && z.is_sign_positive(), "-0 comes out as 0, got {z:?}");
    assert_eq!(value(&calc, &doc, t, "C1"), Value::Text("yes".into()), "text passes the ROUND wrapper");
}

#[test]
fn cross_table_references_follow_their_cells() {
    let mut doc = Document::new("t");
    let rates = table(&mut doc, "Rates", 3, 2);
    let loans = table(&mut doc, "Loans", 3, 3);
    set(&mut doc, rates, "B2", "0.075", None);
    set(&mut doc, loans, "B2", "1000000", None);
    set(&mut doc, loans, "C2", "=B2*Rates!B2", None);
    let mut calc = Calc::new(&doc);
    assert_eq!(num(&calc, &doc, loans, "C2"), 75_000.0);

    // A cell edit recalculates.
    set(&mut doc, rates, "B2", "0.08", None);
    assert!(calc.sync(&doc));
    assert_eq!(num(&calc, &doc, loans, "C2"), 80_000.0);
    assert!(!calc.sync(&doc), "nothing new to send");

    // A row inserted above the rate, and a rename, change nothing.
    let row = doc.ids.row();
    Command::InsertRow { table: rates, at: 0, row, cells: vec![] }.apply(&mut doc).unwrap();
    Command::RenameTable { id: rates, name: "Policy".into() }.apply(&mut doc).unwrap();
    calc.sync(&doc);
    assert_eq!(num(&calc, &doc, loans, "C2"), 80_000.0);

    // Deleting the rate's row gives #REF!; undo brings the value back.
    let rate_row = doc.tables[&rates].rows[2];
    let undo = Command::DeleteRow { table: rates, row: rate_row }.apply(&mut doc).unwrap();
    calc.sync(&doc);
    assert_eq!(error(&calc, &doc, loans, "C2"), ErrorKind::Ref);
    undo.apply(&mut doc).unwrap();
    calc.sync(&doc);
    assert_eq!(num(&calc, &doc, loans, "C2"), 80_000.0);

    // A presentation table cannot be referenced.
    Command::SetTableProps { id: rates, kind: TableKind::Presentation, header_rows: 0 }.apply(&mut doc).unwrap();
    calc.sync(&doc);
    assert_eq!(error(&calc, &doc, loans, "C2"), ErrorKind::Ref);
    assert!(calc.value(rates, rate_row, doc.tables[&rates].columns[1].id).is_none());
}

#[test]
fn errors_name_their_origin() {
    let mut doc = Document::new("t");
    let t = table(&mut doc, "Rates", 4, 3);
    set(&mut doc, t, "A1", "5", None);
    set(&mut doc, t, "B1", "=A1/A2", None); // A2 blank
    set(&mut doc, t, "C1", "=B1*2", None);
    set(&mut doc, t, "A3", "=A4+1", None);
    set(&mut doc, t, "A4", "=A3+1", None);
    set(&mut doc, t, "B3", "=NOSUCHFUNCTION(1)", None);
    let calc = Calc::new(&doc);
    let Value::Error(e) = value(&calc, &doc, t, "C1") else { panic!("error expected") };
    assert_eq!(e.kind, ErrorKind::Div0);
    let (row, col) = ids(&doc, t, "B1");
    assert_eq!(e.origin.map(|o| (o.table, o.row, o.col)), Some((t, row, col)), "points at B1, not C1");
    assert_eq!(error(&calc, &doc, t, "A3"), ErrorKind::Cycle);
    assert_eq!(ErrorKind::Cycle.code(), "#CYCLE!");
    assert_eq!(error(&calc, &doc, t, "B3"), ErrorKind::Name);
}

#[test]
fn formulas_read_only_in_part_are_errors() {
    let mut doc = Document::new("t");
    let t = table(&mut doc, "Rates", 3, 3);
    set(&mut doc, t, "A1", "=1,21,654*2", None);
    set(&mut doc, t, "B1", "=A1+1", None);
    set(&mut doc, t, "C1", "=2*3)", Some("0.00"));
    set(&mut doc, t, "A2", "5", None);
    set(&mut doc, t, "B2", "=sum(A2:A3", None); // unclosed: still read whole
    let mut calc = Calc::new(&doc);
    let Value::Error(e) = value(&calc, &doc, t, "A1") else { panic!("error expected, not 1") };
    assert_eq!(e.kind, ErrorKind::Syntax);
    assert_eq!(e.message, ledger_calc::partial::CUT_MESSAGE);
    let Value::Error(e) = value(&calc, &doc, t, "B1") else { panic!("error expected") };
    let (row, col) = ids(&doc, t, "A1");
    assert_eq!(e.origin.map(|o| (o.table, o.row, o.col)), Some((t, row, col)), "points at A1");
    assert_eq!(error(&calc, &doc, t, "C1"), ErrorKind::Syntax);
    assert_eq!(num(&calc, &doc, t, "B2"), 5.0);
    // Fixing the formula clears the error.
    set(&mut doc, t, "A1", "=121654*2", None);
    calc.sync(&doc);
    assert_eq!(num(&calc, &doc, t, "B1"), 243309.0);
}

#[test]
fn formulatext_shows_table_names_and_follows_a_rename() {
    let mut doc = Document::default();
    let a = table(&mut doc, "Rates", 2, 3);
    let b = table(&mut doc, "Totals", 2, 3);
    set(&mut doc, a, "A1", "=1+1", None);
    set(&mut doc, a, "B1", "=A1*2", None);
    set(&mut doc, a, "C1", "=FORMULATEXT(B1)", None);
    set(&mut doc, b, "A1", "=Rates!A1", None);
    set(&mut doc, b, "B1", "=FORMULATEXT(A1)", None);
    let mut calc = Calc::new(&doc);
    assert_eq!(value(&calc, &doc, a, "C1"), Value::Text("=A1*2".into()));
    assert_eq!(value(&calc, &doc, b, "B1"), Value::Text("=Rates!A1".into()));
    Command::RenameTable { id: a, name: "Prices".into() }.apply(&mut doc).unwrap();
    calc.sync(&doc);
    assert_eq!(value(&calc, &doc, b, "B1"), Value::Text("=Prices!A1".into()));
}
