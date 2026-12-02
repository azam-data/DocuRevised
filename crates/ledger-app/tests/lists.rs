//! P9-S2: bullets and numbering on the session, the page keys and Word.
use std::io::Read;

use ledger_app::page_edit::{Key, PageCaret, apply};
use ledger_app::{Session, export};
use ledger_model::{Block, BlockKind, Document, ListKind, ListStart, Paragraph};

fn session(texts: &[&str]) -> Session {
    let mut doc = Document::new("t");
    for t in texts {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(*t) } });
    }
    Session::with_document(doc)
}

fn ids(s: &Session) -> Vec<ledger_model::BlockId> {
    s.doc.blocks.iter().map(|b| b.id).collect()
}

#[test]
fn numbering_toggles_on_a_selection_and_levels_change_in_one_step() {
    let mut s = session(&["a", "b", "c"]);
    let all = ids(&s);
    assert!(s.toggle_list(&all, ListKind::Number));
    assert!(all.iter().all(|b| s.list_item(*b).is_some_and(|l| l.kind == ListKind::Number)));
    assert!(s.list_level(&all[1..2], true));
    assert_eq!(s.list_item(all[1]).unwrap().level, 1);
    let m = ledger_model::lists::markers(&s.doc);
    assert_eq!([&m[&all[0]].text, &m[&all[1]].text, &m[&all[2]].text], ["1.", "a)", "2."]);
    // Bullets on items that are numbered switch them to bullets; again turns them off.
    assert!(s.toggle_list(&all, ListKind::Bullet));
    assert_eq!(s.list_item(all[1]).unwrap().level, 1, "the level stays");
    assert!(s.toggle_list(&all, ListKind::Bullet));
    assert!(all.iter().all(|b| s.list_item(*b).is_none()));
    s.undo();
    assert!(s.list_item(all[0]).is_some(), "one undo step");
    assert!(s.list_start(all[2], ListStart::Restart));
}

#[test]
fn enter_continues_the_list_and_ends_it_on_an_empty_item_backspace_too() {
    let mut s = session(&["first"]);
    let b = ids(&s)[0];
    s.toggle_list(&[b], ListKind::Number);
    let c = apply(&mut s, PageCaret { block: b, offset: 5 }, &Key::Insert("\n".into())).unwrap();
    assert_ne!(c.block, b);
    assert_eq!(s.list_item(c.block).map(|l| l.kind), Some(ListKind::Number), "the new item continues the list");
    let c = apply(&mut s, c, &Key::Insert("\n".into())).unwrap();
    assert_eq!(s.doc.blocks.len(), 2, "Enter on the empty item makes no new block");
    assert!(s.list_item(c.block).is_none(), "it ends the list");
    s.toggle_list(&[c.block], ListKind::Bullet);
    apply(&mut s, c, &Key::Backspace).unwrap();
    assert!(s.list_item(c.block).is_none(), "Backspace at the start removes the bullet");
    assert_eq!(s.doc.blocks.len(), 2);
}

#[test]
fn word_gets_numbering_with_a_restart() {
    let mut s = session(&["a", "b", "gap", "c"]);
    let all = ids(&s);
    s.toggle_list(&[all[0], all[1], all[3]], ListKind::Number);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("l.docx");
    export::export_docx(&s, &path).unwrap();
    let part = |name: &str| {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut v = String::new();
        z.by_name(name).unwrap().read_to_string(&mut v).unwrap();
        v
    };
    let doc = part("word/document.xml");
    assert_eq!(doc.matches("<w:numId w:val=\"101\" />").count(), 2, "{doc}");
    assert_eq!(doc.matches("<w:numId w:val=\"102\" />").count(), 1, "after the gap a new sequence");
    let num = part("word/numbering.xml");
    assert!(num.contains("lowerLetter") && num.contains("w:startOverride"), "{num}");
}
