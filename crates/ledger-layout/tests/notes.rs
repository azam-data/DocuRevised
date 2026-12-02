//! P9-S5: footnotes at the page foot, contents blocks with pages and links,
//! and window compiles that keep counting footnotes.
use ledger_calc::Calc;
use ledger_layout::{Compiler, Hit, SourceCache};
use ledger_model::{Block, BlockKind, CaptionKind, ContentsKind, Document, Paragraph, Run, TextStyle};

fn doc() -> Document {
    let mut doc = Document::new("notes");
    let push = |doc: &mut Document, kind| {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind });
        id
    };
    push(&mut doc, BlockKind::Contents { contents: ContentsKind::Headings });
    push(&mut doc, BlockKind::Contents { contents: ContentsKind::Tables });
    push(&mut doc, BlockKind::PageBreak);
    push(&mut doc, BlockKind::Heading { level: 1, para: Paragraph::plain("Liquidity") });
    let runs = vec![
        Run::Text { text: "Deposits grew".into(), style: TextStyle::default() },
        Run::Note { text: "Unaudited figures.".into() },
        Run::Text { text: " this year.".into(), style: TextStyle::default() },
    ];
    push(&mut doc, BlockKind::Paragraph { para: Paragraph { runs, ..Paragraph::default() } });
    push(&mut doc, BlockKind::Paragraph { para: Paragraph { caption: Some(CaptionKind::Table), ..Paragraph::plain("Deposits") } });
    push(&mut doc, BlockKind::PageBreak);
    push(&mut doc, BlockKind::Heading { level: 2, para: Paragraph::plain("Capital") });
    doc
}

#[test]
fn contents_list_pages_and_lead_to_their_block_notes_sit_at_the_foot() {
    let doc = doc();
    let calc = Calc::new(&doc);
    let mut compiler = Compiler::new();
    let layout = compiler.layout(&SourceCache::new().build(&doc, &calc)).expect("compiles");
    let p1 = layout.page_text(0).replace('\n', " ");
    for t in ["Contents", "Liquidity", "Capital", "List of tables", "Table 1: Deposits"] {
        assert!(p1.contains(t), "{t} in {p1:?}");
    }
    assert!(p1.contains(" 2") && p1.contains(" 3"), "pages in {p1:?}");
    let p2 = layout.page_text(1);
    assert!(p2.contains("Unaudited figures."), "{p2:?}");
    // A click on a contents line leads to its heading.
    let capital = doc.blocks[7].id.0;
    let top = layout.blocks.iter().find(|b| b.block == doc.blocks[0].id.0).expect("contents placed").y_pt;
    let hit = (0..200).find_map(|i| match layout.hit(0, 80.0, top + i as f32) {
        Some(Hit::Link { to, .. }) if to == capital => Some(to),
        _ => None,
    });
    assert_eq!(hit, Some(capital));
    // The PDF links the lines to their pages.
    let pdf = layout.pdf().expect("pdf");
    assert!(pdf.windows(5).any(|w| w == b"/Link"), "links in the PDF");
}

#[test]
fn a_window_compile_keeps_counting_footnotes() {
    let mut doc = Document::new("many notes");
    for i in 0..40 {
        let id = doc.ids.block();
        let runs = vec![
            Run::Text { text: format!("Paragraph {i} ").repeat(30), style: TextStyle::default() },
            Run::Note { text: format!("Note for paragraph {i}.") },
        ];
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph { runs, ..Paragraph::default() } } });
    }
    let calc = Calc::new(&doc);
    let mut cache = SourceCache::new();
    let mut compiler = Compiler::new();
    let layout = compiler.layout(&cache.build(&doc, &calc)).expect("compiles");
    assert!(layout.page_count() > 4);
    // Type into a paragraph far down: the window's pages match the full layout's.
    if let BlockKind::Paragraph { para } = &mut doc.blocks[30].kind
        && let Run::Text { text, .. } = &mut para.runs[0]
    {
        text.insert(0, 'x');
    }
    let src = cache.build(&doc, &calc);
    let full = compiler.layout(&src).expect("compiles");
    let win = compiler.layout_window(&src, &layout).expect("a window, not the whole document").expect("compiles");
    for w in win.keep.clone() {
        let d = win.layout.first_page + w;
        assert_eq!(win.layout.page_text(w), full.page_text(d), "window page {w} = page {d}");
        assert_eq!(win.layout.page_hash(w), full.page_hash(d), "window page {w} drawn as page {d}");
    }
}
