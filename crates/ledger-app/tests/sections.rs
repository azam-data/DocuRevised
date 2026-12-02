//! P9-S6: sections, report date, logo and watermark on the session and in Word.
use std::io::Read;

use ledger_app::session::PageChange;
use ledger_app::{Session, export};
use ledger_model::{BlockKind, Document, Paragraph};

/// A 4 x 2 red PNG.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 2, 8, 2, 0, 0, 0, 240, 202, 234, 52, 0, 0, 0, 16, 73, 68,
    65, 84, 120, 156, 99, 248, 207, 192, 0, 71, 12, 200, 28, 0, 111, 170, 7, 249, 128, 220, 0, 40, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn session() -> Session {
    let mut doc = Document::new("Board memo");
    for t in ["Front", "Body"] {
        let id = doc.ids.block();
        doc.blocks.push(ledger_model::Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(t) } });
    }
    Session::with_document(doc)
}

#[test]
fn page_changes_are_one_step_and_a_section_starts_with_the_setup_above() {
    let mut s = session();
    let mut page = s.doc.page.clone();
    page.watermark = "DRAFT".into();
    page.running.header_right = "As at {date}".into();
    let c = PageChange { section: None, page, restart_at: None, report_date: "2026-12-31".into(), logo: Some(PNG.to_vec()) };
    assert!(s.change_page(c.clone()));
    assert_eq!(s.doc.meta.report_date.as_deref(), Some("2026-12-31"));
    let logo = s.doc.page.running.logo.clone().expect("logo");
    assert!(s.doc.media.contains_key(&logo));
    s.undo();
    assert!(s.doc.media.is_empty() && s.doc.meta.report_date.is_none() && s.doc.page.watermark.is_empty());
    s.redo();
    assert!(!s.change_page(PageChange { report_date: "31/12/2026".into(), ..c.clone() }), "not a date");

    let front = s.doc.blocks[0].id;
    let sec = s.insert_section_break(Some(front)).unwrap();
    assert_eq!(s.doc.blocks[1].id, sec);
    let (mut p, _) = s.page_at(sec);
    assert_eq!(p.watermark, "DRAFT", "the section starts as the document");
    p.landscape = true;
    assert!(s.change_page(PageChange { section: Some(sec), page: p, restart_at: Some(1), logo: None, ..c }));
    assert!(matches!(&s.doc.blocks[1].kind, BlockKind::SectionBreak { page, restart_at: Some(1) } if page.landscape));
    assert!(!s.doc.page.landscape, "the document's own setup is unchanged");
}

#[test]
fn word_gets_sections_and_header_parts_with_fields() {
    let mut s = session();
    s.doc.meta.report_date = Some("2026-12-31".into());
    s.doc.page.running.header_right = "As at {date}".into();
    s.doc.page.running.footer_center = "{page} of {pages}".into();
    let sec = s.insert_section_break(Some(s.doc.blocks[0].id)).unwrap();
    let (mut p, _) = s.page_at(sec);
    p.landscape = true;
    let c = PageChange { section: Some(sec), page: p, restart_at: Some(3), report_date: "2026-12-31".into(), logo: None };
    assert!(s.change_page(c));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.docx");
    export::export_docx(&s, &path).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut read = |name: &str| {
        let mut v = String::new();
        z.by_name(name).unwrap().read_to_string(&mut v).unwrap();
        v
    };
    let doc = read("word/document.xml");
    assert_eq!(doc.matches("<w:sectPr").count(), 2, "one section ends at the break, the last is the document's");
    assert!(doc.contains("w:orient=\"landscape\"") && doc.contains("w:start=\"3\""), "{doc}");
    let header = read("word/header1.xml");
    assert!(header.contains("As at ") && header.contains("31 December 2026"), "{header}");
    let footer = read("word/footer1.xml");
    assert!(footer.contains("PAGE") && footer.contains("NUMPAGES"), "{footer}");
}
