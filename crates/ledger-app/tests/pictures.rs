//! P9-S3: pictures on the session, in Word and in the PDF.
use std::io::Read;

use ledger_app::{Session, export};
use ledger_model::{Alignment, Block, BlockKind, Document, Paragraph};

/// A 4 x 2 red PNG.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 2, 8, 2, 0, 0, 0, 240, 202, 234, 52, 0, 0, 0, 16, 73, 68,
    65, 84, 120, 156, 99, 248, 207, 192, 0, 71, 12, 200, 28, 0, 111, 170, 7, 249, 128, 220, 0, 40, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn session() -> Session {
    let mut doc = Document::new("t");
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain("Before") } });
    Session::with_document(doc)
}

#[test]
fn a_picture_is_one_undo_step_stored_once_and_its_settings_change() {
    let mut s = session();
    let first = s.doc.blocks[0].id;
    let a = s.insert_image(Some(first), PNG.to_vec()).unwrap();
    let b = s.insert_image(None, PNG.to_vec()).unwrap();
    assert_eq!(s.doc.media.len(), 1, "same bytes, one file");
    assert_eq!(s.doc.blocks.len(), 3);
    assert_eq!(ledger_app::docx_images::image_size(PNG), Some((4.0, 2.0)));

    let mut spec = s.image_of_block(a).unwrap().clone();
    spec.width_pct = 40;
    spec.align = Alignment::Right;
    spec.alt = "Logo".into();
    assert!(s.set_image(a, spec.clone()));
    assert!(!s.set_image(a, spec), "no change, no undo step");
    assert_eq!(s.image_of_block(a).unwrap().width_pct, 40);
    s.undo();
    assert_eq!(s.image_of_block(a).unwrap().width_pct, 100);
    s.undo();
    assert!(s.image_of_block(b).is_none());
    assert_eq!(s.doc.media.len(), 1, "the first picture still uses the file");
    s.undo();
    assert!(s.doc.media.is_empty(), "undo removes the file with the block");

    assert!(s.insert_image(None, b"GIF89a....".to_vec()).is_err());
}

#[test]
fn word_and_pdf_carry_the_picture() {
    let mut s = session();
    s.insert_image(None, PNG.to_vec()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.docx");
    export::export_docx(&s, &path).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut doc = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut doc).unwrap();
    assert!(doc.contains("<w:drawing>"), "{doc}");
    assert!((0..z.len()).any(|i| z.by_index(i).unwrap().name().unwrap().starts_with("word/media/")), "picture file in the docx");

    let pdf = dir.path().join("p.pdf");
    export::export_pdf(&s, &pdf).unwrap();
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.windows(8).any(|w| w == b"/Subtype") && bytes.windows(6).any(|w| w == b"/Image"), "an image in the PDF");
}
