//! P8-S3: selections across blocks through `Session` and the clipboard formats.
use ledger_app::clipboard::{self, Clipboard};
use ledger_app::session::Session;
use ledger_model::*;

fn at(s: &Session, i: usize, offset: usize) -> DocPos {
    DocPos::new(s.doc.blocks[i].id, offset)
}

#[test]
fn cut_and_paste_through_the_session_undoes_in_one_step_each() {
    let mut s = Session::with_document(sample::document());
    let before = s.doc.clone();
    let last = s.doc.blocks.len() - 1;
    // From inside the heading to the end of the first paragraph after the table.
    let range = DocRange::new(at(&s, 0, 3), end_of(&s.doc, 2));
    let (frag, caret) = s.cut_range(range).unwrap();
    assert!(s.doc.blocks.len() < before.blocks.len());
    assert!(s.undo());
    assert_eq!(s.doc, before, "cut is one undo step");
    s.redo();
    // Paste it at the end of the document: the table comes back as a copy.
    let end = end_of(&s.doc, s.doc.blocks.len() - 1);
    let _ = (last, caret);
    let tables = s.doc.tables.len();
    s.paste(end, &frag).unwrap();
    assert_eq!(s.doc.tables.len(), tables + 1);
    // New ids were taken from the document's own generator, so a second paste cannot clash.
    let end = end_of(&s.doc, s.doc.blocks.len() - 1);
    s.paste(end, &frag).unwrap();
    let ids: std::collections::HashSet<_> = s.doc.blocks.iter().map(|b| b.id).collect();
    assert_eq!(ids.len(), s.doc.blocks.len());
}

#[test]
fn the_formats_show_values_not_formulas() {
    let s = Session::with_document(sample::document());
    let last = s.doc.blocks.len() - 1;
    let (frag, copied) = clipboard::copy(&s, DocRange::new(at(&s, 0, 0), end_of(&s.doc, last))).unwrap();
    assert!(copied.plain.contains("Deposits"), "{}", copied.plain);
    assert!(copied.plain.contains("Dhaka\t1,23,45,678.90"), "tab-separated table row: {}", copied.plain);
    assert!(!copied.plain.contains("=SUM"), "values, not formulas");
    assert!(copied.plain.contains("Total deposits stand at "), "the sentence with its field");
    assert!(copied.html.contains("<h1") && copied.html.contains("<table") && copied.html.contains("<th>"));
    assert!(copied.html.contains("<b>"), "bold survives");
    assert_eq!(Fragment::from_json(&copied.ledger).unwrap(), frag);
}

#[test]
fn paste_uses_the_own_format_when_the_system_clipboard_is_unchanged() {
    let mut s = Session::with_document(sample::document());
    let mut board = Clipboard::default();
    let (frag, copied) = clipboard::copy(&s, DocRange::new(at(&s, 1, 0), at(&s, 1, 1))).unwrap();
    board.remember(&copied, frag);
    let end = end_of(&s.doc, s.doc.blocks.len() - 1);
    let tables = s.doc.tables.len();
    clipboard::paste(&mut s, &board, end, &copied.plain, None).unwrap();
    assert_eq!(s.doc.tables.len(), tables + 1, "the table came back as a table");
    // Text from somewhere else is plain text, one paragraph per line.
    let end = end_of(&s.doc, 2); // the paragraph after the first table
    let blocks = s.doc.blocks.len();
    clipboard::paste(&mut s, &board, end, "first\r\nsecond\nthird", None).unwrap();
    assert_eq!(s.doc.blocks.len(), blocks + 2);
    assert_eq!(s.doc.tables.len(), tables + 1);
    assert!(s.undo());
    assert_eq!(s.doc.blocks.len(), blocks);
}

#[test]
fn style_and_delete_through_the_session_mark_it_dirty_and_undo_cleanly() {
    let mut s = Session::with_document(sample::document());
    let before = s.doc.clone();
    assert!(!s.is_dirty());
    assert!(s.style_range(DocRange::new(at(&s, 0, 0), at(&s, 0, 4)), StyleProp::Bold));
    assert!(s.is_dirty());
    assert!(s.align_range(DocRange::caret(at(&s, 0, 0)), Alignment::Right));
    assert!(s.undo() && s.undo());
    assert_eq!(s.doc, before);
    assert!(!s.is_dirty());
    assert!(s.delete_range(DocRange::caret(at(&s, 0, 2))).is_none());
}
