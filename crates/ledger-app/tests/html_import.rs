//! HTML/CSS template import: styles and pages (P12-S5).

use ledger_app::{Session, export};
use ledger_model::{Alignment, BlockKind, ColumnItem, FontFamily, ListKind, Paper, Rgb, Run};

/// A 1 x 1 PNG.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn template() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let css = r#"
        @page { size: A4 landscape; margin: 15mm 20mm; }
        @font-face { font-family: "Brand Sans"; src: url(brand.woff2); }
        body { font-family: "Brand Sans", Arial, sans-serif; font-size: 10pt; color: #222222 }
        h1 { font-size: 24pt; color: #1F3864; margin: 0 0 12pt }
        p { margin: 0 0 6pt }
        .lead { font-size: 13pt; font-style: italic }
        .box { background: #EEF3FA; border: 1px solid #1F3864 }
        .cols { display: flex; gap: 12px } .cols img { width: 200px }
        .shadow { box-shadow: 2px 2px #000 }
        header { display: flex; justify-content: space-between }
        footer { text-align: center }
        @media screen { h1 { color: red } }
    "#;
    let html = format!(
        r#"<!DOCTYPE html><html><head><title>Board pack</title><link rel="stylesheet" href="style.css">
        <link rel="stylesheet" href="https://example.com/web.css"></head><body>
        <header><span>Sample Bank</span><span>{{{{date}}}}</span></header>
        <h1>Monthly review</h1>
        <p class="lead">Deposits <b>grew</b> <span style="color: red">fast</span>.</p>
        <p>Body text.</p>
        <div class="box"><p>Inside a box.</p></div>
        <ul><li>One</li><li>Two</li></ul>
        <div class="cols"><div><img src="data:image/png;base64,{PNG}"></div><div><img src="data:image/png;base64,{PNG}"></div></div>
        <p class="shadow" style="text-align:center">End</p>
        <img src="../outside.png">
        <footer>Page {{{{page}}}} of {{{{pages}}}}</footer></body></html>"#
    );
    std::fs::write(dir.path().join("style.css"), css).unwrap();
    std::fs::write(dir.path().join("pack.html"), html).unwrap();
    dir
}

#[test]
fn an_html_template_gives_page_styles_header_and_blocks() {
    let dir = template();
    let mut s = Session::default();
    let report = s.import_html(&dir.path().join("pack.html")).unwrap();
    let doc = &s.doc;
    assert_eq!(doc.meta.title, "Board pack");
    assert_eq!((doc.page.paper, doc.page.landscape), (Paper::A4, true));
    assert!((doc.page.margins.top_mm - 15.0).abs() < 0.1 && (doc.page.margins.left_mm - 20.0).abs() < 0.1);
    let running = &doc.page.running;
    assert_eq!((running.header.as_str(), running.header_right.as_str()), ("Sample Bank", "{date}"));
    assert_eq!(running.footer_center, "Page {page} of {pages}");

    let h1 = doc.styles.para("Heading 1");
    assert_eq!((h1.size_pt, h1.color, h1.font, h1.bold), (24.0, Rgb(0x1F, 0x38, 0x64), FontFamily::Sans, true));
    assert_eq!((h1.space_before_pt, h1.space_after_pt), (0.0, 12.0));
    let lead = doc.styles.para("Lead");
    assert_eq!((lead.size_pt, lead.italic), (13.0, true));
    assert_eq!(doc.styles.para("Normal").size_pt, 10.0);

    let para = |i: usize| match &doc.blocks[i].kind {
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => para,
        other => panic!("block {i} is {other:?}"),
    };
    assert_eq!(para(1).style.as_deref(), Some("Lead"));
    assert!(para(1).runs.iter().any(|r| matches!(r, Run::Text { text, style } if text == "grew" && style.bold)));
    assert!(para(1).runs.iter().any(|r| matches!(r, Run::Text { text, style } if text == "fast" && style.color == Some(Rgb(255, 0, 0)))));
    assert!(para(3).format.border && para(3).format.shading == Some(Rgb(0xEE, 0xF3, 0xFA)));
    assert_eq!(para(4).list.unwrap().kind, ListKind::Bullet);
    assert!(matches!(&doc.blocks[6].kind, BlockKind::Columns { left: Some(ColumnItem::Image(_)), right: Some(_) }));
    assert_eq!(para(7).align, Alignment::Center);
    assert_eq!(doc.blocks.len(), 8);

    let all = report.join("\n");
    for expected in ["Brand Sans", "on the web", "Shadows", "not found beside it"] {
        assert!(all.contains(expected), "{expected}: {all}");
    }
    // It lays out.
    let pdf = dir.path().join("out.pdf");
    export::export_pdf(&s, &pdf).unwrap();
    assert!(std::fs::metadata(pdf).unwrap().len() > 1000);
}
