//! Word export (P6-S3): the .docx holds native tables with shown values, headings, and charts as PNG.

use std::io::Read;

use ledger_app::{Session, export};

fn part(path: &std::path::Path, name: &str) -> Option<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut f = z.by_name(name).ok()?;
    let mut v = vec![];
    f.read_to_end(&mut v).unwrap();
    Some(v)
}

#[test]
fn sample_exports_with_tables_text_and_chart_images() {
    let session = Session::with_document(ledger_model::sample::document());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("memo.docx");
    let n = export::export_docx(&session, &path).unwrap();
    assert_eq!(n, session.doc.blocks.len());
    let xml = String::from_utf8(part(&path, "word/document.xml").unwrap()).unwrap();
    assert_eq!(xml.matches("<w:tbl>").count(), session.doc.tables.len() + two_column_rows(&session));
    assert!(xml.contains("w:pStyle w:val=\"Heading1\""));
    // The document name is not printed above the content.
    assert!(!xml.contains(&session.doc.meta.title) && !xml.contains("w:val=\"Title\""));
    let doc = &session.doc;
    // Shown values (not raw inputs) appear in the table text.
    let t = doc.tables.values().next().unwrap();
    let row = t.rows[1];
    let col = t.columns[0].id;
    let shown = ledger_calc::show::shown(session.calc(), t, row, col, &t.cell(row, col).unwrap().input);
    assert!(xml.contains(&shown), "missing {shown}");
    if !doc.charts.is_empty() {
        let media = (0..zip_len(&path)).filter(|i| name_at(&path, *i).starts_with("word/media/")).count();
        assert!(media >= 1);
        let png = part(&path, &name_at(&path, (0..zip_len(&path)).find(|i| name_at(&path, *i).starts_with("word/media/")).unwrap())).unwrap();
        assert_eq!(&png[..4], b"\x89PNG");
    }
    assert!(!dir.path().join("memo.docx.tmp").exists());
    // For looking at the result in Word or LibreOffice: LEDGER_DOCX_OUT=/some/file.docx cargo test ...
    if let Some(out) = std::env::var_os("LEDGER_DOCX_OUT") {
        std::fs::copy(&path, out).unwrap();
    }
}

fn two_column_rows(s: &Session) -> usize {
    s.doc.blocks.iter().filter(|b| matches!(b.kind, ledger_model::BlockKind::Columns { .. })).count()
}

fn zip_len(p: &std::path::Path) -> usize {
    zip::ZipArchive::new(std::fs::File::open(p).unwrap()).unwrap().len()
}

fn name_at(p: &std::path::Path, i: usize) -> String {
    zip::ZipArchive::new(std::fs::File::open(p).unwrap()).unwrap().by_index(i).unwrap().enclosed_name().unwrap().to_string_lossy().replace(char::from(92), "/")
}

#[test]
fn unwritable_path_is_a_one_line_error() {
    let session = Session::with_document(ledger_model::sample::document());
    let e = export::export_docx(&session, std::path::Path::new("/nonexistent-dir/x.docx")).unwrap_err();
    assert!(e.starts_with("Could not write") && !e.contains('\n'));
}

#[test]
fn running_header_footer_and_page_numbers_are_written() {
    let mut session = Session::with_document(ledger_model::sample::document());
    session.doc.page.running = ledger_model::HeaderFooter {
        header: "Board memo".into(),
        footer: "Confidential".into(),
        page_numbers: true,
        first_page_different: true,
        ..Default::default()
    };
    // A second page, so the header shows there.
    let page_break = ledger_model::Block { id: ledger_model::BlockId(90_000), kind: ledger_model::BlockKind::PageBreak };
    let para = ledger_model::BlockKind::Paragraph { para: ledger_model::Paragraph::plain("Second page") };
    session.doc.blocks.extend([page_break, ledger_model::Block { id: ledger_model::BlockId(90_001), kind: para }]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("memo.docx");
    export::export_docx(&session, &path).unwrap();
    if let Some(out) = std::env::var_os("LEDGER_DOCX_HF_OUT") {
        std::fs::copy(&path, out).unwrap();
    }
    let xml = String::from_utf8(part(&path, "word/document.xml").unwrap()).unwrap();
    assert!(xml.contains("<w:titlePg"), "first page different");
    let parts: Vec<String> = (0..zip_len(&path)).map(|i| name_at(&path, i)).collect();
    let text = |prefix: &str| -> Vec<String> {
        parts.iter().filter(|n| n.starts_with(prefix)).map(|n| String::from_utf8(part(&path, n).unwrap()).unwrap()).collect()
    };
    let headers = text("word/header");
    assert_eq!(headers.len(), 2, "default and empty first-page header");
    assert_eq!(headers.iter().filter(|h| h.contains("Board memo")).count(), 1);
    let footers = text("word/footer");
    assert_eq!(footers.len(), 2, "footer on every page, the first included");
    for f in &footers {
        assert!(f.contains("Confidential") && f.contains("PAGE") && f.contains("NUMPAGES"), "{f}");
    }
    // Nothing set: no header or footer parts.
    session.doc.page.running = Default::default();
    export::export_docx(&session, &path).unwrap();
    assert!((0..zip_len(&path)).all(|i| !name_at(&path, i).starts_with("word/header") && !name_at(&path, i).starts_with("word/footer")));
}
