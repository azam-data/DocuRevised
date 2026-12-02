//! P9-S5: footnotes and contents blocks on the session and in Word.
use std::io::Read;

use ledger_app::{Session, export};
use ledger_model::{Block, BlockKind, ContentsKind, Document, Paragraph};

fn session() -> Session {
    let mut doc = Document::new("t");
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Heading { level: 1, para: Paragraph::plain("Liquidity") } });
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain("Deposits grew.") } });
    Session::with_document(doc)
}

#[test]
fn a_footnote_is_one_character_its_words_change_and_undo() {
    let mut s = session();
    let p = s.doc.blocks[1].id;
    s.insert_note(p, 13, "Unaudited.").unwrap();
    assert_eq!(s.text_block(p).unwrap().text.len(), 15);
    assert_eq!(s.note_near(p, 14), Some((13, "Unaudited.".to_string())));
    assert!(s.set_note(p, 13, "Unaudited, rounded."));
    assert!(!s.set_note(p, 13, "Unaudited, rounded."), "no change");
    assert!(!s.set_note(p, 2, "x"), "not a note");
    s.undo();
    assert_eq!(s.note_near(p, 14).unwrap().1, "Unaudited.");
    s.undo();
    assert_eq!(s.note_near(p, 14), None);
}

#[test]
fn contents_go_first_and_word_gets_a_toc_and_footnotes() {
    let mut s = session();
    let toc = s.insert_contents(None, ContentsKind::Headings).unwrap();
    assert_eq!(s.doc.blocks[0].id, toc);
    let p = s.doc.blocks[2].id;
    s.insert_note(p, 8, "Unaudited.").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.docx");
    export::export_docx(&s, &path).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut read = |name: &str| {
        let mut v = String::new();
        z.by_name(name).unwrap().read_to_string(&mut v).unwrap();
        v
    };
    let doc = read("word/document.xml");
    assert!(doc.contains("TOC \\o") && doc.contains("Liquidity"), "{doc}");
    assert!(doc.contains("w:footnoteReference"), "{doc}");
    assert!(read("word/footnotes.xml").contains("Unaudited."));
}
