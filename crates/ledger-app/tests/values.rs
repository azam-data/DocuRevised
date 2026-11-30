//! Formula cells show their computed values, kept in step with every edit,
//! undo and redo. Made-up figures only.

use ledger_app::Session;
use ledger_app::number_format::shown;
use ledger_model::{TableId, sample};

fn rates(s: &Session) -> TableId {
    s.doc.tables.values().find(|t| t.name == "Rates").unwrap().id
}

/// What the cell at display position (r, c) shows.
fn text(s: &Session, id: TableId, r: usize, c: usize) -> String {
    let t = &s.doc.tables[&id];
    let (row, col) = (t.rows[r], t.columns[c].id);
    let input = t.cell(row, col).map(|c| c.input.clone()).unwrap_or(ledger_model::CellInput::Blank);
    shown(s.calc(), t, row, col, &input)
}

#[test]
fn sample_totals_show_values_in_their_formats() {
    let s = Session::with_document(sample::document());
    let id = rates(&s);
    assert_eq!(text(&s, id, 5, 1), "10,97,141.55");
    assert_eq!(text(&s, id, 5, 2), "100.0%");
    assert_eq!(text(&s, id, 2, 5), "0.25%");
    assert_eq!(text(&s, id, 4, 5), "(0.25%)");
    assert_eq!(text(&s, id, 1, 5), "-", "zero change shows a dash");
}

#[test]
fn edits_and_undo_recalculate() {
    let mut s = Session::with_document(sample::document());
    let id = rates(&s);
    let t = s.doc.tables[&id].clone();
    let (row, col) = (t.rows[1], t.columns[1].id);
    assert!(s.set_cell_text(id, row, col, "452,310.75"));
    assert_eq!(text(&s, id, 5, 1), "10,97,142.05");
    // A formula typed as A1 text calculates, and edits show it as typed.
    let (row, col) = (t.rows[5], t.columns[3].id);
    assert!(s.set_cell_text(id, row, col, "=D2+d3"));
    assert_eq!(text(&s, id, 5, 3), "10.75%");
    let input = s.doc.tables[&id].cell(row, col).unwrap().input.clone();
    assert_eq!(ledger_app::table_edit::edit_text(&s.doc, id, &input), "=D2+D3");
    assert!(s.undo() && s.undo());
    assert_eq!(text(&s, id, 5, 1), "10,97,141.55");
    assert_eq!(text(&s, id, 5, 3), "");
    assert!(s.redo());
    assert_eq!(text(&s, id, 5, 1), "10,97,142.05");
}
