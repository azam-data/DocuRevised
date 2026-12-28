//! HTML/CSS template import: styles and pages (P12-S5).

use ledger_app::{Session, export};
use ledger_model::{Alignment, BlockKind, Borders, CellInput, ChartKind, ColumnItem, FontFamily, ListKind, Paper, Rgb, Run, TableKind};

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
    // The margin of 12 pt, and the room a browser's line box adds.
    assert!((h1.space_after_pt - h1.space_before_pt - 12.0).abs() < 0.01 && h1.space_before_pt > 8.0);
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

#[test]
fn tables_bind_and_placeholders_and_charts_are_live() {
    let dir = tempfile::tempdir().unwrap();
    let html = r##"<html><head><title>Pack</title><style>
        table { border-collapse: collapse; width: 100% }
        th, td { border-bottom: 1px solid #999; padding: 2px }
        thead th { background: #1F3864; color: white }
        td.n { text-align: right }
        tr.total td { font-weight: bold; background-color: #eee }
        </style></head><body>
        <h1>{{title}}</h1>
        <p>Total deposits: {{Total}}. Unknown: {{nothing}}.</p>
        <div data-ledger-chart="Deposits" data-ledger-kind="bar" title="Deposits by type"><img src="preview.png"></div>
        <table data-ledger-table="Deposits">
          <caption>Deposits</caption>
          <colgroup><col style="width: 60%"><col style="width: 40%"></colgroup>
          <thead><tr><th>Type</th><th>Amount</th></tr></thead>
          <tbody><tr><td>Savings</td><td class="n">1,200</td></tr>
          <tr><td>Term</td><td class="n">800</td></tr>
          <tr class="total"><td>Total</td><td class="n" data-ledger-name="Total">=SUM(B2:B3)</td></tr></tbody>
        </table>
        <table><tr><td colspan="2" style="background:#ffeeaa">Note</td></tr><tr><td>a</td><td>b</td></tr></table>
        </body></html>"##;
    std::fs::write(dir.path().join("pack.html"), html).unwrap();
    let mut s = Session::default();
    let report = s.import_html(&dir.path().join("pack.html")).unwrap();
    assert!(report.iter().any(|l| l.contains("{{nothing}}")), "{report:?}");
    let doc = &s.doc;
    let t = doc.table_by_name("Deposits").unwrap();
    assert_eq!((t.kind, t.header_rows, t.style.total_row), (TableKind::Computational, 1, true));
    assert_eq!(t.style.borders, Borders::Rows);
    let weights: Vec<u32> = t.columns.iter().map(|c| c.weight.unwrap()).collect();
    assert!((weights[0] as f32 / weights[1] as f32 - 1.5).abs() < 0.05, "{weights:?}");
    let cell = |r: usize, c: usize| t.cell(t.rows[r], t.columns[c].id).unwrap();
    assert_eq!(cell(1, 1).input, CellInput::Number(1200.0));
    assert!(matches!(cell(3, 1).input, CellInput::Formula(_)));
    assert_eq!(cell(0, 0).fill, Some(Rgb(0x1F, 0x38, 0x64)));

    let spec = doc.charts.values().next().unwrap();
    assert_eq!((spec.kind, spec.title.as_str(), spec.range.table), (ChartKind::Bar, "Deposits by type", t.id));
    let data = ledger_chart::chart_data(doc, s.calc(), spec).unwrap();
    assert_eq!(data.categories, ["Savings", "Term"]);

    let field = doc.blocks.iter().find_map(|b| match &b.kind {
        BlockKind::Paragraph { para } => para.runs.iter().find_map(|r| match r {
            Run::Field { table, row, col } => Some((*table, *row, *col)),
            _ => None,
        }),
        _ => None,
    });
    assert_eq!(field, Some((t.id, t.rows[3], t.columns[1].id)));
    let other = doc.tables.values().find(|x| x.name != "Deposits").unwrap();
    assert_eq!(other.merges.len() + usize::from(other.header_rows == 0), 1);
    assert_eq!(other.cell(other.rows[0], other.columns[0].id).unwrap().fill, Some(Rgb(0xFF, 0xEE, 0xAA)));
    export::export_pdf(&s, &dir.path().join("out.pdf")).unwrap();
}
