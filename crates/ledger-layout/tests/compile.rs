//! P4-S2: the generated source compiles with Typst and reports block positions.
use ledger_calc::Calc;
use ledger_layout::{Compiler, typst_source};
use ledger_model::{BlockKind, sample};

#[test]
fn sample_renders_pages_with_block_positions() {
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let c = Compiler::new();
    let r = c.render(&typst_source(&doc, &calc), 1.0).expect("compiles");
    assert!(!r.pages.is_empty());
    assert!(r.pages[0].rgba.len() == r.pages[0].width_px * r.pages[0].height_px * 4);
    let labelled = doc.blocks.iter().filter(|b| !matches!(b.kind, BlockKind::PageBreak)).count();
    assert_eq!(r.blocks.len(), labelled, "every labelled block is found");
    assert!(r.blocks.windows(2).all(|w| (w[0].page, w[0].y_pt) <= (w[1].page, w[1].y_pt)));
}

#[test]
fn bad_source_is_an_error_not_a_panic() {
    let c = Compiler::new();
    assert!(c.render("#let x = ", 1.0).is_err());
    assert!(c.pdf("#let x = ").is_err());
}

#[test]
fn the_sample_chart_is_vector_in_the_pdf() {
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let src = typst_source(&doc, &calc);
    assert!(src.contains("#ledger-chart(\"<svg "), "the chart block carries its SVG");
    let pdf = Compiler::new().pdf(&src).expect("compiles");
    let has_image = pdf.windows(13).any(|w| w == b"/Subtype /Ima") || pdf.windows(13).any(|w| w == b"/Subtype/Imag");
    assert!(!has_image, "no raster image: the chart is drawn as paths and text");
}

#[test]
fn totals_row_and_column_compile_and_are_in_the_source() {
    let mut doc = sample::document();
    for t in doc.tables.values_mut() {
        t.style.total_row = true;
        t.style.total_col = true;
    }
    let calc = Calc::new(&doc);
    let src = typst_source(&doc, &calc);
    assert!(src.contains("total-row: true") && src.contains("total-col: true"));
    Compiler::new().render(&src, 1.0).expect("compiles with totals");
}
