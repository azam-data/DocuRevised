//! P9-S2: list items show their markers, indent by level, and renumber.
use ledger_calc::Calc;
use ledger_layout::{Compiler, SourceCache};
use ledger_model::{Block, BlockKind, Document, ListItem, ListKind, Paragraph};

fn doc() -> Document {
    let mut doc = Document::new("lists");
    for (text, level) in [("Alpha item", 0), ("Beta inner", 1), ("Gamma item", 0)] {
        let id = doc.ids.block();
        let list = Some(ListItem { level, ..ListItem::new(ListKind::Number) });
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph { list, ..Paragraph::plain(text) } } });
    }
    doc
}

#[test]
fn items_show_numbers_indent_by_level_and_renumber_after_an_insert() {
    let mut doc = doc();
    let calc = Calc::new(&doc);
    let mut cache = SourceCache::new();
    let mut compiler = Compiler::new();
    let layout = compiler.layout(&cache.build(&doc, &calc)).expect("compiles");
    let text = layout.page_text(0);
    for m in ["1.", "a)", "2."] {
        assert!(text.contains(m), "{m} in {text:?}");
    }
    let x = |l: &ledger_layout::Layout, i: usize, d: &Document| {
        l.glyphs(0).into_iter().find(|g| g.block == d.blocks[i].id.0).expect("glyph").x0
    };
    let (x0, x1) = (x(&layout, 0, &doc), x(&layout, 1, &doc));
    assert!((x1 - x0 - 19.8).abs() < 1.0, "one level is 7 mm: {x0} {x1}");

    // A new first item: the others count on, and their files are rebuilt.
    let id = doc.ids.block();
    let list = Some(ListItem::new(ListKind::Number));
    doc.blocks.insert(0, Block { id, kind: BlockKind::Paragraph { para: Paragraph { list, ..Paragraph::plain("New") } } });
    let after = compiler.layout(&cache.build(&doc, &calc)).expect("compiles");
    assert!(after.page_text(0).contains("3."), "{}", after.page_text(0));
}
