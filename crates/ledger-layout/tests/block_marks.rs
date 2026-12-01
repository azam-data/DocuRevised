//! P8-S8: charts and page breaks found on the page.
use ledger_calc::Calc;
use ledger_layout::{Compiler, SourceCache};
use ledger_model::{Block, BlockKind, sample};

#[test]
fn a_chart_has_a_box_and_a_page_break_a_mark_at_the_end_of_its_page() {
    let mut doc = sample::document();
    let chart = doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Chart { .. })).expect("the sample has a chart").id;
    let id = doc.ids.block();
    doc.blocks.insert(1, Block { id, kind: BlockKind::PageBreak });
    let calc = Calc::new(&doc);
    let layout = Compiler::new().layout(&SourceCache::new().build(&doc, &calc)).expect("compiles");
    let mut charts = vec![];
    let mut breaks = vec![];
    for page in 0..layout.page_count() {
        charts.extend(layout.block_boxes(page).into_iter().map(|b| (page, b)));
        breaks.extend(layout.page_breaks(page).into_iter().map(|b| (page, b)));
    }
    let (page, b) = charts.iter().find(|(_, b)| b.block == chart.0).expect("the chart's box");
    assert!(b.x1 - b.x0 > 100.0 && b.bottom - b.top > 60.0, "a chart-sized box: {b:?} on page {page}");
    assert!(*page >= 1, "the chart comes after the break");
    let (bp, (bb, y)) = breaks.first().expect("the break's mark");
    assert_eq!(*bb, id.0);
    assert_eq!(*bp, 0, "the mark is on the page the break ends");
    assert!(*y > 20.0, "after the heading above it: {y}");
}
