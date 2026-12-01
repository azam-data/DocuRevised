//! P8-S1: the speed-baseline report builds and compiles, with and without the extras.
use ledger_calc::Calc;
use ledger_layout::{Compiler, bench, typst_source};
use ledger_model::BlockKind;

#[test]
fn the_report_has_the_roadmap_sizes_at_full_scale() {
    let doc = bench::report(1.0);
    assert_eq!(doc.tables.len(), bench::TABLES);
    assert_eq!(doc.charts.len(), bench::CHARTS);
    let cells: usize = doc.tables.values().map(|t| t.cells.len()).sum();
    assert_eq!(cells, bench::TABLES * bench::ROWS * bench::COLS);
    assert!(doc.blocks.iter().any(|b| matches!(b.kind, BlockKind::Chart { .. })));
}

#[test]
fn a_small_report_compiles_plain_and_structured() {
    let doc = bench::report(0.05);
    let calc = Calc::new(&doc);
    let c = Compiler::new();
    let none = ledger_layout::Assets::default();
    let (plain, _) = c.timed(&typst_source(&doc, &calc), &none, 0.5).expect("plain compiles");
    let (src, assets) = bench::structured(&doc, &calc, 0.05);
    assert!(src.contains("#outline(") && src.contains("@b"), "contents list and references");
    assert!(!assets.is_empty());
    let (rich, _) = c.timed(&src, &assets, 0.5).expect("structured compiles");
    assert!(rich.pages.len() >= plain.pages.len(), "contents list and pictures add pages");
}

#[test]
fn the_picture_is_a_png_typst_accepts() {
    let png = bench::png(8, 8, 1);
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let mut assets = ledger_layout::Assets::default();
    assets.add("p.png", png);
    let src = "#image(\"p.png\", width: 20pt)";
    Compiler::new().render_with(src, &assets, 1.0).expect("decodes");
}
