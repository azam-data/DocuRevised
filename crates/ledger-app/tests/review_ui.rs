//! P18-S3: Track Changes on the page, in the Review tab and in exports.
use std::io::Read;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::more_actions::More;
use ledger_app::review_ui::{ReviewCmd, ReviewView};
use ledger_app::{Action, FilePicker, LedgerApp, Session};
use ledger_model::review::markup;
use ledger_model::*;

fn doc() -> Document {
    let mut doc = sample::document();
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain("Deposits grew this month.") } });
    doc
}

/// Tracked: a word deleted, a word added, a cell changed, a row deleted.
fn changed() -> Session {
    let mut s = Session::with_document(doc());
    s.set_tracking(true);
    let b = s.doc.blocks.last().unwrap().id;
    s.delete_range(DocRange::new(DocPos::new(b, 9), DocPos::new(b, 14))).unwrap();
    s.insert_text(DocRange::new(DocPos::new(b, 0), DocPos::new(b, 0)), "Total ").unwrap();
    let t = s.doc.tables.values().next().unwrap().clone();
    let (row, col) = *t
        .cells
        .iter()
        .find(|(k, c)| matches!(c.input, CellInput::Number(_)) && t.row_index(k.0) > Some(1))
        .unwrap()
        .0;
    assert!(s.set_cell_text(t.id, row, col, "987654"));
    assert!(s.delete_rows(t.id, &[t.rows[1]]));
    s
}

fn plain(b: &Block) -> String {
    match &b.kind {
        BlockKind::Paragraph { para } => para.runs.iter().map(|r| if let Run::Text { text, .. } = r { text.as_str() } else { "" }).collect(),
        _ => String::new(),
    }
}

#[test]
fn the_marked_document_draws_every_change_without_touching_the_text() {
    let s = changed();
    let m = markup(&s.doc);
    let last = plain(m.blocks.last().unwrap());
    assert!(last.starts_with("Total Deposits") && last.contains("grew "), "{last}");
    assert!(m.blocks.iter().any(|b| plain(b).contains("row deleted]")));
    assert!(m.tables.values().flat_map(|t| t.cells.values()).any(|c| c.markup.as_ref().is_some_and(|x| x.was.is_some())));
    // The page is made from it: deleted letters are no places of the document.
    let src = ledger_layout::typst_source(&m, s.calc());
    assert!(src.contains("strike[") && src.contains("#underline["));
    let mut compiler = ledger_layout::Compiler::new();
    let cache = ledger_layout::SourceCache::default().build(&m, s.calc());
    let layout = compiler.layout(&cache).unwrap();
    let b = s.doc.blocks.last().unwrap();
    let n = b.kind.clone();
    let len = match n {
        BlockKind::Paragraph { para } => para.char_len(),
        _ => 0,
    };
    assert!(layout.caret(b.id.0, len).is_some());
}

#[test]
fn pdf_and_word_exports_carry_the_changes() {
    let s = changed();
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("a.pdf");
    let settings = ledger_layout::PdfSettings { changes: true, ..Default::default() };
    assert!(ledger_app::export::export_pdf_with(&s, &pdf, &settings).unwrap() > 1000);

    let docx = dir.path().join("a.docx");
    ledger_app::export::export_docx(&s, &docx).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&docx).unwrap()).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    assert!(xml.contains("<w:ins ") && xml.contains("<w:del "), "no revisions");
    assert!(xml.contains("<w:delText") && xml.contains("987654"));
}

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

#[test]
fn the_review_tab_tracks_shows_and_answers() {
    let mut h = Harness::builder().with_size(eframe::egui::Vec2::new(1280.0, 800.0)).build_ui_state(
        |ui, app: &mut LedgerApp| app.show(ui),
        LedgerApp::new(Session::with_document(doc()), Box::new(NoPicker)),
    );
    h.run_steps(3);
    let run = |h: &mut Harness<'_, LedgerApp>, c| {
        let ctx = h.ctx.clone();
        h.state_mut().run(&ctx, Action::More(More::Review(c)));
        h.run_steps(3);
    };
    run(&mut h, ReviewCmd::Track);
    assert!(h.state().session.tracking());
    let b = h.state().session.doc.blocks.last().unwrap().id;
    let s = &mut h.state_mut().session;
    s.insert_text(DocRange::new(DocPos::new(b, 0), DocPos::new(b, 0)), "Total ").unwrap();
    h.run_steps(3);
    h.get_by_label("Added: Total ");
    for v in [ReviewView::Final, ReviewView::Original, ReviewView::Markup] {
        run(&mut h, ReviewCmd::View(v));
    }
    run(&mut h, ReviewCmd::Next);
    run(&mut h, ReviewCmd::Reject);
    assert!(h.state().session.changes().is_empty());
    h.get_by_label("No changes to answer.");
    assert_eq!(plain(h.state().session.doc.blocks.last().unwrap()), "Deposits grew this month.");
}
