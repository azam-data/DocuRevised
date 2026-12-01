//! P8-S4: glyph boxes, selection boxes, text lines and moving the caret up and down.
use ledger_calc::Calc;
use ledger_layout::{Compiler, Hit, Layout, SourceCache, bench};
use ledger_model::{Block, BlockKind, Document, Paragraph};

fn layout(doc: &Document) -> Layout {
    let calc = Calc::new(doc);
    Compiler::new().layout(&SourceCache::new().build(doc, &calc)).expect("compiles")
}

/// Paragraphs long enough to wrap over several lines and pages.
fn long_doc(paragraphs: usize) -> Document {
    let mut doc = Document::new("t");
    for i in 0..paragraphs {
        let id = doc.ids.block();
        let text = format!("Paragraph {i} ") + &"liquidity ratio stood steady during the quarter ".repeat(12);
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(text) } });
    }
    doc
}

#[test]
fn text_lines_cover_every_character_of_a_paragraph_once() {
    let doc = long_doc(2);
    let l = layout(&doc);
    let first = doc.blocks[0].id.0;
    let len = match &doc.blocks[0].kind {
        BlockKind::Paragraph { para } => para.char_len(),
        _ => unreachable!(),
    };
    let lines: Vec<_> = l.text_lines(0).into_iter().filter(|b| b.block == first).collect();
    assert!(lines.len() > 3, "the paragraph wraps: {} lines", lines.len());
    assert_eq!(lines[0].from, 0);
    for w in lines.windows(2) {
        assert!(w[0].top < w[1].top, "lines go down the page");
        assert!(w[1].from >= w[0].to - 1 && w[1].from <= w[0].to + 1, "no characters lost between lines");
    }
    assert!(lines.last().unwrap().to >= len - 1);
}

#[test]
fn selection_boxes_span_blocks_one_box_per_line() {
    let doc = long_doc(2);
    let l = layout(&doc);
    let (a, b) = (doc.blocks[0].id.0, doc.blocks[1].id.0);
    // From the middle of the first paragraph's first line to early in the second paragraph.
    let boxes = l.selection_boxes(0, (a, 20), (b, 5));
    let all_a = l.text_lines(0).into_iter().filter(|x| x.block == a).count();
    assert_eq!(boxes.iter().filter(|x| x.block == a).count(), all_a, "every line of the first paragraph from offset 20 on");
    assert_eq!(boxes.iter().filter(|x| x.block == b).count(), 1);
    let first = boxes[0];
    assert_eq!(first.from, 20);
    let b_box = boxes.iter().find(|x| x.block == b).unwrap();
    assert_eq!((b_box.from, b_box.to), (0, 5));
    assert!(l.selection_boxes(0, (a, 3), (a, 3)).is_empty(), "a caret selects nothing");
}

#[test]
fn down_and_up_move_a_line_and_keep_the_column() {
    let doc = long_doc(1);
    let l = layout(&doc);
    let a = doc.blocks[0].id.0;
    let start = l.caret(a, 10).unwrap();
    let Some(Hit::Text { block, offset }) = l.vertical(a, 10, false, start.x) else { panic!("no line below") };
    assert_eq!(block, a);
    let below = l.caret(block, offset).unwrap();
    assert!(below.top > start.top);
    assert!((below.x - start.x).abs() < 8.0, "same column, near enough: {} vs {}", below.x, start.x);
    let Some(Hit::Text { offset: back, .. }) = l.vertical(a, offset, true, start.x) else { panic!("no line above") };
    assert_eq!(back, 10, "down then up comes back");
    assert!(l.vertical(a, 0, true, start.x).is_none(), "nothing above the first line");
}

#[test]
fn down_from_the_last_line_of_a_page_goes_to_the_next_page() {
    let doc = long_doc(12);
    let l = layout(&doc);
    assert!(l.page_count() >= 2);
    // The last line on page 0.
    let last = *l.text_lines(0).last().unwrap();
    let Some(Hit::Text { block, offset }) = l.vertical(last.block, last.from, false, last.x0 + 1.0) else { panic!() };
    let c = l.caret(block, offset).unwrap();
    assert_eq!(c.page, 1, "moved onto the next page");
    let first_next = l.text_lines(1)[0];
    assert!((c.top - first_next.top).abs() < 0.5, "its first line");
    let Some(Hit::Text { block: b2, offset: o2 }) = l.vertical(block, offset, true, last.x0 + 1.0) else { panic!() };
    assert_eq!(l.caret(b2, o2).unwrap().page, 0, "and back up");
}

#[test]
fn glyphs_of_tables_are_not_text() {
    let doc = bench::report(0.02);
    let l = layout(&doc);
    let tables: Vec<u64> = doc.blocks.iter().filter(|b| matches!(b.kind, BlockKind::Table { .. })).map(|b| b.id.0).collect();
    for p in 0..l.page_count() {
        assert!(l.glyphs(p).iter().all(|g| !tables.contains(&g.block)));
    }
}

#[test]
fn line_edges_are_the_ends_of_the_line_the_caret_is_on() {
    let doc = long_doc(1);
    let l = layout(&doc);
    let b = doc.blocks[0].id.0;
    let lines: Vec<_> = l.text_lines(0).into_iter().filter(|x| x.block == b).collect();
    assert!(lines.len() > 3);
    // A caret in the middle of the second line.
    let mid = (lines[1].from + lines[1].to) / 2;
    assert_eq!(l.line_edge(b, mid, false), Some(lines[1].from));
    assert_eq!(l.line_edge(b, mid, true), Some(lines[1].to));
    assert_eq!(l.line_edge(b, 0, false), Some(0));
    // The caret at the start of the third line belongs to the third line.
    assert_eq!(l.line_edge(b, lines[2].from, true), Some(lines[2].to));
}
