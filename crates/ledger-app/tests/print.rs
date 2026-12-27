//! P11-S9: tables that do not print. Made-up figures.

use ledger_app::Session;
use ledger_calc::show;
use ledger_model::{Block, BlockKind, Column, Document, Table, TableId, TableKind, TableStyle};

fn add(doc: &mut Document, name: &str) -> TableId {
    let id = doc.ids.table();
    let t = Table {
        id,
        name: name.into(),
        kind: TableKind::Computational,
        rows: (0..2).map(|_| doc.ids.row()).collect(),
        columns: (0..2).map(|_| Column::new(doc.ids.col())).collect(),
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

fn set(s: &mut Session, t: TableId, r: usize, text: &str) {
    let table = &s.doc.tables[&t];
    let (row, col) = (table.rows[r], table.columns[0].id);
    s.set_cell_text(t, row, col, text);
}

#[test]
fn a_hidden_table_leaves_print_but_still_calculates_and_is_saved() {
    let mut doc = Document::new("Print");
    let (data, shown) = (add(&mut doc, "Data"), add(&mut doc, "Summary"));
    let mut s = Session::with_document(doc);
    set(&mut s, data, 0, "123456");
    set(&mut s, shown, 0, "=Data!A1*2");
    let printed = |s: &Session| ledger_layout::typst_source(&s.doc, s.calc()).contains("123,456");
    let shows = |s: &Session| {
        let t = &s.doc.tables[&shown];
        show::cell_shown(s.calc(), t, t.rows[0], t.columns[0].id)
    };
    let before = shows(&s);
    assert!(s.set_table_print(data, false));
    assert!(!s.calc().prints_table(data));
    assert!(!printed(&s));
    assert!(!ledger_layout::plain_text(&s.doc, s.calc()).contains("123,456"));
    assert!(!ledger_layout::typst_source(&s.doc, s.calc()).contains("Table Data as"));
    assert_eq!(shows(&s), before);
    let path = std::env::temp_dir().join(format!("ledger-print-{}.ldg", std::process::id()));
    ledger_io::save(&s.doc, &path).unwrap();
    assert_eq!(ledger_io::open(&path).unwrap().doc.unprinted, s.doc.unprinted);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(ledger_io::backup_path(&path));
    s.undo();
    assert!(s.calc().prints_table(data));
}
