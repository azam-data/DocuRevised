//! P9-S4: captions are numbered on the page; references show a caption's
//! label, a heading's text or the page the target is on.
use ledger_calc::Calc;
use ledger_layout::{Compiler, SourceCache};
use ledger_model::captions::MISSING_REF;
use ledger_model::{Block, BlockId, BlockKind, CaptionKind, Document, Paragraph, Run, TextStyle};

fn para(doc: &mut Document, p: Paragraph) -> BlockId {
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: p } });
    id
}

fn text(t: &str) -> Run {
    Run::Text { text: t.into(), style: TextStyle::default() }
}

#[test]
fn captions_count_and_references_follow_them() {
    let mut doc = Document::new("caps");
    para(&mut doc, Paragraph { runs: vec![], ..Paragraph::default() });
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::PageBreak });
    let h = doc.ids.block();
    doc.blocks.push(Block { id: h, kind: BlockKind::Heading { level: 1, para: Paragraph::plain("Liquidity") } });
    para(&mut doc, Paragraph { caption: Some(CaptionKind::Table), ..Paragraph::plain("Deposits by type") });
    let second = para(&mut doc, Paragraph { caption: Some(CaptionKind::Table), ..Paragraph::plain("Advances") });
    para(&mut doc, Paragraph { caption: Some(CaptionKind::Figure), ..Paragraph::plain("Trend") });
    let gone = BlockId(9999);
    let runs = vec![
        text("See "),
        Run::Ref { block: second, page: false },
        text(" on page "),
        Run::Ref { block: second, page: true },
        text(", under "),
        Run::Ref { block: h, page: false },
        text(". "),
        Run::Ref { block: gone, page: false },
    ];
    if let BlockKind::Paragraph { para } = &mut doc.blocks[0].kind {
        para.runs = runs;
    }
    let calc = Calc::new(&doc);
    let mut cache = SourceCache::new();
    let mut compiler = Compiler::new();
    let layout = compiler.layout(&cache.build(&doc, &calc)).expect("compiles");
    let p1 = layout.page_text(0).replace("\n2\n", "2");
    assert!(p1.contains("See Table 2 on page 2, under Liquidity."), "{p1:?}");
    assert!(p1.contains(MISSING_REF), "{p1:?}");
    let p2 = layout.page_text(1);
    for t in ["Table 1: Deposits by type", "Table 2: Advances", "Figure 1: Trend"] {
        assert!(p2.contains(t), "{t} in {p2:?}");
    }
    assert!(ledger_layout::plain_text(&doc, &calc).contains("See Table 2 on page"));

    // A new first table caption renumbers the others and the reference.
    let id = doc.ids.block();
    let first = Paragraph { caption: Some(CaptionKind::Table), ..Paragraph::plain("Capital") };
    let at = doc.block_index(h).unwrap() + 1;
    doc.blocks.insert(at, Block { id, kind: BlockKind::Paragraph { para: first } });
    let after = compiler.layout(&cache.build(&doc, &calc)).expect("compiles");
    assert!(after.page_text(0).contains("See Table 3"), "{}", after.page_text(0));
}
