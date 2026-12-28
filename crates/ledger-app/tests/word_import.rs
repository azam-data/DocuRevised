//! Word import (P12-S1).

use std::io::Write;
use std::path::Path;

use ledger_app::{Session, export};
use ledger_model::{BlockKind, CellInput, Document, ListKind, Paper, Run, TableKind};

const W: &str = r#"xmlns:w="w" xmlns:r="r" xmlns:wp="wp" xmlns:a="a""#;

fn docx(path: &Path, parts: &[(&str, String)]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, body) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn p(style: &str, text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn cell(text: &str, bold: bool, extra: &str) -> String {
    let b = if bold { "<w:rPr><w:b/></w:rPr>" } else { "" };
    format!(r#"<w:tc><w:tcPr>{extra}</w:tcPr><w:p><w:r>{b}<w:t>{text}</w:t></w:r></w:p></w:tc>"#)
}

fn row(cells: &[String]) -> String {
    format!("<w:tr>{}</w:tr>", cells.concat())
}

fn report_docx(dir: &Path) -> std::path::PathBuf {
    let styles = format!(
        r#"<w:styles {W}>
        <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>
        <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
        <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/>
          <w:rPr><w:b/><w:sz w:val="32"/><w:color w:val="1F3864"/></w:rPr></w:style>
        </w:styles>"#
    );
    let numbering = format!(
        r#"<w:numbering {W}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let item = |t: &str| {
        format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#)
    };
    let table = format!(
        r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>{}{}{}</w:tbl>"#,
        row(&[cell("Deposits", true, ""), cell("Amount", true, r#"<w:gridSpan w:val="2"/>"#)]),
        row(&[cell("Savings", false, ""), cell("1,234.50", false, ""), cell("(12)", false, "")]),
        row(&[cell("Current", false, ""), cell("7", false, ""), cell("-", false, "")]),
    );
    let body = format!(
        r#"<w:document {W}><w:body>
        {heading}
        <w:p><w:r><w:t xml:space="preserve">Plain </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r>
          <w:r><w:footnoteReference w:id="1"/></w:r></w:p>
        {one}{two}
        {table}
        <w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="h1"/><w:pgSz w:w="11906" w:h="16838"/>
          <w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134"/></w:sectPr></w:pPr><w:r><w:t>Upright</w:t></w:r></w:p>
        <w:p><w:r><w:t>Sideways</w:t></w:r></w:p>
        <w:p><w:r><w:drawing><wp:anchor><a:blip r:embed="missing"/></wp:anchor></w:drawing></w:r></w:p>
        <w:sectPr><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/></w:sectPr>
        </w:body></w:document>"#,
        heading = p("Heading1", "Deposits"),
        one = item("First"),
        two = item("Second"),
    );
    let header = format!(
        r#"<w:hdr {W}><w:p><w:r><w:t>Board report</w:t></w:r><w:r><w:tab/><w:tab/><w:t xml:space="preserve">Page </w:t></w:r>
        <w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:hdr>"#
    );
    let footnotes = format!(
        r#"<w:footnotes {W}><w:footnote w:id="1"><w:p><w:r><w:t>Audited figures.</w:t></w:r></w:p></w:footnote></w:footnotes>"#
    );
    let rels = r#"<Relationships><Relationship Id="h1" Target="header1.xml"/></Relationships>"#.to_string();
    let path = dir.join("May report.docx");
    docx(
        &path,
        &[
            ("word/document.xml", body),
            ("word/styles.xml", styles),
            ("word/numbering.xml", numbering),
            ("word/footnotes.xml", footnotes),
            ("word/header1.xml", header),
            ("word/_rels/document.xml.rels", rels),
        ],
    );
    path
}

fn paragraphs(doc: &Document) -> Vec<&ledger_model::Paragraph> {
    doc.blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => Some(para),
            _ => None,
        })
        .collect()
}

#[test]
fn a_word_report_comes_in_with_its_structure() {
    let dir = tempfile::tempdir().unwrap();
    let path = report_docx(dir.path());
    let mut session = Session::default();
    let report = session.import_docx(&path).unwrap();
    assert!(session.is_dirty());
    let doc = &session.doc;
    assert_eq!(doc.meta.title, "May report");

    assert!(matches!(doc.blocks[0].kind, BlockKind::Heading { level: 1, .. }));
    let h = doc.styles.para("Heading 1");
    assert_eq!((h.size_pt, h.bold, h.color.hex()), (16.0, true, "1F3864".to_string()));

    let paras = paragraphs(doc);
    assert!(matches!(&paras[1].runs[1], Run::Text { text, style } if text == "bold" && style.bold));
    assert!(matches!(&paras[1].runs[2], Run::Note { text } if text == "Audited figures."));
    assert_eq!(paras[2].list.unwrap().kind, ListKind::Number);

    let t = doc.tables.values().next().unwrap();
    assert_eq!((t.kind, t.header_rows, t.rows.len(), t.columns.len()), (TableKind::Presentation, 1, 3, 3));
    assert_eq!(t.merged_spans(), vec![(0, 1, 2)]);
    assert_eq!(t.cell_at(1, 1).unwrap().input, CellInput::Text("1,234.50".into()));

    assert_eq!((doc.page.paper, doc.page.landscape), (Paper::A4, false));
    assert_eq!((doc.page.running.header.as_str(), doc.page.running.header_right.as_str()), ("Board report", "Page {page}"));
    let landscape = doc.blocks.iter().any(|b| matches!(&b.kind, BlockKind::SectionBreak { page, .. } if page.landscape));
    assert!(landscape, "{:?}", doc.blocks);
    assert!(report.iter().any(|l| l.contains("shape or diagram")), "{report:?}");

    // It lays out, saves and opens again.
    let pdf = dir.path().join("out.pdf");
    export::export_pdf(&session, &pdf).unwrap();
    let saved = dir.path().join("out.ldg");
    session.save_as(&saved).unwrap();
    let blocks = session.doc.blocks.clone();
    drop(session); // releases the file's lock
    let mut again = Session::default();
    again.open(&saved).unwrap();
    assert_eq!(again.doc.blocks, blocks);
}

#[test]
fn make_computational_reads_the_imported_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::default();
    session.import_docx(&report_docx(dir.path())).unwrap();
    let id = *session.doc.tables.keys().next().unwrap();
    let mut props = session.table_props(id).unwrap();
    props.kind = TableKind::Computational;
    assert!(session.set_table_props(id, &props));
    let t = &session.doc.tables[&id];
    let cell = |r, c| t.cell_at(r, c).unwrap();
    assert_eq!((&cell(1, 1).input, cell(1, 1).format.as_deref()), (&CellInput::Number(1234.5), Some("#,##0.00")));
    assert_eq!(cell(1, 2).input, CellInput::Number(-12.0));
    assert_eq!(cell(2, 2).input, CellInput::Number(0.0));
}

#[test]
fn what_ledger_exports_it_can_import() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("memo.docx");
    export::export_docx(&Session::with_document(ledger_model::sample::document()), &path).unwrap();
    let mut session = Session::default();
    session.import_docx(&path).unwrap();
    let sample = ledger_model::sample::document();
    let headings = |d: &Document| d.blocks.iter().filter(|b| matches!(b.kind, BlockKind::Heading { .. })).count();
    assert_eq!(headings(&session.doc), headings(&sample));
    assert!(session.doc.tables.len() >= sample.tables.len());
    export::export_pdf(&session, &dir.path().join("out.pdf")).unwrap();
}

#[test]
fn a_file_that_is_not_word_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.docx");
    std::fs::write(&path, "not a zip").unwrap();
    let mut session = Session::default();
    assert!(session.import_docx(&path).is_err());
    assert!(!session.is_dirty());
}

#[test]
fn a_word_chart_becomes_a_data_table_and_a_chart() {
    let pts = |v: &[&str]| v.iter().enumerate().map(|(i, v)| format!(r#"<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>"#)).collect::<String>();
    let ser = |name: &str, values: &[&str]| {
        format!(
            r#"<c:ser><c:tx><c:strRef><c:strCache>{}</c:strCache></c:strRef></c:tx>
            <c:cat><c:strRef><c:strCache>{}</c:strCache></c:strRef></c:cat>
            <c:val><c:numRef><c:numCache><c:formatCode>#,##0</c:formatCode>{}</c:numCache></c:numRef></c:val></c:ser>"#,
            pts(&[name]),
            pts(&["March", "April", "May"]),
            pts(values)
        )
    };
    let chart = format!(
        r#"<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Deposit growth</a:t></a:r></a:p></c:rich></c:tx></c:title>
        <c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart>
        <c:lineChart>{}<c:axId val="3"/><c:axId val="4"/></c:lineChart></c:plotArea>
        <c:legend><c:legendPos val="r"/></c:legend></c:chart></c:chartSpace>"#,
        ser("Savings", &["10", "12", "15"]),
        ser("Rate", &["4", "5", "6"]),
    );
    let body = format!(
        r#"<w:document {W} xmlns:c="c"><w:body>{}
        <w:p><w:r><w:drawing><wp:inline><wp:extent cx="3060000" cy="2000000"/><a:graphic><a:graphicData><c:chart r:id="c1"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
        </w:body></w:document>"#,
        p("Normal", "Before the chart")
    );
    let rels = r#"<Relationships><Relationship Id="c1" Target="charts/chart1.xml"/></Relationships>"#.to_string();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chart.docx");
    docx(&path, &[("word/document.xml", body), ("word/_rels/document.xml.rels", rels), ("word/charts/chart1.xml", chart)]);

    let imported = ledger_io::docx_import::import(&path).unwrap();
    assert!(imported.report.is_empty(), "{:?}", imported.report);
    let doc = imported.doc;
    assert!(matches!(doc.blocks[1].kind, BlockKind::Chart { .. }));
    let spec = doc.charts.values().next().unwrap();
    assert_eq!((spec.title.as_str(), spec.kind), ("Deposit growth", ledger_model::ChartKind::Combo));
    assert!(spec.secondary_axis);
    assert_eq!(spec.legend, ledger_model::LegendPos::Right);
    assert_eq!(spec.width_pct, 50);
    let t = &doc.tables[&spec.range.table];
    assert_eq!((t.kind, t.rows.len(), t.columns.len()), (TableKind::Computational, 4, 3));
    assert_eq!(t.cell(t.rows[3], t.columns[1].id).unwrap().input, CellInput::Number(15.0));
    assert_eq!(spec.line_series, [t.columns[2].id]);
    let calc = ledger_calc::Calc::new(&doc);
    let data = ledger_chart::chart_data(&doc, &calc, spec).unwrap();
    assert_eq!(data.categories, ["March", "April", "May"]);
}
