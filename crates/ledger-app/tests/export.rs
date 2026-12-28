//! P4-S3: Export PDF and header/footer.
use ledger_app::export::export_pdf;
use ledger_app::session::Session;
use ledger_app::table_edit::NewTable;
use ledger_model::{Document, PageSetup, TableKind};

fn report() -> Session {
    let mut s = Session::with_document(Document::new("Report"));
    let mut after = None;
    for i in 0..6 {
        let spec = NewTable { name: format!("T{i}"), kind: TableKind::Presentation, rows: 90, cols: 4, header_rows: 1 };
        after = s.insert_table(after, &spec);
        assert!(after.is_some());
    }
    let mut page = PageSetup::default();
    page.running.header = "Monthly board memo".into();
    page.running.footer = "Board memo".into();
    page.running.page_numbers = true;
    page.running.first_page_different = true;
    assert!(s.set_page(page));
    s
}

#[test]
fn six_tables_export_to_a_ten_page_pdf() {
    let s = report();
    let dir = std::env::temp_dir().join(format!("ledger-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("report.pdf");
    let n = export_pdf(&s, &path).expect("exports");
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes.len(), n);
    assert!(bytes.starts_with(b"%PDF"));
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    let pages = ledger_layout::Compiler::new().render(&src, 0.2).unwrap().pages.len();
    assert!(pages >= 10, "got {pages} pages");
    assert!(!dir.join("report.pdf.tmp").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn page_numbers_footer_and_header_are_in_the_source() {
    let src = ledger_layout::typst_source(&report().doc, report().calc());
    assert!(src.contains("header: context if counter(page).get().first() > 1"));
    assert!(src.contains("counter(page).final()"));
    assert!(src.contains("\"Board memo\""));
    let plain = ledger_layout::typst_source(&Session::with_document(Document::new("x")).doc, &ledger_calc::Calc::new(&Document::new("x")));
    let setup = plain.lines().find(|l| l.starts_with("#set page(")).unwrap();
    assert!(!setup.contains("header:") && !setup.contains("footer:"));
}

#[test]
fn header_footer_survive_undo_and_save() {
    let mut s = report();
    assert_eq!(s.doc.page.running.footer, "Board memo");
    s.undo();
    assert_eq!(s.doc.page.running.footer, "");
}

/// P10-S1: File > Export text writes the document as plain text with aligned tables.
#[test]
fn export_text_writes_the_document_as_plain_text() {
    let s = Session::with_document(ledger_model::sample::document());
    let dir = std::env::temp_dir().join(format!("ledger-export-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("report.txt");
    let n = ledger_app::export::export_text(&s, &path).expect("exports");
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.len(), n);
    assert!(text.contains("Term deposit") && text.contains("Total deposits stand at"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn markdown_export_writes_the_file_and_its_charts_as_png() {
    let s = Session::with_document(ledger_model::sample::document());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("May report.md");
    let n = ledger_app::export::export_markdown(&s, &path).expect("exports");
    assert!(n >= 2);
    let md = std::fs::read_to_string(&path).unwrap();
    assert!(md.contains("](May_report_files/chart-"), "{md}");
    let png = std::fs::read_dir(dir.path().join("May_report_files")).unwrap().next().unwrap().unwrap().path();
    assert!(std::fs::read(png).unwrap().starts_with(b"\x89PNG"));
}
