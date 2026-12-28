//! Refresh from this month's file (P12-S3).

use ledger_app::{NewTable, Session};
use ledger_model::{CellInput, SourceLink, TableId, TableKind};

/// Branch, Loans, Deposits, with a total row of formulas.
fn session() -> (Session, TableId) {
    let mut s = Session::default();
    let spec = NewTable { name: "Branches".into(), kind: TableKind::Computational, rows: 4, cols: 3, header_rows: 1 };
    let block = s.insert_table(None, &spec).unwrap();
    let id = s.table_of_block(block).unwrap();
    s.paste_tsv(id, 0, 0, "Branch\tLoans\tDeposits\nNorth\t10\t20\nSouth\t30\t40\nTotal\t=B2+B3\t=C2+C3");
    (s, id)
}

fn link(s: &mut Session, id: TableId, path: &str) {
    let key = s.doc.tables[&id].columns[0].id;
    let link = SourceLink { path: path.into(), sheet: None, range: None, key, refreshed: None };
    assert!(s.set_source(id, Some(link)));
}

fn number(s: &Session, id: TableId, r: usize, c: usize) -> f64 {
    match s.doc.tables[&id].cell_at(r, c).unwrap().input {
        CellInput::Number(n) => n,
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn rows_and_columns_follow_their_labels() {
    let dir = tempfile::tempdir().unwrap();
    // A title line, another column order, other rows.
    let csv = "Monthly trial balance,,\n,,\nDeposits,Branch,Loans\n\"1,400\",South,300\n200,north,100\n5,East,6\n";
    std::fs::write(dir.path().join("TB_may.csv"), csv).unwrap();
    let (mut s, id) = session();
    s.save_as(&dir.path().join("report.ldg")).unwrap();
    link(&mut s, id, "TB_*.csv");
    let before = s.doc.tables[&id].clone();

    let r = s.refresh_data();
    assert_eq!(r.changed, 4, "{:?}", r.lines);
    assert_eq!([number(&s, id, 1, 1), number(&s, id, 1, 2)], [100.0, 200.0]);
    assert_eq!([number(&s, id, 2, 1), number(&s, id, 2, 2)], [300.0, 1400.0]);
    assert!(matches!(s.doc.tables[&id].cell_at(3, 1).unwrap().input, CellInput::Formula(_)));
    assert!(r.lines.iter().any(|l| l.contains("1 row(s) of the file")), "{:?}", r.lines);
    assert!(s.doc.sources[&id].refreshed.is_some());

    // One undo step.
    assert!(s.undo());
    assert_eq!(s.doc.tables[&id], before);
    assert!(s.doc.sources[&id].refreshed.is_none());
}

#[test]
fn what_cannot_be_matched_is_said_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.csv"), "Branch;Loans\nNorth;11\n").unwrap();
    let (mut s, id) = session();
    link(&mut s, id, dir.path().join("m.csv").to_str().unwrap());
    let r = s.refresh_data();
    assert_eq!(r.changed, 1);
    assert_eq!([number(&s, id, 1, 1), number(&s, id, 2, 1)], [11.0, 30.0]);
    assert!(r.lines.iter().any(|l| l.contains("no column in the file for Deposits")), "{:?}", r.lines);
    assert!(r.lines.iter().any(|l| l.contains("not found") && l.contains("south")), "{:?}", r.lines);

    link(&mut s, id, "nowhere.csv");
    let r = s.refresh_data();
    assert_eq!(r.changed, 0);
    assert!(r.lines.iter().any(|l| l.contains("not found")), "{:?}", r.lines);
}

#[test]
fn links_are_saved_and_a_workbook_can_be_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = rust_xlsxwriter::Workbook::new();
    let w = wb.add_worksheet().set_name("Data").unwrap();
    for (c, h) in ["Branch", "Loans", "Deposits"].iter().enumerate() {
        w.write_string(2, c as u16 + 1, *h).unwrap();
    }
    w.write_string(3, 1, "North").unwrap();
    w.write_number(3, 2, 77).unwrap();
    w.write_number(3, 3, 88).unwrap();
    wb.save(dir.path().join("book.xlsx")).unwrap();

    let (mut s, id) = session();
    let doc = dir.path().join("report.ldg");
    s.save_as(&doc).unwrap();
    link(&mut s, id, "book.xlsx");
    s.save().unwrap().unwrap();
    drop(s);
    let mut s = Session::default();
    s.open(&doc).unwrap();
    assert_eq!(s.doc.sources[&id].path, "book.xlsx");
    s.refresh_data();
    assert_eq!([number(&s, id, 1, 1), number(&s, id, 1, 2)], [77.0, 88.0]);
}
