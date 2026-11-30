//! P5-S2: charts from a cell selection, the chart dialog's settings, two charts
//! side by side, and the editor's raster preview. Made-up figures.

use ledger_app::chart_edit::Side;
use ledger_app::{Caret, Session};
use ledger_model::{BlockId, BlockKind, ChartKind, sample};

/// Undo does not rewind the id counter; everything else is back.
fn same(a: &Session, b: &ledger_model::Document) -> bool {
    a.doc.blocks == b.blocks && a.doc.charts == b.charts && a.doc.tables == b.tables
}

fn sample_session() -> (Session, BlockId) {
    let s = Session::with_document(sample::document());
    let chart = s.doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Chart { .. })).unwrap().id;
    (s, chart)
}

/// A second chart straight below the sample's chart.
fn with_two_charts() -> (Session, BlockId, BlockId) {
    let (mut s, first) = sample_session();
    let chart = s.doc.charts.values().next().unwrap().clone();
    let t = &s.doc.tables[&chart.range.table];
    let (rows, cols): (Vec<_>, Vec<_>) = (t.rows.clone(), t.columns.iter().map(|c| c.id).collect());
    let second = s.insert_chart(Some(first), chart.range.table, &rows, &cols).unwrap();
    (s, first, second)
}

#[test]
fn chart_from_selection_is_one_undo() {
    let (mut s, first) = sample_session();
    let before = s.doc.clone();
    let (table, rows, cols) = {
        let c = s.doc.charts.values().next().unwrap();
        let t = &s.doc.tables[&c.range.table];
        (c.range.table, t.rows.clone(), vec![t.columns[0].id, t.columns[1].id])
    };
    let block = s.insert_chart(Some(first), table, &rows, &cols).unwrap();
    assert_eq!(s.doc.block_index(block), Some(s.doc.block_index(first).unwrap() + 1));
    let id = s.chart_of_block(block, Side::Only).unwrap();
    assert_eq!(s.doc.charts[&id].range.top, rows[0]);
    assert_eq!(s.doc.charts[&id].range.bottom, *rows.last().unwrap());
    assert!(s.undo());
    assert!(same(&s, &before));
}

#[test]
fn chart_settings_change_and_undo() {
    let (mut s, first) = sample_session();
    let id = s.chart_of_block(first, Side::Only).unwrap();
    let mut spec = s.doc.charts[&id].clone();
    spec.kind = ChartKind::Line;
    spec.width_pct = 60;
    spec.x_title = "Branch".into();
    assert!(s.set_chart(spec.clone()));
    assert!(!s.set_chart(spec), "no change, no undo step");
    assert_eq!(s.doc.charts[&id].width_pct, 60);
    assert!(s.undo());
    assert_eq!(s.doc.charts[&id].width_pct, 100);
}

#[test]
fn side_by_side_joins_splits_and_undoes() {
    let (mut s, first, second) = with_two_charts();
    let before = s.doc.clone();
    let (l, r) = (s.chart_of_block(first, Side::Only).unwrap(), s.chart_of_block(second, Side::Only).unwrap());
    assert_eq!(s.charts_side_by_side(first), Some(Caret::Block(first)));
    assert_eq!(s.doc.blocks.len(), before.blocks.len() - 1);
    assert_eq!(s.chart_of_block(first, Side::Left), Some(l));
    assert_eq!(s.chart_of_block(first, Side::Right), Some(r));
    assert!(s.undo());
    assert!(same(&s, &before));
    assert!(s.redo());
    assert!(s.split_columns(first).is_some());
    assert_eq!(s.doc.blocks.len(), before.blocks.len());
    assert_eq!(s.chart_of_block(first, Side::Only), Some(l));
}

#[test]
fn side_by_side_needs_a_chart_below() {
    let (mut s, first) = sample_session();
    let before = s.doc.clone();
    assert_eq!(s.charts_side_by_side(first), None);
    assert_eq!(s.doc, before);
    assert!(s.notice.is_some());
}

#[test]
fn two_column_row_is_two_charts_in_a_grid_and_compiles_to_vector_pdf() {
    let (mut s, first, _) = with_two_charts();
    s.charts_side_by_side(first).unwrap();
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(src.contains("#grid(columns: (1fr, 1fr)"));
    assert_eq!(src.matches("#ledger-chart(").count(), 2);
    let pdf = ledger_layout::Compiler::new().pdf(&src).expect("compiles");
    assert!(!pdf.windows(13).any(|w| w == b"/Subtype /Ima" || w == b"/Subtype/Imag"));
}

#[test]
fn chart_width_reaches_the_page_source() {
    let (mut s, first) = sample_session();
    let id = s.chart_of_block(first, Side::Only).unwrap();
    let mut spec = s.doc.charts[&id].clone();
    spec.width_pct = 50;
    s.set_chart(spec);
    assert!(ledger_layout::typst_source(&s.doc, s.calc()).contains("pct: 50%"));
}

#[test]
fn columns_and_width_survive_save_and_reopen() {
    let (mut s, first, _) = with_two_charts();
    s.charts_side_by_side(first).unwrap();
    let id = s.chart_of_block(first, Side::Right).unwrap();
    let mut spec = s.doc.charts[&id].clone();
    spec.width_pct = 80;
    s.set_chart(spec);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.ldg");
    ledger_io::save(&s.doc, &path).unwrap();
    assert_eq!(ledger_io::open(&path).unwrap().doc, s.doc);
}

#[test]
fn editor_preview_rasterises_the_chart() {
    let (s, first) = sample_session();
    let id = s.chart_of_block(first, Side::Only).unwrap();
    let svg = ledger_chart::chart_svg(&s.doc, s.calc(), &s.doc.charts[&id]);
    let img = ledger_app::chart_view::rasterize(&svg, 480).expect("renders");
    assert_eq!(img.size[0], 480);
    assert!(img.pixels.iter().any(|p| p.a() > 0), "something is drawn");
    assert!(ledger_app::chart_view::rasterize("not svg", 480).is_none());
}
