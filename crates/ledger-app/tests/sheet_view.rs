//! P11-S8: filters and the sheet view. Made-up figures.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::more_actions::More;
use ledger_app::{Action, Caret, FilePicker, LedgerApp, Session};
use ledger_calc::show;
use ledger_model::{Block, BlockKind, Column, Condition, Document, Table, TableId, TableKind, TableStyle};

fn add(doc: &mut Document, name: &str) -> TableId {
    let id = doc.ids.table();
    let t = Table {
        id,
        name: name.into(),
        kind: TableKind::Computational,
        rows: (0..5).map(|_| doc.ids.row()).collect(),
        columns: (0..2).map(|_| Column::new(doc.ids.col())).collect(),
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

/// A header, rows north 30, south 10, north 20, and a SUBTOTAL row.
fn session() -> (Session, TableId) {
    let mut doc = Document::new("Sheet");
    let t = add(&mut doc, "Funds");
    let mut s = Session::with_document(doc);
    for (r, c, text) in [
        (0, 0, "Zone"),
        (1, 0, "north"),
        (2, 0, "south"),
        (3, 0, "north"),
        (1, 1, "30"),
        (2, 1, "10"),
        (3, 1, "20"),
        (4, 1, "=SUBTOTAL(9,B2:B4)"),
    ] {
        let table = &s.doc.tables[&t];
        let (row, col) = (table.rows[r], table.columns[c].id);
        s.set_cell_text(t, row, col, text);
    }
    (s, t)
}

fn total(s: &Session, t: TableId) -> String {
    let table = &s.doc.tables[&t];
    show::cell_shown(s.calc(), table, table.rows[4], table.columns[1].id)
}

#[test]
fn a_filter_hides_rows_from_subtotal_and_print_and_is_undone() {
    let (mut s, t) = session();
    let (zone, south) = (s.doc.tables[&t].columns[0].id, s.doc.tables[&t].rows[2]);
    assert_eq!(total(&s, t), "60");
    assert_eq!(s.column_values(t, zone), ["north", "south"]);
    assert!(s.set_column_filter(t, zone, Some(Condition::OneOf(vec!["north".into()]))));
    assert!(s.calc().is_hidden(t, south) && !s.calc().prints_row(t, south));
    assert_eq!(total(&s, t), "50");
    assert!(s.set_print_all(t, true));
    assert!(s.calc().prints_row(t, south));
    let path = std::env::temp_dir().join(format!("ledger-filter-{}.ldg", std::process::id()));
    ledger_io::save(&s.doc, &path).unwrap();
    assert_eq!(ledger_io::open(&path).unwrap().doc.filters, s.doc.filters);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(ledger_io::backup_path(&path));
    s.undo();
    s.undo();
    assert_eq!(total(&s, t), "60");
    assert!(!s.calc().is_hidden(t, south));
}

#[test]
fn a_number_filter_follows_an_edit() {
    let (mut s, t) = session();
    let col = s.doc.tables[&t].columns[1].id;
    assert!(s.set_column_filter(t, col, Some(Condition::Above("15".into()))));
    assert_eq!(total(&s, t), "50");
    let row = s.doc.tables[&t].rows[2];
    s.set_cell_text(t, row, col, "40");
    assert_eq!(total(&s, t), "90");
}

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<std::path::PathBuf> {
        None
    }
}

#[test]
fn the_sheet_view_opens_shows_cells_and_closes() {
    let (s, t) = session();
    let block = s.doc.blocks[0].id;
    let mut h = Harness::builder().with_size([1000.0, 700.0]).build_ui_state(
        |ui, app: &mut LedgerApp| app.show(ui),
        LedgerApp::new(s, Box::new(NoPicker)),
    );
    let ctx = h.ctx.clone();
    h.state_mut().editor.current = Some(Caret::Block(block));
    h.state_mut().run(&ctx, Action::More(More::SheetView));
    h.run();
    h.get_by_label("Sheet cell B2");
    h.get_by_label("Column A menu");
    h.get_by_label("Close sheet view").click();
    h.run();
    assert!(h.query_by_label("Sheet cell B2").is_none());
}
