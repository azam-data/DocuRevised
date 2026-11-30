//! P5-S3: a chart's range follows row and column deletes and moves like a
//! formula range. Made-up figures.

use ledger_app::Session;
use ledger_chart::chart_data;
use ledger_model::{ChartSpec, sample};

fn setup() -> (Session, ChartSpec) {
    let mut s = Session::with_document(sample::document());
    let mut spec = s.doc.charts.values().next().unwrap().clone();
    // The whole table, so that its last row and column are the corners.
    let t = &s.doc.tables[&spec.range.table];
    let h = t.header_rows as usize;
    spec.range.top = t.rows[h];
    spec.range.bottom = *t.rows.last().unwrap();
    spec.range.left = t.columns[0].id;
    spec.range.right = t.columns.last().unwrap().id;
    assert!(s.set_chart(spec.clone()));
    (s, spec)
}

fn chart(s: &Session, spec: &ChartSpec) -> ChartSpec {
    s.doc.charts[&spec.id].clone()
}

fn shows(s: &Session, spec: &ChartSpec) -> bool {
    chart_data(&s.doc, s.calc(), &chart(s, spec)).is_ok()
}

#[test]
fn deleting_the_last_row_moves_the_bottom_corner_up_and_undo_restores() {
    let (mut s, spec) = setup();
    let t = &s.doc.tables[&spec.range.table];
    let (last, before_last) = (t.rows[t.rows.len() - 1], t.rows[t.rows.len() - 2]);
    assert_eq!(spec.range.bottom, last);
    let before = s.doc.charts.clone();
    assert!(s.delete_rows(spec.range.table, &[last]));
    assert_eq!(chart(&s, &spec).range.bottom, before_last);
    assert!(shows(&s, &spec));
    assert!(s.undo());
    assert_eq!(s.doc.charts, before);
}

#[test]
fn deleting_the_last_column_moves_the_right_corner_in() {
    let (mut s, spec) = setup();
    let t = &s.doc.tables[&spec.range.table];
    let cols: Vec<_> = t.columns.iter().map(|c| c.id).collect();
    let (last, prev) = (*cols.last().unwrap(), cols[cols.len() - 2]);
    assert_eq!(spec.range.right, last);
    assert!(s.delete_columns(spec.range.table, &[last]));
    assert_eq!(chart(&s, &spec).range.right, prev);
    assert!(shows(&s, &spec));
    assert!(s.undo());
    assert_eq!(chart(&s, &spec).range.right, last);
}

#[test]
fn moving_rows_inside_the_range_keeps_the_chart_on_the_same_block() {
    let (mut s, spec) = setup();
    let t = &s.doc.tables[&spec.range.table];
    let h = t.header_rows as usize;
    let (top, bottom) = (spec.range.top, spec.range.bottom);
    // Move the last body row up one place: the corner row changes, the chart
    // still covers the same rows.
    let n = t.rows.len();
    assert!(s.move_rows(spec.range.table, n - 1, n - 1, true));
    let c = chart(&s, &spec).range;
    let t = &s.doc.tables[&spec.range.table];
    let lo = t.row_index(c.top).unwrap();
    let hi = t.row_index(c.bottom).unwrap();
    assert_eq!((lo, hi), (t.row_index(top).unwrap().min(lo), n - 1));
    assert!(h <= lo && shows(&s, &spec));
    assert!(s.undo());
    assert_eq!(chart(&s, &spec).range.bottom, bottom);
}

#[test]
fn editing_a_cell_changes_the_chart_and_the_pdf_source() {
    use ledger_chart::chart_svg;
    let (mut s, spec) = setup();
    let c = chart(&s, &spec);
    let t = &s.doc.tables[&c.range.table];
    let (row, col) = (c.range.top, t.columns[1].id);
    let before = chart_svg(&s.doc, s.calc(), &c);
    let src_before = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(s.set_cell_text(c.range.table, row, col, "98765"));
    assert_ne!(chart_svg(&s.doc, s.calc(), &c), before);
    assert_ne!(ledger_layout::typst_source(&s.doc, s.calc()), src_before);
}
