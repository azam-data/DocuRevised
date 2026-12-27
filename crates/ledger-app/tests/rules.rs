//! P11-S7: conditional formatting. Made-up figures.

use ledger_app::{Session, TestKind};
use ledger_model::{Block, BlockKind, Column, Document, Rgb, Table, TableId, TableKind, TableStyle};

const RED: Rgb = Rgb(0xC0, 0, 0);
const AMBER: Rgb = Rgb(0xFF, 0xE5, 0x99);

fn add(doc: &mut Document, name: &str) -> TableId {
    let id = doc.ids.table();
    let t = Table {
        id,
        name: name.into(),
        kind: TableKind::Computational,
        rows: (0..4).map(|_| doc.ids.row()).collect(),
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

/// Funds A1:A4 = -5, 50, =A2*3, blank; Limits A1 = 100.
fn session() -> (Session, TableId, TableId) {
    let mut doc = Document::new("Rules");
    let (f, l) = (add(&mut doc, "Funds"), add(&mut doc, "Limits"));
    let mut s = Session::with_document(doc);
    set(&mut s, f, 0, 0, "-5");
    set(&mut s, f, 1, 0, "50");
    set(&mut s, f, 2, 0, "=A2*3");
    set(&mut s, l, 0, 0, "100");
    (s, f, l)
}

fn set(s: &mut Session, t: TableId, r: usize, c: usize, text: &str) {
    let table = &s.doc.tables[&t];
    let (row, col) = (table.rows[r], table.columns[c].id);
    s.set_cell_text(t, row, col, text);
}

fn text(s: &Session, t: TableId, r: usize) -> Option<Rgb> {
    let table = &s.doc.tables[&t];
    s.calc().look(t, table.rows[r], table.columns[0].id).text
}

fn fill(s: &Session, t: TableId, r: usize) -> Option<Rgb> {
    let table = &s.doc.tables[&t];
    s.calc().look(t, table.rows[r], table.columns[0].id).fill
}

fn rule(s: &mut Session, t: TableId, kind: TestKind, limit: &str, text: Option<Rgb>, fill: Option<Rgb>) -> bool {
    let rows = s.doc.tables[&t].rows.clone();
    let col = s.doc.tables[&t].columns[0].id;
    s.add_rule(t, &rows, &[col], kind, [limit, ""], text, fill)
}

#[test]
fn rules_colour_numbers_and_follow_a_limit_cell() {
    let (mut s, f, l) = session();
    assert!(rule(&mut s, f, TestKind::Negative, "", Some(RED), None));
    assert!(rule(&mut s, f, TestKind::Above, "Limits!A1", None, Some(AMBER)));
    assert_eq!([text(&s, f, 0), text(&s, f, 1), text(&s, f, 3)], [Some(RED), None, None]);
    assert_eq!([fill(&s, f, 1), fill(&s, f, 2), fill(&s, f, 3)], [None, Some(AMBER), None]);
    set(&mut s, l, 0, 0, "200");
    assert_eq!(fill(&s, f, 2), None);
    s.undo();
    assert_eq!(fill(&s, f, 2), Some(AMBER));
    assert_eq!(s.rules_of(f)[1].1, "A1:A4: above Limits!$A$1");
    assert!(s.remove_rule(0));
    assert_eq!(text(&s, f, 0), None);
}

#[test]
fn a_rule_follows_its_cells_through_an_inserted_row_and_is_saved() {
    let (mut s, f, _) = session();
    assert!(rule(&mut s, f, TestKind::Below, "0", Some(RED), None));
    assert!(!rule(&mut s, f, TestKind::Above, "lots", Some(RED), None));
    s.insert_row(f, 1).unwrap();
    set(&mut s, f, 1, 0, "-1");
    assert_eq!(text(&s, f, 1), Some(RED));
    let dir = std::env::temp_dir().join(format!("ledger-rules-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (ldg, xlsx) = (dir.join("r.ldg"), dir.join("r.xlsx"));
    ledger_io::save(&s.doc, &ldg).unwrap();
    assert_eq!(ledger_io::open(&ldg).unwrap().doc.rules, s.doc.rules);
    ledger_io::xlsx_export::export_xlsx(&s.doc, s.calc(), &xlsx).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}
