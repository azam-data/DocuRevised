//! P9-S1: named paragraph and character styles on the session and in the Word export.
use std::io::Read;

use ledger_app::{Session, export};
use ledger_model::{Block, BlockKind, Document, Paragraph, StyleProp};

fn session() -> Session {
    let mut doc = Document::new("t");
    for t in ["Monthly memo", "Body text"] {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(t) } });
    }
    Session::with_document(doc)
}

#[test]
fn a_style_applies_changes_and_undoes_in_one_step() {
    let mut s = session();
    let b = s.doc.blocks[0].id;
    assert_eq!(s.para_style(b).as_deref(), Some("Normal"));
    assert!(s.set_para_style(b, "Title"));
    assert_eq!(s.para_style(b).as_deref(), Some("Title"));
    assert!(s.set_para_style(b, "Heading 2"));
    assert!(matches!(s.doc.blocks[0].kind, BlockKind::Heading { level: 2, .. }));
    assert!(s.set_para_style(b, "Normal"));
    assert!(matches!(&s.doc.blocks[0].kind, BlockKind::Paragraph { para } if para.style.is_none()));
    s.undo();
    s.undo();
    assert_eq!(s.para_style(b).as_deref(), Some("Title"));

    let mut sheet = s.doc.styles.clone();
    sheet.paragraph.get_mut("Title").unwrap().size_pt = 30.0;
    assert!(s.set_styles(sheet));
    assert_eq!(s.doc.styles.para("Title").size_pt, 30.0);
    s.undo();
    assert_eq!(s.doc.styles.para("Title").size_pt, 22.0);
}

#[test]
fn word_gets_the_styles_and_the_style_names() {
    let mut s = session();
    let (b0, b1) = (s.doc.blocks[0].id, s.doc.blocks[1].id);
    s.set_para_style(b0, "Title");
    s.toggle_style(b1, 0, 4, StyleProp::Strong);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.docx");
    export::export_docx(&s, &path).unwrap();
    let part = |name: &str| {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut v = String::new();
        z.by_name(name).unwrap().read_to_string(&mut v).unwrap();
        v
    };
    let doc = part("word/document.xml");
    assert!(doc.contains("w:pStyle w:val=\"Title\""), "{doc}");
    assert!(doc.contains("w:rStyle w:val=\"Strong\""));
    let styles = part("word/styles.xml");
    assert!(styles.contains("w:styleId=\"Title\"") && styles.contains("w:styleId=\"Heading1\"") && styles.contains("w:styleId=\"Strong\""));
    assert!(styles.contains("Source Sans 3") || styles.contains("Libertinus Serif"));
}
