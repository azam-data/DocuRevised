//! P9-S4: captions and cross-references on the session and in Word.
use std::io::Read;

use ledger_app::{Session, export};
use ledger_model::captions::MISSING_REF;
use ledger_model::{Block, BlockKind, CaptionKind, Paragraph};

fn session() -> Session {
    let mut doc = ledger_model::sample::document();
    let id = doc.ids.block();
    doc.blocks.insert(0, Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain("See ") } });
    Session::with_document(doc)
}

fn find(s: &Session, f: impl Fn(&BlockKind) -> bool) -> ledger_model::BlockId {
    s.doc.blocks.iter().find(|b| f(&b.kind)).expect("block").id
}

#[test]
fn captions_go_above_tables_below_charts_and_references_follow_them() {
    let mut s = session();
    let table = find(&s, |k| matches!(k, BlockKind::Table { .. }));
    let chart = find(&s, |k| matches!(k, BlockKind::Chart { .. } | BlockKind::Columns { .. }));
    let tc = s.insert_caption(table, "Deposits").unwrap().block();
    let fc = s.insert_caption(chart, "Trend").unwrap().block();
    let idx = |s: &Session, b| s.doc.block_index(b).unwrap();
    assert_eq!(idx(&s, tc) + 1, idx(&s, table), "table caption above");
    assert_eq!(idx(&s, fc), idx(&s, chart) + 1, "figure caption below");
    let tb = s.text_block(tc).unwrap();
    assert_eq!((tb.caption, tb.style.as_deref()), (Some(CaptionKind::Table), Some("Caption")));

    let first = s.doc.blocks[0].id;
    s.insert_ref(first, 4, tc, false).unwrap();
    assert_eq!(s.ref_shown((tc, false)), "Table 1");
    assert_eq!(ledger_app::page_select::text_slice(&s, first, 0, 5), "See Table 1");
    // Undo takes the reference out in one step.
    s.undo();
    assert_eq!(s.text_block(first).unwrap().text.len(), 4);
    s.redo();

    // Delete the caption: the reference says so instead of failing.
    s.apply(ledger_model::Command::RemoveBlock { id: tc }).unwrap();
    assert_eq!(ledger_app::page_select::text_slice(&s, first, 0, 5), format!("See {MISSING_REF}"));

    assert!(s.set_caption(first, Some(CaptionKind::Figure)));
    assert!(!s.set_caption(first, Some(CaptionKind::Figure)));
}

#[test]
fn word_gets_seq_ref_and_pageref_fields_with_bookmarks() {
    let mut s = session();
    let table = find(&s, |k| matches!(k, BlockKind::Table { .. }));
    let tc = s.insert_caption(table, "Deposits").unwrap().block();
    let heading = find(&s, |k| matches!(k, BlockKind::Heading { .. }));
    let first = s.doc.blocks[0].id;
    s.insert_ref(first, 4, tc, false).unwrap();
    s.insert_ref(first, 5, tc, true).unwrap();
    s.insert_ref(first, 6, heading, false).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.docx");
    export::export_docx(&s, &path).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let bm = format!("_Ref{}", tc.0);
    assert!(xml.contains(&format!("w:name=\"{bm}\"")), "caption bookmark");
    assert!(xml.contains("SEQ Table"), "{xml}");
    assert!(xml.contains(&format!("REF {bm}")) && xml.contains(&format!("PAGEREF {bm}")));
    assert!(xml.contains(&format!("_Ref{}", heading.0)), "heading bookmark");
}
