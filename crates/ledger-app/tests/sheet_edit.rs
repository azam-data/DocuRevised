//! P11-S6: fill, copy, sort, named ranges and whole columns.

use ledger_app::Session;
use ledger_calc::show;
use ledger_model::{Block, BlockKind, Column, Document, Table, TableId, TableKind, TableStyle};

fn add(doc: &mut Document, name: &str) -> TableId {
    let id = doc.ids.table();
    let t = Table {
        id,
        name: name.into(),
        kind: TableKind::Computational,
        rows: (0..5).map(|_| doc.ids.row()).collect(),
        columns: (0..3).map(|_| Column::new(doc.ids.col())).collect(),
        header_rows: 1,
        style: TableStyle { total_row: true, ..TableStyle::default() },
        merges: vec![],
        cells: Default::default(),
    };
    doc.tables.insert(id, t);
    let bid = doc.ids.block();
    doc.blocks.push(Block { id: bid, kind: BlockKind::Table { table: id } });
    id
}

/// A header, three body rows (B = 30, 10, 20) and a total row.
fn session() -> (Session, TableId) {
    let mut doc = Document::new("Sheet");
    let t = add(&mut doc, "Funds");
    add(&mut doc, "Rates");
    let mut s = Session::with_document(doc);
    for (a1, text) in [
        ("A1", "Bank"),
        ("A2", "c"),
        ("B2", "30"),
        ("A3", "a"),
        ("B3", "10"),
        ("A4", "b"),
        ("B4", "20"),
        ("B5", "=SUM(B2:B4)"),
        ("C1", "Share"),
    ] {
        set(&mut s, t, a1, text);
    }
    (s, t)
}

fn pos(a1: &str) -> (usize, usize) {
    (a1[1..].parse::<usize>().unwrap() - 1, (a1.as_bytes()[0] - b'A') as usize)
}

fn set(s: &mut Session, t: TableId, a1: &str, text: &str) {
    let (r, c) = pos(a1);
    let table = &s.doc.tables[&t];
    let (row, col) = (table.rows[r], table.columns[c].id);
    s.set_cell_text(t, row, col, text);
}

fn shown(s: &Session, t: TableId, a1: &str) -> String {
    let (r, c) = pos(a1);
    let table = &s.doc.tables[&t];
    show::cell_shown(s.calc(), table, table.rows[r], table.columns[c].id)
}

fn typed(s: &Session, t: TableId, a1: &str) -> String {
    let (r, c) = pos(a1);
    let table = &s.doc.tables[&t];
    let input = &table.cell(table.rows[r], table.columns[c].id).unwrap().input;
    ledger_app::table_edit::edit_text(&s.doc, t, input)
}

fn number(s: &Session, t: TableId, a1: &str) -> f64 {
    let (r, c) = pos(a1);
    let table = &s.doc.tables[&t];
    match s.calc().value(t, table.rows[r], table.columns[c].id) {
        Some(ledger_calc::Value::Number(n)) => *n,
        other => panic!("{a1}: {other:?}"),
    }
}

fn rows(s: &Session, t: TableId, r: std::ops::RangeInclusive<usize>) -> Vec<ledger_model::RowId> {
    s.doc.tables[&t].rows[r].to_vec()
}

fn cols(s: &Session, t: TableId, c: std::ops::RangeInclusive<usize>) -> Vec<ledger_model::ColId> {
    s.doc.tables[&t].columns[c].iter().map(|c| c.id).collect()
}

#[test]
fn fill_down_moves_relative_references_and_keeps_dollar_ones() {
    let (mut s, t) = session();
    set(&mut s, t, "C2", "=B2/$B$5");
    let (r, c) = (rows(&s, t, 1..=3), cols(&s, t, 2..=2));
    assert!(s.fill(t, &r, &c, true));
    assert_eq!(typed(&s, t, "C4"), "=B4/$B$5");
    assert!((number(&s, t, "C3") - 10.0 / 60.0).abs() < 1e-9);
    s.undo();
    assert_eq!(shown(&s, t, "C3"), "");
}

#[test]
fn a_copied_formula_moves_and_a_cut_one_does_not() {
    let (mut s, t) = session();
    set(&mut s, t, "C2", "=B2*2");
    let clip = s.copy_cells(t, &rows(&s, t, 1..=1), &cols(&s, t, 2..=2), false).unwrap();
    assert!(s.paste_cells(t, 2, 2, &clip));
    assert_eq!(typed(&s, t, "C3"), "=B3*2");
    let cut = s.copy_cells(t, &rows(&s, t, 1..=1), &cols(&s, t, 2..=2), true).unwrap();
    assert!(s.paste_cells(t, 3, 2, &cut));
    assert_eq!(typed(&s, t, "C4"), "=B2*2");
}

#[test]
fn sorting_keeps_the_header_and_total_rows() {
    let (mut s, t) = session();
    set(&mut s, t, "C2", "=B2*2");
    assert!(s.sort_rows(t, s.doc.tables[&t].columns[1].id, true));
    let a: Vec<String> = ["A1", "A2", "A3", "A4"].iter().map(|c| shown(&s, t, c)).collect();
    assert_eq!(a, ["Bank", "a", "b", "c"]);
    // The row's own formula goes with it, and the total still covers the body.
    assert_eq!(typed(&s, t, "C4"), "=B4*2");
    assert_eq!(typed(&s, t, "B5"), "=SUM(B2:B4)");
    assert_eq!(number(&s, t, "B5"), 60.0);
    s.undo();
    assert_eq!(shown(&s, t, "A2"), "c");
}

#[test]
fn a_name_and_a_whole_column_work_in_formulas() {
    let (mut s, t) = session();
    assert!(!s.define_name("B2", t, &rows(&s, t, 1..=1), &cols(&s, t, 1..=1)));
    assert!(s.define_name("Deposits", t, &rows(&s, t, 1..=3), &cols(&s, t, 1..=1)));
    assert_eq!(s.name_text("Deposits").unwrap(), "Funds!$B$2:$B$4");
    let rates = *s.doc.tables.keys().find(|&&id| id != t).unwrap();
    set(&mut s, rates, "B2", "=SUM(Deposits)");
    set(&mut s, rates, "B3", "=SUM(Funds!B:B)");
    assert_eq!(number(&s, rates, "B2"), 60.0);
    // Body rows only: the total row is not counted twice.
    assert_eq!(number(&s, rates, "B3"), 60.0);
    // A new body row is inside the whole column.
    s.insert_row(t, 4).unwrap();
    set(&mut s, t, "B5", "5");
    assert_eq!(number(&s, rates, "B3"), 65.0);
    // Names are saved with the document.
    let path = std::env::temp_dir().join(format!("ledger-names-{}.ldg", std::process::id()));
    ledger_io::save(&s.doc, &path).unwrap();
    assert_eq!(ledger_io::open(&path).unwrap().doc.names, s.doc.names);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(ledger_io::backup_path(&path));
    assert!(s.remove_name("Deposits"));
}
