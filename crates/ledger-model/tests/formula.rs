//! Formulas store references by id and show them as A1 text. Dummy data.

use ledger_model::formula::{from_a1, sheet_name, to_a1};
use ledger_model::*;

fn rates(doc: &Document) -> &Table {
    doc.tables.values().find(|t| t.name == "Rates").unwrap()
}

fn deposits(doc: &Document) -> &Table {
    doc.tables.values().find(|t| t.name == "Deposits").unwrap()
}

fn round_trip(doc: &Document, own: TableId, text: &str) -> String {
    to_a1(doc, own, &from_a1(doc, own, text))
}

#[test]
fn references_are_stored_by_id_and_shown_as_typed() {
    let doc = sample::document();
    let r = rates(&doc);
    let stored = from_a1(&doc, r.id, "=SUM(B2:B5)*2");
    let want = format!("=SUM([r{}c{}:r{}c{}])*2", r.rows[1].0, r.columns[1].id.0, r.rows[4].0, r.columns[1].id.0);
    assert_eq!(stored, want);
    assert_eq!(to_a1(&doc, r.id, &stored), "=SUM(B2:B5)*2");
    for text in [
        "=B2-E2",
        "=SUM(B2:D3)",
        "=Deposits!B2*Rates!C3",
        "=IF(A1>0,\"B2 stays text\",LOG10(B2))",
        "=1E5+2.5E-3+B3",
        "=TRUE+FALSE",
    ] {
        let want = text.replace("Rates!", "");
        assert_eq!(round_trip(&doc, r.id, text), want, "{text}");
    }
}

#[test]
fn typing_is_forgiving_about_case_dollars_and_corner_order() {
    let doc = sample::document();
    let r = rates(&doc);
    assert_eq!(round_trip(&doc, r.id, "=sum($b$2:b5)"), "=sum($B$2:B5)");
    assert_eq!(round_trip(&doc, r.id, "=SUM(B5:B2)"), "=SUM(B2:B5)");
    assert_eq!(round_trip(&doc, r.id, "=deposits!b2"), "=Deposits!B2");
    assert_eq!(round_trip(&doc, r.id, "='Deposits'!B2"), "=Deposits!B2");
}

#[test]
fn references_outside_a_table_are_ref_errors() {
    let doc = sample::document();
    let r = rates(&doc);
    assert_eq!(round_trip(&doc, r.id, "=B99"), "=#REF!");
    assert_eq!(round_trip(&doc, r.id, "=Nowhere!B2"), "=#REF!");
    assert_eq!(round_trip(&doc, r.id, "=SUM(B2:B99)"), "=SUM(B2:B6)", "a range is cut at the table's edge");
    assert_eq!(round_trip(&doc, r.id, "=SUM(Z2:Z9)"), "=SUM(#REF!)");
}

#[test]
fn references_follow_moved_rows_and_renamed_tables() {
    let mut doc = sample::document();
    let (rid, did) = (rates(&doc).id, deposits(&doc).id);
    let stored = from_a1(&doc, did, "=Rates!B3+B2");
    // Insert a row at the top of Rates and rename it: the reference follows.
    let row = doc.ids.row();
    Command::InsertRow { table: rid, at: 0, row, cells: vec![] }.apply(&mut doc).unwrap();
    Command::RenameTable { id: rid, name: "Policy".into() }.apply(&mut doc).unwrap();
    assert_eq!(to_a1(&doc, did, &stored), "=Policy!B4+B2");
    // Delete the referenced row: the reference shows #REF!.
    let row3 = doc.tables[&rid].rows[3];
    Command::DeleteRow { table: rid, row: row3 }.apply(&mut doc).unwrap();
    assert_eq!(to_a1(&doc, did, &stored), "=#REF!+B2");
}

#[test]
fn sample_formulas_are_stored_by_id() {
    let doc = sample::document();
    let r = rates(&doc);
    let total = r.cell(r.rows[5], r.columns[1].id).unwrap();
    let CellInput::Formula(f) = &total.input else { panic!("formula expected") };
    assert!(f.starts_with("=SUM([r"), "{f}");
    assert_eq!(to_a1(&doc, r.id, f), "=SUM(B2:B5)");
}

#[test]
fn names_that_look_like_cells_are_quoted() {
    assert_eq!(sheet_name("Rates"), "Rates");
    assert_eq!(sheet_name("Q1"), "'Q1'");
    assert_eq!(sheet_name("Branch data"), "'Branch data'");
    assert_eq!(sheet_name("R2C3"), "'R2C3'");
    assert_eq!(sheet_name("c5"), "'c5'");
    assert_eq!(sheet_name("Credit"), "Credit");
}
