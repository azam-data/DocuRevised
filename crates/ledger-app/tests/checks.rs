//! P9-S8: check cells, footing checks, export warnings and display units. Made-up figures.
use std::collections::BTreeMap;

use ledger_app::Session;
use ledger_calc::show::{Flag, flag, shown};
use ledger_model::{Block, BlockKind, Cell, CellInput, Column, DisplayUnit, Document, Table, TableKind, TableStyle};

/// "Book": header; two amounts with two decimals; a total row (SUM); a
/// difference row; a ratio column in percent.
fn session(a: f64, b: f64) -> Session {
    let mut doc = Document::new("Checks");
    let id = doc.ids.table();
    let rows: Vec<_> = (0..5).map(|_| doc.ids.row()).collect();
    let mut columns: Vec<Column> = (0..3).map(|_| Column::new(doc.ids.col())).collect();
    columns[1].format = Some("#,##0.00".into());
    columns[2].format = Some("0.0%".into());
    let (c0, c1, c2) = (columns[0].id, columns[1].id, columns[2].id);
    let r = |i: usize| rows[i].0;
    let mut cells = BTreeMap::new();
    let mut put = |i: usize, c, input| {
        cells.insert((rows[i], c), Cell::new(input));
    };
    put(0, c0, CellInput::Text("Item".into()));
    put(0, c1, CellInput::Text("Amount".into()));
    put(0, c2, CellInput::Text("Share".into()));
    put(1, c1, CellInput::Number(a));
    put(1, c2, CellInput::Number(0.25));
    put(2, c1, CellInput::Number(b));
    put(3, c1, CellInput::Formula(format!("=SUM([t{0}!r{1}c{3}:r{2}c{3}])", id.0, r(1), r(2), c1.0)));
    put(4, c1, CellInput::Formula(format!("=[t{0}!r{1}c{3}]-[t{0}!r{2}c{3}]-[t{0}!r{4}c{3}]", id.0, r(3), r(1), c1.0, r(2))));
    let style = TableStyle { total_row: false, footing: true, ..TableStyle::default() };
    let t = Table { id, name: "Book".into(), kind: TableKind::Computational, rows, columns, header_rows: 1, style, merges: vec![], cells };
    doc.tables.insert(id, t);
    let bid = doc.ids.block();
    doc.blocks.push(Block { id: bid, kind: BlockKind::Table { table: id } });
    Session::with_document(doc)
}

fn table(s: &Session) -> Table {
    s.doc.tables.values().next().unwrap().clone()
}

fn shows(s: &Session, r: usize, c: usize) -> String {
    let t = table(s);
    let (row, col) = (t.rows[r], t.columns[c].id);
    shown(s.calc(), &t, row, col, &t.cell(row, col).unwrap().input)
}

#[test]
fn a_check_cell_is_green_at_zero_and_red_otherwise() {
    let mut s = session(100.0, 50.0);
    let t = table(&s);
    let (diff, col) = (t.rows[4], t.columns[1].id);
    assert!(s.toggle_check(t.id, &[diff], &[col]));
    assert_eq!(flag(s.calc(), &table(&s), diff, col), Flag::Green);
    assert!(s.export_warnings().is_empty());
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(src.contains(r#"("0.00", "r", 1, "ok")"#), "green on the page");
    let pdf = std::env::temp_dir().join(format!("ledger-check-{}.pdf", std::process::id()));
    ledger_app::export::export_pdf(&s, &pdf).expect("Typst takes the green flag");
    let _ = std::fs::remove_file(pdf);

    // A typed number instead of the formula: the check fails.
    assert!(s.set_cell_text(t.id, diff, col, "0.5"));
    assert!(s.doc.tables[&t.id].cell(diff, col).unwrap().check, "typing keeps the mark");
    assert_eq!(flag(s.calc(), &table(&s), diff, col), Flag::Red);
    let w = s.export_warnings();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].text, "Book B5: check is not zero (0.50)");
    assert_eq!(w[0].block, Some(s.doc.blocks[0].id));
    s.undo();
    s.undo();
    assert!(!s.doc.tables[&t.id].cell(diff, col).unwrap().check);
}

#[test]
fn footing_compares_the_rounded_numbers_with_the_rounded_total() {
    // 1.004 + 2.004 = 3.008: the rows show 1.00 and 2.00, the total 3.01.
    let mut s = session(1.004, 2.004);
    assert!(s.export_warnings().is_empty(), "no totals row, no footing check");
    let t = table(&s);
    let style = TableStyle { total_row: true, ..t.style.clone() };
    // The difference row would be the totals row: drop it so the SUM row is last.
    assert!(s.delete_rows(t.id, &[t.rows[4]]));
    assert!(s.set_table_style(t.id, &style));
    let w = s.export_warnings();
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].text, "Book B4: total 3.01 does not foot, the rows above add up to 3.00");
    let t = table(&s);
    assert_eq!(flag(s.calc(), &t, t.rows[3], t.columns[1].id), Flag::Red);
    assert!(s.set_table_style(t.id, &TableStyle { footing: false, ..style }));
    assert!(s.export_warnings().is_empty());
}

#[test]
fn display_units_scale_shown_numbers_only() {
    let mut s = session(1_234_567.0, 2_000_000.0);
    assert_eq!(shows(&s, 1, 1), "1,234,567.00");
    assert!(s.set_display_unit(DisplayUnit::Million));
    assert_eq!(shows(&s, 1, 1), "1.23");
    assert_eq!(shows(&s, 3, 1), "3.23", "formula results too");
    assert_eq!(shows(&s, 1, 2), "25.0%", "percentages stay");
    assert_eq!(shows(&s, 0, 1), "Amount");
    let t = table(&s);
    assert_eq!(t.cell(t.rows[1], t.columns[1].id).unwrap().input, CellInput::Number(1_234_567.0), "the cell keeps its value");
    assert_eq!(t.style.caption_in(s.calc().doc_unit()).as_deref(), Some("figures in million"));
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(src.contains("unit: \"figures in million\"") && src.contains("\"1.23\""));

    // The table's own unit wins over the document's.
    let style = TableStyle { display_unit: Some(DisplayUnit::Lakh), ..t.style.clone() };
    assert!(s.set_table_style(t.id, &style));
    assert_eq!(shows(&s, 1, 1), "12.35");
    assert_eq!(table(&s).style.caption_in(s.calc().doc_unit()).as_deref(), Some("figures in lakh"));
    s.undo();
    s.undo();
    assert_eq!(shows(&s, 1, 1), "1,234,567.00");
    assert!(!s.set_display_unit(DisplayUnit::Absolute), "already absolute");
}

#[test]
fn check_marks_and_units_survive_save_and_open() {
    let mut s = session(5.0, 5.0);
    let t = table(&s);
    s.toggle_check(t.id, &[t.rows[4]], &[t.columns[1].id]);
    s.set_display_unit(DisplayUnit::Crore);
    let dir = std::env::temp_dir().join(format!("ledger-checks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("c.ldg");
    ledger_io::save(&s.doc, &path).unwrap();
    let back = ledger_io::open(&path).unwrap().doc;
    assert_eq!(back.meta.display_unit, Some(DisplayUnit::Crore));
    let bt = back.tables.values().next().unwrap();
    assert!(bt.cell(t.rows[4], t.columns[1].id).unwrap().check);
    assert!(bt.style.footing);
    let _ = std::fs::remove_dir_all(dir);
}
