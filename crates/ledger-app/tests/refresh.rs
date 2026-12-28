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
    let link = SourceLink { path: path.into(), sheet: None, range: None, key, follow_rows: false, on_open: false, refreshed: None };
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

#[test]
fn followed_rows_are_added_and_removed_and_totals_still_add_up() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.csv"), "Branch,Loans,Deposits\nNorth,11,22\nEast,5,6\n").unwrap();
    let (mut s, id) = session();
    // Total row, a column that is calculated, and a formula pointing at South.
    let mut style = s.doc.tables[&id].style.clone();
    style.total_row = true;
    s.set_table_style(id, &style);
    s.insert_column(id, 3).unwrap();
    s.paste_tsv(id, 0, 3, "Both\n=B2+C2\n=B3+C3\n=B4+C4");
    s.paste_tsv(id, 3, 1, "=SUM(B2:B3)\t=SUM(C2:C3)");
    let other = s.new_data_table().unwrap();
    s.paste_tsv(other, 0, 0, "=Branches!B3");
    let key = s.doc.tables[&id].columns[0].id;
    let link = SourceLink {
        path: dir.path().join("m.csv").to_str().unwrap().into(),
        sheet: None,
        range: None,
        key,
        follow_rows: true,
        on_open: false,
        refreshed: None,
    };
    assert!(s.set_source(id, Some(link)));
    let before = s.doc.tables.clone();

    let r = s.refresh_data();
    let t = &s.doc.tables[&id];
    assert_eq!(t.rows.len(), 4, "{:?}", r.lines);
    assert_eq!(t.cell_at(2, 0).unwrap().input, CellInput::Text("East".into()));
    let shown = |s: &Session, table: TableId, r: usize, c: usize| {
        let t = &s.doc.tables[&table];
        ledger_calc::show::cell_shown(s.calc(), t, t.rows[r], t.columns[c].id)
    };
    // The calculated column follows into the new row, and the total includes it.
    assert_eq!(shown(&s, id, 2, 3), "11");
    assert_eq!(shown(&s, id, 3, 1), "16", "{:?}", r.lines);
    assert_eq!(shown(&s, other, 0, 0), "#REF!");
    assert!(r.lines.iter().any(|l| l.contains("now shows #REF!") && l.contains("south")), "{:?}", r.lines);

    assert!(s.undo());
    assert_eq!(s.doc.tables, before);
}

#[test]
fn a_new_table_from_a_file_and_refresh_on_opening() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("trial balance.csv");
    std::fs::write(&file, "Code,Name,Balance\n100,Cash,5\n200,Loans,9\n").unwrap();
    let mut s = Session::default();
    s.save_as(&dir.path().join("report.ldg")).unwrap();
    let id = s.new_table_from_file(&file).unwrap();
    assert_eq!(s.doc.tables[&id].name, "trial_balance");
    assert_eq!(s.doc.tables[&id].rows.len(), 3);
    assert_eq!(s.doc.sources[&id].path, "trial balance.csv");
    assert!(s.link_status(id).unwrap().contains("last refreshed"));
    let mut link = s.doc.sources[&id].clone();
    link.on_open = true;
    s.set_source(id, Some(link));
    s.save().unwrap().unwrap();
    drop(s);

    std::fs::write(&file, "Code,Name,Balance\n100,Cash,7\n200,Loans,9\n300,Bonds,1\n").unwrap();
    let mut s = Session::default();
    s.open(&dir.path().join("report.ldg")).unwrap();
    assert_eq!(number(&s, id, 1, 2), 7.0);
    assert_eq!(s.doc.tables[&id].rows.len(), 4);
    assert!(s.open_report.is_some() && s.is_dirty());

    std::fs::remove_file(&file).unwrap();
    assert!(s.link_status(id).unwrap().contains("file missing"));
}
