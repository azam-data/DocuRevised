//! P9-S1: named styles reach the page, and changing a style changes every use.
use ledger_calc::Calc;
use ledger_layout::{Compiler, Layout, SourceCache};
use ledger_model::{Block, BlockKind, Document, FontFamily, Paragraph};

fn doc() -> Document {
    let mut doc = Document::new("styles");
    for (text, style) in [("Body text here", None), ("Big title here", Some("Title")), ("Quoted words here", Some("Quote"))] {
        let id = doc.ids.block();
        let para = Paragraph { style: style.map(String::from), ..Paragraph::plain(text) };
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para } });
    }
    doc
}

/// Height and left edge of the first glyph of block `i`.
fn first_glyph(doc: &Document, layout: &Layout, i: usize) -> (f32, f32) {
    let g = layout.glyphs(0).into_iter().find(|g| g.block == doc.blocks[i].id.0).expect("glyph");
    (g.bottom - g.top, g.x0)
}

#[test]
fn styled_paragraphs_look_their_style_and_follow_a_change() {
    let mut doc = doc();
    let mut cache = SourceCache::new();
    let mut compiler = Compiler::new();
    let calc = Calc::new(&doc);
    let layout = compiler.layout(&cache.build(&doc, &calc)).expect("compiles");
    let (body_h, body_x) = first_glyph(&doc, &layout, 0);
    let (title_h, _) = first_glyph(&doc, &layout, 1);
    let (_, quote_x) = first_glyph(&doc, &layout, 2);
    assert!(title_h > body_h * 1.5, "Title is larger: {title_h} vs {body_h}");
    assert!(quote_x > body_x + 20.0, "Quote is indented: {quote_x} vs {body_x}");

    // Make Title larger still and sans: the block files stay as they were, the
    // window compile steps aside for a full layout, and the title grows.
    let mut sheet = doc.styles.clone();
    let t = sheet.paragraph.get_mut("Title").unwrap();
    t.size_pt = 34.0;
    t.font = FontFamily::Sans;
    doc.styles = sheet;
    let src = cache.build(&doc, &calc);
    assert_eq!(cache.rebuilt, 0, "no block file changes");
    assert!(compiler.layout_window(&src, &layout).is_none(), "styles changed: full layout");
    let after = compiler.layout(&src).expect("compiles");
    let (title2, _) = first_glyph(&doc, &after, 1);
    assert!(title2 > title_h * 1.3, "Title grew: {title2} vs {title_h}");
    let pdf = after.pdf().expect("pdf");
    assert!(pdf.windows(11).any(|w| w == b"SourceSans3"), "the sans font is embedded");
}
