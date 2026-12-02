//! P9-S6: headers and footers in three parts with fields, watermark, sections
//! with their own orientation and page numbers, and window compiles in them.
use ledger_calc::Calc;
use ledger_layout::{Compiler, SourceCache};
use ledger_model::{Block, BlockKind, Document, PageNumbers, Paragraph, Run};

fn para(doc: &mut Document, text: &str) {
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(text) } });
}

fn doc() -> Document {
    let mut doc = Document::new("Board memo");
    doc.meta.report_date = Some("2026-12-31".into());
    let r = &mut doc.page.running;
    r.header = "{title}".into();
    r.header_right = "As at {date}".into();
    r.footer_center = "{page} / {pages}".into();
    r.numbers = PageNumbers::LowerRoman;
    doc.page.watermark = "DRAFT".into();
    for i in 0..30 {
        para(&mut doc, &format!("Front matter paragraph {i}. ").repeat(12));
    }
    let mut page = doc.page.clone();
    page.landscape = true;
    page.watermark.clear();
    page.running.numbers = PageNumbers::Arabic;
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::SectionBreak { page: Box::new(page), restart_at: Some(1) } });
    for i in 0..40 {
        para(&mut doc, &format!("Body paragraph {i}. ").repeat(12));
    }
    doc
}

#[test]
fn headers_watermark_and_sections_show_on_the_pages() {
    let mut doc = doc();
    let calc = Calc::new(&doc);
    let mut cache = SourceCache::new();
    let mut compiler = Compiler::new();
    let layout = compiler.layout(&cache.build(&doc, &calc)).expect("compiles");
    let n = layout.page_count();
    let first = layout.page_text(0);
    for t in ["Board memo", "As at 31 December 2026", "DRAFT", "i / "] {
        assert!(first.contains(t), "{t} in {first:?}");
    }
    // The body section: landscape, numbered from 1 again, no watermark.
    let body = (0..n).find(|&p| layout.page_text(p).contains("Body paragraph 0.")).expect("body page");
    let (w, h) = layout.page_size(body);
    assert!(w > h, "landscape body");
    let (w0, h0) = layout.page_size(0);
    assert!(w0 < h0, "portrait front matter");
    let text = layout.page_text(body);
    assert!(text.contains(&format!("1 / {n}")), "{text:?}");
    assert!(!text.contains("DRAFT"));

    // Typing far into the body: the window's pages are the full layout's.
    let k = doc.blocks.len() - 5;
    if let BlockKind::Paragraph { para } = &mut doc.blocks[k].kind
        && let Run::Text { text, .. } = &mut para.runs[0]
    {
        text.insert(0, 'x');
    }
    let src = cache.build(&doc, &calc);
    let full = compiler.layout(&src).expect("compiles");
    let win = compiler.layout_window(&src, &layout).expect("a window").expect("compiles");
    for w in win.keep.clone() {
        let d = win.layout.first_page + w;
        assert_eq!(win.layout.page_text(w), full.page_text(d), "window page {w} = page {d}");
        assert_eq!(win.layout.page_size(w), full.page_size(d));
    }
}
