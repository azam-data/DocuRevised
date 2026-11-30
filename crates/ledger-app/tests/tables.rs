//! P2-S1: the grid editor. Session-level tests for each table operation and its
//! undo, then UI tests driven through the real window with egui_kittest.

use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use ledger_app::table_edit::{cell_name, parse_input};
use ledger_app::{FilePicker, LedgerApp, NewTable, Session, TableProps};
use ledger_model::{BlockKind, CellInput, Document, Table, TableId, TableKind};

// ---- Session ----------------------------------------------------------

fn new_table(name: &str, kind: TableKind) -> NewTable {
    NewTable { name: name.into(), kind, rows: 3, cols: 2, header_rows: 1 }
}

/// A session with one 3 × 2 table; returns the table's id.
fn with_table(kind: TableKind) -> (Session, TableId) {
    let mut s = Session::default();
    let block = s.insert_table(None, &new_table("Loans", kind)).unwrap();
    let id = s.table_of_block(block).unwrap();
    (s, id)
}

fn table(s: &Session, id: TableId) -> &Table {
    &s.doc.tables[&id]
}

/// A cell's input, with a formula shown as A1 text (cells store references by id).
fn input(s: &Session, id: TableId, r: usize, c: usize) -> Option<CellInput> {
    table(s, id).cell_at(r, c).map(|c| a1(&s.doc, id, &c.input))
}

fn a1(doc: &Document, id: TableId, input: &CellInput) -> CellInput {
    match input {
        CellInput::Formula(f) => CellInput::Formula(ledger_model::formula::to_a1(doc, id, f)),
        other => other.clone(),
    }
}

fn set(s: &mut Session, id: TableId, r: usize, c: usize, text: &str) -> bool {
    let t = table(s, id);
    let (row, col) = (t.rows[r], t.columns[c].id);
    s.set_cell_text(id, row, col, text)
}

#[test]
fn typed_text_becomes_numbers_formulas_and_text() {
    use CellInput::*;
    let comp = |t| parse_input(t, TableKind::Computational);
    assert_eq!(comp("  "), None, "blank text clears the cell");
    assert_eq!(comp("12.5"), Some(Number(12.5)));
    assert_eq!(comp("-3"), Some(Number(-3.0)));
    assert_eq!(comp("12,34,567.5"), Some(Number(1_234_567.5)), "lakh grouping");
    assert_eq!(comp("1,234"), Some(Number(1234.0)));
    assert_eq!(comp("1,,2"), Some(Text("1,,2".into())));
    assert_eq!(comp("1.2,3"), Some(Text("1.2,3".into())));
    assert_eq!(comp("=SUM(A1:A3)"), Some(Formula("=SUM(A1:A3)".into())));
    assert_eq!(comp("true"), Some(Bool(true)));
    assert_eq!(comp("2026-11-30"), Some(Date(chrono_date(2026, 11, 30))));
    assert_eq!(comp("Dhaka"), Some(Text("Dhaka".into())));
    assert_eq!(comp("inf"), Some(Text("inf".into())));
    let pres = |t| parse_input(t, TableKind::Presentation);
    assert_eq!(pres("12.5"), Some(Text("12.5".into())), "presentation tables keep text");
    assert_eq!(pres("=1+2"), Some(Text("=1+2".into())));
}

fn chrono_date(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[test]
fn cell_names_are_spreadsheet_style() {
    assert_eq!(cell_name(0, 0), "A1");
    assert_eq!(cell_name(9, 25), "Z10");
    assert_eq!(cell_name(0, 26), "AA1");
}

#[test]
fn insert_table_after_a_block_with_a_unique_name() {
    let mut s = Session::default();
    let p = s.insert_paragraph_after(None).unwrap().block();
    s.insert_paragraph_after(Some(p));
    assert_eq!(s.suggest_table_name(), "Table1");
    let block = s.insert_table(Some(p), &new_table("Table1", TableKind::Presentation)).unwrap();
    assert_eq!(s.doc.block_index(block), Some(1), "right after the paragraph");
    let t = table(&s, s.table_of_block(block).unwrap());
    assert_eq!((t.rows.len(), t.columns.len(), t.header_rows, t.kind), (3, 2, 1, TableKind::Presentation));
    assert_eq!(s.suggest_table_name(), "Table2");
    assert!(s.table_name_problem("table1", None).is_some(), "names are unique ignoring case");
    assert!(s.table_name_problem("1st", None).is_some());
    assert!(s.insert_table(None, &new_table("TABLE1", TableKind::Computational)).is_none());
    assert!(s.undo());
    assert!(s.doc.tables.is_empty(), "undo removes the table");
}

#[test]
fn typing_into_cells_is_undoable_and_no_change_is_no_step() {
    let (mut s, id) = with_table(TableKind::Computational);
    assert!(set(&mut s, id, 1, 1, "1,500"));
    assert!(set(&mut s, id, 2, 1, "=B2*2"));
    assert_eq!(input(&s, id, 1, 1), Some(CellInput::Number(1500.0)));
    assert_eq!(input(&s, id, 2, 1), Some(CellInput::Formula("=B2*2".into())));
    assert!(!set(&mut s, id, 1, 1, "1500"), "same value: nothing to undo");
    assert!(set(&mut s, id, 1, 1, ""));
    assert_eq!(input(&s, id, 1, 1), None, "cleared back to blank");
    s.undo();
    assert_eq!(input(&s, id, 1, 1), Some(CellInput::Number(1500.0)));
    s.undo();
    s.undo();
    assert_eq!(input(&s, id, 1, 1), None);
    assert_eq!(table(&s, id).cells.len(), 0);
}

#[test]
fn clearing_a_range_is_one_step() {
    let (mut s, id) = with_table(TableKind::Computational);
    for r in 0..3 {
        set(&mut s, id, r, 0, "x");
        set(&mut s, id, r, 1, "1");
    }
    let t = table(&s, id);
    let (rows, cols) = (t.rows[1..].to_vec(), t.columns.iter().map(|c| c.id).collect::<Vec<_>>());
    assert!(s.clear_cells(id, &rows, &cols));
    assert_eq!(table(&s, id).cells.len(), 2, "only row 1 is left");
    assert!(!s.clear_cells(id, &rows, &cols), "already blank");
    s.undo();
    assert_eq!(table(&s, id).cells.len(), 6);
}

#[test]
fn rows_and_columns_insert_and_delete_with_undo() {
    let (mut s, id) = with_table(TableKind::Computational);
    set(&mut s, id, 2, 1, "7");
    let row = s.insert_row(id, 1).unwrap();
    assert_eq!(table(&s, id).rows[1], row);
    assert_eq!(input(&s, id, 3, 1), Some(CellInput::Number(7.0)), "the value moves down with its row");
    let col = s.insert_column(id, 0).unwrap();
    assert_eq!(table(&s, id).columns[0].id, col);
    assert_eq!(input(&s, id, 3, 2), Some(CellInput::Number(7.0)));

    let seven_row = table(&s, id).rows[3];
    assert!(s.delete_rows(id, &[seven_row]));
    assert!(!table(&s, id).cells.values().any(|c| c.input == CellInput::Number(7.0)));
    s.undo();
    assert_eq!(input(&s, id, 3, 2), Some(CellInput::Number(7.0)), "undo brings the row and its cells back");

    let cols: Vec<_> = table(&s, id).columns.iter().map(|c| c.id).collect();
    assert!(!s.delete_columns(id, &cols), "a table keeps at least one column");
    let rows = table(&s, id).rows.clone();
    assert!(!s.delete_rows(id, &rows), "and at least one row");
    assert!(s.delete_columns(id, &cols[..2]));
    assert_eq!(table(&s, id).columns.len(), 1);
    s.undo();
    s.undo();
    s.undo();
    assert_eq!((table(&s, id).rows.len(), table(&s, id).columns.len()), (3, 2), "back to the start");
}

#[test]
fn deleting_a_header_row_lowers_the_header_count() {
    let (mut s, id) = with_table(TableKind::Presentation);
    let header = table(&s, id).rows[0];
    assert!(s.delete_rows(id, &[header]));
    assert_eq!(table(&s, id).header_rows, 0);
    s.undo();
    assert_eq!(table(&s, id).header_rows, 1);
}

#[test]
fn table_properties_rename_set_headers_and_convert_in_one_step() {
    let (mut s, id) = with_table(TableKind::Computational);
    set(&mut s, id, 0, 0, "Branch");
    set(&mut s, id, 1, 1, "12.5");
    set(&mut s, id, 2, 1, "=B2");
    let props = TableProps { name: "Advances".into(), kind: TableKind::Presentation, header_rows: 2 };
    assert!(s.set_table_props(id, &props));
    let t = table(&s, id);
    assert_eq!((t.name.as_str(), t.kind, t.header_rows), ("Advances", TableKind::Presentation, 2));
    assert_eq!(input(&s, id, 1, 1), Some(CellInput::Text("12.5".into())), "values kept as text");
    assert_eq!(input(&s, id, 2, 1), Some(CellInput::Text("=B2".into())));

    // Back to computational: text is read again as if typed.
    let props = TableProps { kind: TableKind::Computational, ..props };
    assert!(s.set_table_props(id, &props));
    assert_eq!(input(&s, id, 1, 1), Some(CellInput::Number(12.5)));
    assert_eq!(input(&s, id, 2, 1), Some(CellInput::Formula("=B2".into())));
    assert_eq!(input(&s, id, 0, 0), Some(CellInput::Text("Branch".into())));

    s.undo();
    s.undo();
    let t = table(&s, id);
    assert_eq!((t.name.as_str(), t.kind, t.header_rows), ("Loans", TableKind::Computational, 1));
    assert_eq!(input(&s, id, 1, 1), Some(CellInput::Number(12.5)));

    let props = TableProps { name: "bad name".into(), kind: TableKind::Computational, header_rows: 1 };
    assert!(!s.set_table_props(id, &props), "invalid names are refused");
}

// ---- Window -----------------------------------------------------------

struct NoFiles;

impl FilePicker for NoFiles {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn harness(session: Session) -> Harness<'static, LedgerApp> {
    let app = LedgerApp::new(session, Box::new(NoFiles));
    let mut h =
        Harness::builder().with_size([1000.0, 800.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    h
}

fn menu(h: &mut Harness<'_, LedgerApp>, top: &str, item: &str) {
    h.get_by_label(top).click();
    h.run();
    h.get(by().predicate(move |n| n.label().is_some_and(|l| l == item || l.starts_with(&format!("{item} Ctrl")))))
        .click();
    h.run();
}

fn typ(h: &mut Harness<'_, LedgerApp>, text: &str) {
    h.event(Event::Text(text.into()));
    h.run();
}

fn key(h: &mut Harness<'_, LedgerApp>, m: Modifiers, k: Key) {
    h.key_press_modifiers(m, k);
    h.run();
}

/// The only (or first) table in the document.
fn first_table(h: &Harness<'_, LedgerApp>) -> Option<Table> {
    let doc = &h.state().session.doc;
    doc.blocks.iter().find_map(|b| match b.kind {
        BlockKind::Table { table } => doc.tables.get(&table).cloned(),
        _ => None,
    })
}

fn at(h: &Harness<'_, LedgerApp>, r: usize, c: usize) -> Option<CellInput> {
    let t = first_table(h)?;
    t.cell_at(r, c).map(|c| a1(&h.state().session.doc, t.id, &c.input))
}

#[test]
fn insert_a_table_type_into_cells_add_a_row_and_undo() {
    let mut h = harness(Session::default());
    menu(&mut h, "Insert", "Table…");
    assert!(h.query_by_label("Insert table").is_some(), "dialog open");
    h.get_by_label("OK").click();
    h.run();
    h.run();
    let t = first_table(&h).expect("table inserted");
    assert_eq!((t.name.as_str(), t.rows.len(), t.columns.len(), t.kind), ("Table1", 4, 3, TableKind::Computational));

    // The first cell is selected: typing replaces it, Enter stores it and moves down.
    typ(&mut h, "Region");
    assert!(h.query_by_label("Cell editor").is_some(), "typing opens the cell editor");
    key(&mut h, Modifiers::NONE, Key::Enter);
    typ(&mut h, "12.5");
    key(&mut h, Modifiers::NONE, Key::Tab);
    typ(&mut h, "=A2*2");
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(at(&h, 0, 0), Some(CellInput::Text("Region".into())));
    assert_eq!(at(&h, 1, 0), Some(CellInput::Number(12.5)));
    assert_eq!(at(&h, 1, 1), Some(CellInput::Formula("=A2*2".into())));

    menu(&mut h, "Table", "Insert row below");
    assert_eq!(first_table(&h).unwrap().rows.len(), 5);
    assert_eq!(at(&h, 1, 1), Some(CellInput::Formula("=A2*2".into())), "row inserted below the cursor (row 3)");

    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(first_table(&h).unwrap().rows.len(), 4, "undo removes the row");
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(at(&h, 1, 1), None, "undo clears the last cell typed");
    key(&mut h, Modifiers::COMMAND, Key::Z);
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert!(first_table(&h).is_some_and(|t| t.cells.is_empty()));
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert!(first_table(&h).is_none(), "and the table itself");
}

#[test]
fn click_a_cell_then_edit_extend_and_clear_with_the_keyboard() {
    let mut h = harness(Session::with_document(ledger_model::sample::document()));
    // Sample Deposits table (the first): Branch | Balance | As of; row 4 is Total.
    h.query_all_by_label("Cell A4").next().unwrap().click();
    h.run();
    typ(&mut h, "Sum");
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(at(&h, 3, 0), Some(CellInput::Text("Sum".into())));

    // Enter on the last row stays there: select A4:B4 with Shift+Right and clear both in one step.
    key(&mut h, Modifiers::SHIFT, Key::ArrowRight);
    key(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!((at(&h, 3, 0), at(&h, 3, 1)), (None, None));
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(at(&h, 3, 1), Some(CellInput::Formula("=SUM(B2:B3)".into())));
    assert_eq!(at(&h, 3, 0), Some(CellInput::Text("Sum".into())));

    // F2 edits the existing content; Escape cancels the edit.
    h.query_all_by_label("Cell B2").next().unwrap().click();
    h.run();
    key(&mut h, Modifiers::NONE, Key::F2);
    typ(&mut h, "99");
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(at(&h, 1, 1), Some(CellInput::Number(12_345_678.9)), "Escape keeps the old value");
    assert!(h.query_by_label("Cell editor").is_none());

    // Escape selects the whole table; Delete then removes it, which undo restores.
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().editor.grid.is_none());
    let name = |h: &Harness<'_, LedgerApp>| first_table(h).map(|t| t.name);
    key(&mut h, Modifiers::NONE, Key::Delete);
    assert_ne!(name(&h).as_deref(), Some("Deposits"));
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(name(&h).as_deref(), Some("Deposits"));
}

#[test]
fn table_properties_convert_to_presentation_after_a_warning() {
    let mut h = harness(Session::with_document(ledger_model::sample::document()));
    h.query_all_by_label("Cell B2").next().unwrap().click();
    h.run();
    menu(&mut h, "Table", "Table properties…");
    assert!(h.query_by_label("Table properties").is_some());
    h.get_by_label("Presentation").click();
    h.run();
    assert!(
        // The label, and the text runs it wraps into.
        h.query_all(by().predicate(|n| n.value().is_some_and(|l| l.starts_with("Every cell keeps its content")))).next().is_some(),
        "warning shown"
    );
    h.get_by_label("OK").click();
    h.run();
    let t = first_table(&h).unwrap();
    assert_eq!(t.kind, TableKind::Presentation);
    assert_eq!(at(&h, 1, 1), Some(CellInput::Text("12345678.9".into())));
    assert_eq!(at(&h, 3, 1), Some(CellInput::Text("=SUM(B2:B3)".into())));
    menu(&mut h, "Edit", "Undo");
    assert_eq!(first_table(&h).unwrap().kind, TableKind::Computational);
    assert_eq!(at(&h, 1, 1), Some(CellInput::Number(12_345_678.9)));
}

#[test]
fn left_and_right_leave_a_cell_like_a_spreadsheet() {
    let mut h = harness(Session::with_document(ledger_model::sample::document()));
    let cursor = |h: &Harness<'_, LedgerApp>| h.state().editor.grid.as_ref().map(|g| g.cursor());
    h.query_all_by_label("Cell A2").next().unwrap().click();
    h.run();
    // Typed over the cell: Right stores the text and moves on, and so does Left.
    typ(&mut h, "North");
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(at(&h, 1, 0), Some(CellInput::Text("North".into())));
    assert_eq!(cursor(&h), Some((1, 1)));
    typ(&mut h, "5");
    key(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert_eq!(at(&h, 1, 1), Some(CellInput::Number(5.0)));
    assert_eq!(cursor(&h), Some((1, 0)));

    // F2 edits in place: Left moves the caret, and leaves only from the start.
    key(&mut h, Modifiers::NONE, Key::F2);
    for _ in 0.."North".len() {
        key(&mut h, Modifiers::NONE, Key::ArrowLeft);
        assert!(h.query_by_label("Cell editor").is_some(), "the caret moves inside the text");
    }
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    key(&mut h, Modifiers::NONE, Key::ArrowLeft);
    key(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert!(h.query_by_label("Cell editor").is_none(), "Left at the start leaves the cell");
    assert_eq!(cursor(&h), Some((1, 0)), "column A has nothing to its left");

    // A typed formula keeps the arrows for its text.
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    typ(&mut h, "=1+2");
    key(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert!(h.query_by_label("Cell editor").is_some());
}

#[test]
fn dragging_across_cells_selects_them() {
    let mut h = harness(Session::with_document(ledger_model::sample::document()));
    let from = h.query_all_by_label("Cell A2").next().unwrap().rect().center();
    let to = h.query_all_by_label("Cell B3").next().unwrap().rect().center();
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    for step in 1..=4 {
        h.hover_at(from + (to - from) * step as f32 / 4.0);
        h.run();
    }
    h.drop_at(to);
    h.run();
    let g = h.state().editor.grid.clone().expect("a cell selection");
    let t = first_table(&h).unwrap();
    let (rows, cols) = g.selected(&t);
    assert_eq!((rows, cols), (t.rows[1..=2].to_vec(), vec![t.columns[0].id, t.columns[1].id]));
    assert_eq!(g.cursor(), (2, 1));
}

/// Issue 9: while a cell is being edited, the blocks below the table stay where
/// they were (the cell editor used to move the column's cursor up to the cell,
/// so the next table was drawn over the rest of this one).
#[test]
fn editing_a_cell_does_not_move_the_blocks_below() {
    let mut h = harness(Session::with_document(ledger_model::sample::document()));
    let tops = |h: &Harness<'_, LedgerApp>| h.query_all_by_label("Table block").map(|n| n.rect().top()).collect::<Vec<_>>();
    let before = tops(&h);
    assert!(before.len() >= 2, "the sample has several tables");
    h.query_all_by_label("Cell A1").next().unwrap().click();
    h.run();
    typ(&mut h, "=");
    assert!(h.query_by_label("Cell editor").is_some());
    h.run();
    assert_eq!(tops(&h), before);
}
