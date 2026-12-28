//! Spell check in the app (P16-S2).

use std::path::PathBuf;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::{Block, BlockId, BlockKind, Document, Language, Paragraph};

struct NoFiles;

impl FilePicker for NoFiles {
    fn pick_open(&mut self) -> Option<PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<PathBuf> {
        None
    }
    fn pick_latex_save(&mut self, _: &str) -> Option<PathBuf> {
        None
    }
}

fn typed(text: &str) -> (Session, BlockId) {
    let mut doc = Document::new("t");
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(text) } });
    (Session::with_document(doc), id)
}

fn text(s: &Session, id: BlockId) -> String {
    s.text_block(id).unwrap().text.text
}

#[test]
fn a_correction_is_one_undo_step_and_language_is_saved() {
    let (mut s, id) = typed("Liquidty is fine");
    assert_eq!(s.replace_word(id, 0, 8, "Liquidty", "Liquidity"), Some(9));
    assert_eq!(text(&s, id), "Liquidity is fine");
    s.undo();
    assert_eq!(text(&s, id), "Liquidty is fine");
    assert_eq!(s.replace_word(id, 0, 3, "xyz", "a"), None, "the text moved on");

    s.apply(ledger_model::Command::SetLanguage { language: Language::EnglishUs }).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ldg");
    ledger_io::save(&s.doc, &path).unwrap();
    assert_eq!(ledger_io::open(&path).unwrap().doc.language, Language::EnglishUs);
    s.undo();
    assert_eq!(s.doc.language, Language::EnglishUk);
}

#[test]
fn next_misspelling_selects_the_word() {
    let (s, id) = typed("The report on liquidty is ready");
    let mut app = LedgerApp::new(s, Box::new(NoFiles));
    app.set_page_mode(true);
    let mut h = Harness::builder().with_size([1600.0, 1000.0]).build_ui_state(|ui, a: &mut LedgerApp| a.show(ui), app);
    h.run_steps(4);
    h.get_by_label("Review").click();
    h.run_steps(3);
    h.get_by_label("Next misspelling").click();
    h.run_steps(3);
    let sel = h.state().preview.selection().unwrap();
    assert_eq!((sel.anchor.block, sel.anchor.offset, sel.focus.offset), (id, 14, 22));
}
