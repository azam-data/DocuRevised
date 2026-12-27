//! P11-S5: error notes, the loop of a circular reference, the list of problems,
//! and the trace of what a cell uses. Made-up figures.
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_calc::CellAt;
use ledger_model::{Block, BlockKind, Column, Document, Table, TableId, TableKind, TableStyle};

fn add(doc: &mut Document, name: &str) -> TableId {
    let id = doc.ids.table();
    let t = Table {
        id,
        name: name.into(),
        kind: TableKind::Computational,
        rows: (0..4).map(|_| doc.ids.row()).collect(),
        columns: (0..3).map(|_| Column::new(doc.ids.col())).collect(),
        header_rows: 0,
        style: TableStyle::default(),
        merges: vec![],
        cells: Default::default(),
    };
    doc.tables.insert(id, t);
    let bid = doc.ids.block();
    doc.blocks.push(Block { id: bid, kind: BlockKind::Table { table: id } });
    id
}

fn session() -> (Session, TableId, TableId) {
    let mut doc = Document::new("Problems");
    let (a, b) = (add(&mut doc, "Rates"), add(&mut doc, "Summary"));
    (Session::with_document(doc), a, b)
}

/// `B2` of a table.
fn at(s: &Session, table: TableId, a1: &str) -> CellAt {
    let t = &s.doc.tables[&table];
    let col = (a1.as_bytes()[0] - b'A') as usize;
    let row: usize = a1[1..].parse().unwrap();
    CellAt { table, row: t.rows[row - 1], col: t.columns[col].id }
}

fn set(s: &mut Session, table: TableId, a1: &str, text: &str) {
    let c = at(s, table, a1);
    assert!(s.set_cell_text(table, c.row, c.col, text), "{a1}");
}

fn note(s: &Session, table: TableId, a1: &str) -> String {
    let c = at(s, table, a1);
    s.error_note(table, c.row, c.col).unwrap()
}

#[test]
fn a_note_says_what_happened_where_and_how_to_fix_it() {
    let (mut s, a, b) = session();
    set(&mut s, a, "A1", "=1/A2");
    set(&mut s, b, "A1", "=Rates!A1+1");
    assert_eq!(
        note(&s, a, "A1"),
        "#DIV/0! in this cell: the formula divides by zero or by a blank cell. Fill in the divisor, or wrap the formula in IFERROR."
    );
    assert!(note(&s, b, "A1").starts_with("#DIV/0! from Rates!A1: "));
}

#[test]
fn a_circular_reference_shows_its_loop() {
    let (mut s, a, b) = session();
    set(&mut s, a, "A1", "=B1");
    set(&mut s, a, "B1", "=Summary!A1");
    set(&mut s, b, "A1", "=Rates!A1");
    let n = note(&s, a, "A1");
    assert!(n.starts_with("#CYCLE!"), "{n}");
    assert!(n.contains("Rates!A1") && n.contains("Rates!B1") && n.contains("Summary!A1") && n.contains('\u{2192}'), "{n}");
    let path = s.cycle_path(at(&s, a, "A1")).unwrap();
    assert_eq!(path.len(), 4);
    assert_eq!(path.first(), path.last());
}

#[test]
fn problems_list_every_error_with_the_starting_cells_first() {
    let (mut s, a, b) = session();
    assert!(s.problems().is_empty());
    set(&mut s, b, "A1", "=Rates!C3+1");
    set(&mut s, a, "A2", "=A1+1");
    set(&mut s, a, "C3", "=1/0");
    set(&mut s, b, "B2", "=NOSUCH(1)");
    let list = s.problems();
    let places: Vec<(&str, bool)> = list.iter().map(|p| (p.place.as_str(), p.starts_here)).collect();
    assert_eq!(places, [("Rates!C3", true), ("Summary!B2", true), ("Summary!A1", false)]);
}

#[test]
fn a_trace_goes_across_tables_and_marks_where_the_error_starts() {
    let (mut s, a, b) = session();
    set(&mut s, a, "A1", "5");
    set(&mut s, a, "A2", "=1/0");
    set(&mut s, a, "B1", "=SUM(A1:A2)");
    set(&mut s, b, "A1", "=Rates!B1*2");
    let tree = s.trace(at(&s, b, "A1"), false).unwrap();
    assert_eq!((tree.place.as_str(), tree.error, tree.source), ("Summary!A1", true, false));
    let sum = &tree.children[0];
    assert_eq!(sum.place, "Rates!B1");
    // The error comes first.
    let below: Vec<(&str, &str, bool)> = sum.children.iter().map(|c| (c.place.as_str(), c.shows.as_str(), c.source)).collect();
    assert_eq!(below, [("Rates!A2", "#DIV/0!", true), ("Rates!A1", "5", false)]);
    let up = s.trace(at(&s, a, "A1"), true).unwrap();
    assert_eq!(up.children[0].place, "Rates!B1");
    assert_eq!(up.children[0].children[0].place, "Summary!A1");
}

#[test]
fn a_filled_cell_traces_to_its_formula() {
    let (mut s, a, _) = session();
    set(&mut s, a, "A1", "=SEQUENCE(3)");
    assert_eq!(s.precedents(at(&s, a, "A2")), [at(&s, a, "A1")]);
}

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

#[test]
fn the_panel_lists_errors_and_opens_a_trace() {
    let (mut s, a, b) = session();
    set(&mut s, a, "A1", "=1/0");
    set(&mut s, b, "A1", "=Rates!A1");
    let mut app = LedgerApp::new(s, Box::new(NoPicker));
    app.set_page_mode(true);
    let mut h = Harness::builder().with_size([1400.0, 700.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.step();
    let click = |h: &mut Harness<'_, LedgerApp>, label: &str| {
        h.get_by_label(label).click();
        h.step();
        h.step();
    };
    click(&mut h, "Review");
    click(&mut h, "Problems");
    assert!(h.query_by_label("Summary!A1").is_some());
    h.get_all_by_label("Trace").next().unwrap().click();
    h.step();
    h.step();
    assert!(h.query_by_label("What uses it").is_some());
    assert!(h.query_by_label("error starts here").is_some());
    click(&mut h, "Close");
    assert!(h.query_by_label("What uses it").is_none());
}
