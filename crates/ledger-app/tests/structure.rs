//! P3-S3: structural edits. Inserting, deleting and moving rows and columns and
//! renaming a table keep every reference on the same data, in its own table and
//! in others, and one undo restores each step. Made-up figures.

use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use ledger_app::table_edit::edit_text;
use ledger_app::{FilePicker, LedgerApp, NewTable, Session, TableProps};
use ledger_calc::Value;
use ledger_model::{TableId, TableKind};

fn add(s: &mut Session, name: &str, rows: usize, cols: usize, header_rows: u32) -> TableId {
    let spec = NewTable { name: name.into(), kind: TableKind::Computational, rows, cols, header_rows };
    let block = s.insert_table(None, &spec).unwrap();
    s.table_of_block(block).unwrap()
}

fn set(s: &mut Session, id: TableId, r: usize, c: usize, text: &str) {
    let t = &s.doc.tables[&id];
    let (row, col) = (t.rows[r], t.columns[c].id);
    assert!(s.set_cell_text(id, row, col, text));
}

/// What the user typed in cell (r, c), formulas as A1 text.
fn typed(s: &Session, id: TableId, r: usize, c: usize) -> String {
    let t = &s.doc.tables[&id];
    t.cell_at(r, c).map(|c| edit_text(&s.doc, id, &c.input)).unwrap_or_default()
}

fn num(s: &Session, id: TableId, r: usize, c: usize) -> f64 {
    let t = &s.doc.tables[&id];
    match s.calc().value(id, t.rows[r], t.columns[c].id) {
        Some(Value::Number(n)) => *n,
        other => panic!("cell ({r}, {c}) of {} is {other:?}", t.name),
    }
}

/// Funds: a header, amounts 10, 20, 30, 40 in B2:B5, `B6 = SUM(B2:B5)`,
/// `B7 = B3*2`. Summary refers to Funds from another table.
fn funds() -> (Session, TableId, TableId) {
    let mut s = Session::default();
    let f = add(&mut s, "Funds", 7, 2, 1);
    set(&mut s, f, 0, 1, "Amount");
    for (r, v) in ["10", "20", "30", "40"].iter().enumerate() {
        set(&mut s, f, r + 1, 1, v);
    }
    set(&mut s, f, 5, 1, "=SUM(B2:B5)");
    set(&mut s, f, 6, 1, "=B3*2");
    let sum = add(&mut s, "Summary", 1, 2, 0);
    set(&mut s, sum, 0, 0, "=Funds!B6+Funds!B4");
    set(&mut s, sum, 0, 1, "=SUM(Funds!B2:B3)");
    (s, f, sum)
}

fn assert_original(s: &Session, f: TableId, sum: TableId) {
    assert_eq!(typed(s, f, 5, 1), "=SUM(B2:B5)");
    assert_eq!(typed(s, f, 6, 1), "=B3*2");
    assert_eq!(typed(s, sum, 0, 0), "=Funds!B6+Funds!B4");
    assert_eq!(typed(s, sum, 0, 1), "=SUM(Funds!B2:B3)");
    assert_eq!((num(s, f, 5, 1), num(s, f, 6, 1), num(s, sum, 0, 0), num(s, sum, 0, 1)), (100.0, 40.0, 130.0, 30.0));
}

/// Finish-line test 3: a row inserted above or inside a referenced range
/// leaves every reference on the same data; a range grows to take in a row
/// inserted inside it.
#[test]
fn finish_line_3_inserting_rows_keeps_references_on_their_data() {
    let (mut s, f, sum) = funds();
    assert_original(&s, f, sum);

    s.insert_row(f, 1); // above the range
    assert_eq!(typed(&s, f, 6, 1), "=SUM(B3:B6)");
    assert_eq!(typed(&s, f, 7, 1), "=B4*2");
    assert_eq!(typed(&s, sum, 0, 0), "=Funds!B7+Funds!B5");
    assert_eq!(typed(&s, sum, 0, 1), "=SUM(Funds!B3:B4)");
    assert_eq!((num(&s, f, 6, 1), num(&s, f, 7, 1), num(&s, sum, 0, 0)), (100.0, 40.0, 130.0));

    s.insert_row(f, 3); // inside both ranges: between 10 and 20
    assert_eq!(typed(&s, f, 7, 1), "=SUM(B3:B7)");
    assert_eq!(typed(&s, f, 8, 1), "=B5*2");
    assert_eq!(typed(&s, sum, 0, 0), "=Funds!B8+Funds!B6");
    assert_eq!(typed(&s, sum, 0, 1), "=SUM(Funds!B3:B5)");
    assert_eq!((num(&s, f, 7, 1), num(&s, f, 8, 1), num(&s, sum, 0, 1)), (100.0, 40.0, 30.0));

    set(&mut s, f, 3, 1, "5"); // the new row counts in both ranges
    assert_eq!((num(&s, f, 7, 1), num(&s, sum, 0, 0), num(&s, sum, 0, 1)), (105.0, 135.0, 35.0));

    for _ in 0..3 {
        assert!(s.undo());
    }
    assert_original(&s, f, sum);
    assert!(s.redo());
    assert_eq!(typed(&s, sum, 0, 0), "=Funds!B7+Funds!B5");
}

#[test]
fn deleting_a_range_corner_shrinks_the_range_and_a_lost_cell_is_ref() {
    let (mut s, f, sum) = funds();
    let ten = s.doc.tables[&f].rows[1];
    assert!(s.delete_rows(f, &[ten]));
    assert_eq!(typed(&s, f, 4, 1), "=SUM(B2:B4)");
    assert_eq!(typed(&s, f, 5, 1), "=B2*2");
    assert_eq!(typed(&s, sum, 0, 1), "=SUM(Funds!B2:B2)");
    assert_eq!((num(&s, f, 4, 1), num(&s, f, 5, 1), num(&s, sum, 0, 0), num(&s, sum, 0, 1)), (90.0, 40.0, 120.0, 20.0));

    // Deleting the cell B6 names, and every row of Summary's range: #REF!.
    let twenty = s.doc.tables[&f].rows[1];
    assert!(s.delete_rows(f, &[twenty]));
    assert_eq!(typed(&s, f, 3, 1), "=SUM(B2:B3)");
    assert_eq!(typed(&s, f, 4, 1), "=#REF!*2");
    assert_eq!(typed(&s, sum, 0, 1), "=SUM(#REF!)");
    assert_eq!(num(&s, f, 3, 1), 70.0);
    let t = &s.doc.tables[&f];
    assert!(matches!(s.calc().value(f, t.rows[4], t.columns[1].id), Some(Value::Error(_))));

    assert!(s.undo());
    assert!(s.undo());
    assert_original(&s, f, sum);
}

#[test]
fn deleting_and_moving_columns_keeps_references() {
    let mut s = Session::default();
    let g = add(&mut s, "Grid", 1, 4, 0);
    for (c, v) in ["1", "2", "3"].iter().enumerate() {
        set(&mut s, g, 0, c, v);
    }
    set(&mut s, g, 0, 3, "=SUM(A1:C1)");
    let a = s.doc.tables[&g].columns[0].id;
    assert!(s.delete_columns(g, &[a]));
    assert_eq!((typed(&s, g, 0, 2), num(&s, g, 0, 2)), ("=SUM(A1:B1)".into(), 5.0));
    assert!(s.undo());
    assert_eq!((typed(&s, g, 0, 3), num(&s, g, 0, 3)), ("=SUM(A1:C1)".into(), 6.0));

    // The whole range moves right: the reference follows it.
    assert!(s.move_columns(g, 0, 2, false));
    assert_eq!((typed(&s, g, 0, 0), num(&s, g, 0, 0)), ("=SUM(B1:D1)".into(), 6.0));
    // Reorder inside the range: same block.
    assert!(s.move_columns(g, 1, 1, false));
    assert_eq!((typed(&s, g, 0, 0), num(&s, g, 0, 0)), ("=SUM(B1:D1)".into(), 6.0));
    assert!(!s.move_columns(g, 3, 3, false), "no column to the right");
    assert!(s.undo());
    assert!(s.undo());
    assert_eq!(typed(&s, g, 0, 3), "=SUM(A1:C1)");
}

#[test]
fn moving_rows_keeps_references_on_their_data() {
    let (mut s, f, sum) = funds();
    assert!(!s.move_rows(f, 1, 1, true), "a body row does not move into the header");

    // 10 and 20 swap: inside the range, so the total keeps all four.
    assert!(s.move_rows(f, 1, 1, false));
    assert_eq!(typed(&s, f, 5, 1), "=SUM(B2:B5)");
    assert_eq!(typed(&s, f, 6, 1), "=B2*2", "B3*2 follows the 20");
    assert_eq!(typed(&s, sum, 0, 1), "=SUM(Funds!B2:B3)");
    assert_eq!((num(&s, f, 5, 1), num(&s, f, 6, 1), num(&s, sum, 0, 1)), (100.0, 40.0, 30.0));

    // The total moves up above the 40: the 40 is now below it and leaves the range.
    assert!(s.move_rows(f, 5, 5, true));
    assert_eq!(typed(&s, f, 4, 1), "=SUM(B2:B4)");
    assert_eq!(num(&s, f, 4, 1), 60.0);
    assert_eq!(typed(&s, sum, 0, 0), "=Funds!B5+Funds!B4");

    // Columns swap: references follow the amounts into column A.
    assert!(s.move_columns(f, 1, 1, true));
    assert_eq!(typed(&s, f, 4, 0), "=SUM(A2:A4)");
    assert_eq!(typed(&s, sum, 0, 0), "=Funds!A5+Funds!A4");

    for _ in 0..3 {
        assert!(s.undo());
    }
    assert_original(&s, f, sum);
}

#[test]
fn renaming_a_table_updates_references_shown_elsewhere() {
    let (mut s, f, sum) = funds();
    let props = TableProps { name: "Cash".into(), kind: TableKind::Computational, header_rows: 1 };
    assert!(s.set_table_props(f, &props));
    assert_eq!(typed(&s, sum, 0, 0), "=Cash!B6+Cash!B4");
    assert_eq!(num(&s, sum, 0, 0), 130.0);
    assert!(s.undo());
    assert_eq!(typed(&s, sum, 0, 0), "=Funds!B6+Funds!B4");
}

// ---- Window -------------------------------------------------------------

struct NoFiles;

impl FilePicker for NoFiles {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn menu(h: &mut Harness<'_, LedgerApp>, top: &str, item: &str) {
    h.get_by_label(top).click();
    h.run();
    h.get(by().predicate(move |n| n.label().is_some_and(|l| l == item || l.starts_with(&format!("{item} Ctrl")))))
        .click();
    h.run();
}

#[test]
fn table_menu_moves_the_selected_row_and_the_selection_follows() {
    let (s, f, _) = funds();
    let app = LedgerApp::new(s, Box::new(NoFiles));
    let mut h =
        Harness::builder().with_size([1000.0, 800.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    h.query_all_by_label("Cell B2").next().unwrap().click();
    h.run();
    menu(&mut h, "Table", "Move rows down");
    menu(&mut h, "Table", "Move rows down");
    let s = &h.state().session;
    assert_eq!(typed(s, f, 3, 1), "10", "10 moved two rows down");
    assert_eq!(num(s, f, 5, 1), 100.0);
    let g = h.state().editor.grid.as_ref().unwrap();
    assert_eq!(g.cursor(), (3, 1), "the selection moved with the row");
}
