//! P3-S4: inline fields in paragraphs.

use std::time::Instant;

use ledger_app::field::field_text;
use ledger_app::session::Session;
use ledger_model::*;

fn sample_field(s: &Session) -> (TableId, RowId, ColId) {
    let BlockKind::Paragraph { para } = &s.doc.blocks[2].kind else { panic!() };
    let Some(Run::Field { table, row, col }) = para.runs.iter().find(|r| matches!(r, Run::Field { .. })) else {
        panic!("no field")
    };
    (*table, *row, *col)
}

#[test]
fn a_field_shows_the_cell_value_under_its_format_and_follows_edits() {
    let mut s = Session::with_document(sample::document());
    let f = sample_field(&s);
    let before = field_text(&s, f);
    assert!(before.contains("1,23,45,67"), "lakh grouping from the column format: {before}");
    let (t, _, c) = f;
    let dhaka = s.doc.tables[&t].rows[1];
    s.set_cell_text(t, dhaka, c, "100");
    assert_eq!(field_text(&s, f), "100.10");
    s.undo();
    assert_eq!(field_text(&s, f), before);
}

#[test]
fn a_field_for_a_deleted_cell_shows_ref_error() {
    let s = Session::with_document(sample::document());
    let (t, r, _) = sample_field(&s);
    assert_eq!(field_text(&s, (t, r, ColId(9999))), "#REF!");
}

#[test]
fn insert_field_is_one_undo_step_and_refuses_presentation_tables() {
    let mut s = Session::with_document(sample::document());
    let (t, r, c) = sample_field(&s);
    let para = s.doc.blocks[2].id;
    let before = s.doc.clone();
    let caret = s.insert_field(para, 0, t, r, c).unwrap();
    assert_eq!(caret, ledger_app::Caret::at(para, 1));
    let BlockKind::Paragraph { para: p } = &s.doc.blocks[2].kind else { panic!() };
    assert!(matches!(p.runs[0], Run::Field { .. }), "new field leads the paragraph");
    assert!(s.undo());
    assert_eq!(s.doc, before);

    s.doc.tables.get_mut(&t).unwrap().kind = TableKind::Presentation;
    assert!(s.insert_field(para, 0, t, r, c).is_none());
}

/// Acceptance (target): one input changes and 5,000 dependent cells plus a
/// sentence update within 100 ms.
#[test]
fn a_rate_change_updates_5000_cells_and_a_sentence_quickly() {
    let mut doc = Document::new("Perf");
    let mut h = History::default();
    let mk = |doc: &mut Document, name: &str, rows: usize, cols: usize| {
        let rows: Vec<_> = (0..rows).map(|_| doc.ids.row()).collect();
        let columns: Vec<Column> = (0..cols).map(|_| Column::new(doc.ids.col())).collect();
        Table {
            id: doc.ids.table(),
            name: name.into(),
            kind: TableKind::Computational,
            rows,
            columns,
            header_rows: 0,
            style: Default::default(),
            merges: vec![],
            cells: Default::default(),
        }
    };
    let mut rate = mk(&mut doc, "Rates", 1, 1);
    let key = (rate.rows[0], rate.columns[0].id);
    rate.cells.insert(key, Cell::new(CellInput::Number(0.05)));
    let rate_id = rate.id;
    let b = doc.ids.block();
    h.apply(&mut doc, Command::AddTable { index: 0, block: b, table: rate }).unwrap();
    for n in 0..3 {
        let mut t = mk(&mut doc, &format!("Dep{n}"), 50, 33);
        for r in t.rows.clone() {
            for c in t.columns.clone() {
                let f = format!("=[t{}!r{}c{}]*2", rate_id.0, key.0.0, key.1.0);
                t.cells.insert((r, c.id), Cell::new(CellInput::Formula(f)));
            }
        }
        let b = doc.ids.block();
        h.apply(&mut doc, Command::AddTable { index: 1, block: b, table: t }).unwrap();
    }
    let mut s = Session::with_document(doc);
    let last = s.doc.tables.values().last().unwrap();
    let probe = (last.id, last.rows[49], last.columns[32].id);
    assert_eq!(field_text(&s, probe), "0.1");
    let t0 = Instant::now();
    s.set_cell_text(rate_id, key.0, key.1, "0.07");
    let text = field_text(&s, probe);
    let ms = t0.elapsed().as_millis();
    assert_eq!(text, "0.14");
    eprintln!("recalc of ~5000 cells + field: {ms} ms");
    assert!(ms < 1000, "target 100 ms, hard limit 1 s: {ms} ms");
}
