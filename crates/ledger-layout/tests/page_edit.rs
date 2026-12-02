//! P8-S2: the split source, window compiles and the source map.
use ledger_calc::Calc;
use ledger_layout::{Compiler, Hit, Layout, SourceCache, bench, typst_source};
use ledger_model::{BlockKind, Document, Run};

fn middle_paragraph(doc: &Document) -> usize {
    let mid = doc.blocks.len() / 2;
    (mid..doc.blocks.len()).find(|&i| matches!(doc.blocks[i].kind, BlockKind::Paragraph { .. })).unwrap()
}

fn type_into(doc: &mut Document, i: usize, s: &str) {
    if let BlockKind::Paragraph { para } = &mut doc.blocks[i].kind
        && let Some(Run::Text { text, .. }) = para.runs.first_mut()
    {
        text.insert_str(0, s);
    }
}

#[test]
fn split_source_is_the_same_document_as_one_file() {
    let doc = bench::report(0.03);
    let calc = Calc::new(&doc);
    let src = SourceCache::new().build(&doc, &calc);
    assert_eq!(src.single(), typst_source(&doc, &calc));
    assert_eq!(src.parts.len(), doc.blocks.len());
}

#[test]
fn only_the_edited_block_is_rebuilt() {
    let mut doc = bench::report(0.03);
    let mut calc = Calc::new(&doc);
    let mut cache = SourceCache::new();
    let first = cache.build(&doc, &calc);
    assert_eq!(cache.rebuilt, doc.blocks.len());
    let i = middle_paragraph(&doc);
    type_into(&mut doc, i, "x");
    calc.sync(&doc);
    let second = cache.build(&doc, &calc);
    assert_eq!(cache.rebuilt, 1);
    assert!(!std::sync::Arc::ptr_eq(&first.parts[i], &second.parts[i]));
    // A number in the column whose total a sentence quotes: the table and that sentence.
    let tid = *doc.tables.keys().next().unwrap();
    let t = doc.tables.get_mut(&tid).unwrap();
    let (row, col) = (t.rows[2], t.columns[1].id);
    t.cells.get_mut(&(row, col)).unwrap().input = ledger_model::CellInput::Number(123456.0);
    calc.sync(&doc);
    cache.build(&doc, &calc);
    assert_eq!(cache.rebuilt, 2, "table and field paragraph");
}

fn full(doc: &Document, calc: &Calc, c: &mut Compiler, cache: &mut SourceCache) -> Layout {
    c.layout(&cache.build(doc, calc)).expect("compiles")
}

fn window_matches_full(page_numbers: bool) {
    let mut doc = bench::report(0.05);
    doc.page.running.page_numbers = page_numbers;
    let mut calc = Calc::new(&doc);
    let mut c = Compiler::new();
    let mut cache = SourceCache::new();
    let before = full(&doc, &calc, &mut c, &mut cache);
    assert!(before.page_count() >= 6, "{} pages", before.page_count());
    let i = middle_paragraph(&doc);
    // Enough words to move the page break after the paragraph.
    type_into(&mut doc, i, &"more words ".repeat(30));
    calc.sync(&doc);
    let src = cache.build(&doc, &calc);
    let win = c.layout_window(&src, &before).expect("a change").expect("compiles");
    assert!(!win.keep.is_empty());
    let after = c.layout(&src).expect("compiles");
    for w in win.keep.clone() {
        let d = win.layout.first_page + w;
        assert_eq!(
            win.layout.page_hash(w),
            after.page_hash(d),
            "page {d} differs:\nwindow:\n{}\nfull:\n{}",
            win.layout.page_text(w),
            after.page_text(d)
        );
    }
    assert!(win.doc_pages().contains(&before.blocks.iter().find(|b| b.block == doc.blocks[i].id.0).unwrap().page));
}

#[test]
fn window_pages_are_the_full_layout_pages() {
    window_matches_full(false);
}

#[test]
fn window_pages_match_with_page_x_of_y() {
    window_matches_full(true);
}

#[test]
fn nothing_changed_means_no_window() {
    let doc = bench::report(0.03);
    let calc = Calc::new(&doc);
    let mut c = Compiler::new();
    let mut cache = SourceCache::new();
    let l = full(&doc, &calc, &mut c, &mut cache);
    assert!(c.layout_window(&cache.build(&doc, &calc), &l).is_none());
}

#[test]
fn caret_and_click_round_trip_in_a_paragraph() {
    let doc = bench::report(0.03);
    let calc = Calc::new(&doc);
    let mut c = Compiler::new();
    let l = full(&doc, &calc, &mut c, &mut SourceCache::new());
    let i = middle_paragraph(&doc);
    let id = doc.blocks[i].id.0;
    for k in [0, 1, 5, 40, 200, 400] {
        let b = l.caret(id, k).unwrap_or_else(|| panic!("caret at {k}"));
        // Just right of the caret line, halfway up the line: the same place.
        let hit = l.hit(b.page, b.x + 0.3, (b.top + b.bottom) / 2.0);
        assert_eq!(hit, Some(Hit::Text { block: id, offset: k }), "offset {k}");
    }
}

/// A centred paragraph with quotes, a backslash, a bold underlined run, a field and a line break.
fn tricky(doc: &mut Document) -> (u64, usize) {
    use ledger_model::{Alignment, Block, Paragraph, TextStyle};
    let t = doc.tables.values().next().unwrap();
    let (table, row, col) = (t.id, *t.rows.last().unwrap(), t.columns[1].id);
    let bold = TextStyle { bold: true, underline: true, ..TextStyle::default() };
    let runs = vec![
        Run::Text { text: "Say \"hi\" \\ ok ".into(), style: TextStyle::default() },
        Run::Text { text: "Bold".into(), style: bold },
        Run::Text { text: " a ".into(), style: TextStyle::default() },
        Run::Field { table, row, col },
        Run::Text { text: " end\nnext line".into(), style: TextStyle::default() },
    ];
    let len = 14 + 4 + 3 + 1 + 14;
    let id = doc.ids.block();
    doc.blocks.insert(1, Block { id, kind: BlockKind::Paragraph { para: Paragraph { runs, align: Alignment::Center, style: None, list: None, caption: None, placeholder: None, format: Default::default() } } });
    (id.0, len)
}

#[test]
fn every_caret_place_in_a_styled_paragraph_round_trips() {
    let mut doc = bench::report(0.03);
    let (id, len) = tricky(&mut doc);
    let calc = Calc::new(&doc);
    let l = full(&doc, &calc, &mut Compiler::new(), &mut SourceCache::new());
    let mut xs = vec![];
    for k in 0..=len {
        let b = l.caret(id, k).unwrap_or_else(|| panic!("caret at {k}"));
        let hit = l.hit(b.page, b.x + 0.3, (b.top + b.bottom) / 2.0);
        assert_eq!(hit, Some(Hit::Text { block: id, offset: k }), "offset {k}");
        xs.push((b.top, b.x));
    }
    // Left to right on the first line, then the second line below it.
    assert!(xs[1].1 > xs[0].1 && xs[len].0 > xs[0].0);
}

#[test]
fn clicks_on_headings_tables_and_charts() {
    let doc = bench::report(0.03);
    let calc = Calc::new(&doc);
    let l = full(&doc, &calc, &mut Compiler::new(), &mut SourceCache::new());
    let pos = |kind: fn(&BlockKind) -> bool| {
        let b = doc.blocks.iter().find(|b| kind(&b.kind)).unwrap();
        (b.id.0, *l.blocks.iter().find(|p| p.block == b.id.0).unwrap())
    };
    let (w, _) = l.page_size(0);
    let (h, p) = pos(|k| matches!(k, BlockKind::Heading { .. }));
    assert!(matches!(l.hit(p.page, 80.0, p.y_pt + 8.0), Some(Hit::Text { block, .. }) if block == h));
    let (t, p) = pos(|k| matches!(k, BlockKind::Table { .. }));
    let hit = l.hit(p.page, w / 2.0, p.y_pt + 30.0);
    assert!(matches!(hit, Some(Hit::Cell { block, .. } | Hit::Block { block }) if block == t), "{hit:?}");
    let (c, p) = pos(|k| matches!(k, BlockKind::Chart { .. }));
    assert_eq!(l.hit(p.page, w / 2.0, p.y_pt + 60.0), Some(Hit::Block { block: c }));
}
