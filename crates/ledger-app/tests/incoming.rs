//! A document handed over by the system (P16-S3).

use std::path::PathBuf;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::{Block, BlockKind, Document, Paragraph};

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

#[test]
fn a_given_file_opens_after_asking_about_unsaved_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("given.ldg");
    let mut doc = Document::new("given");
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain("from Finder") } });
    ledger_io::save(&doc, &path).unwrap();

    let app = LedgerApp::new(Session::default(), Box::new(NoFiles));
    let mut h = Harness::builder().with_size([1000.0, 800.0]).build_ui_state(|ui, a: &mut LedgerApp| a.show(ui), app);
    h.run_steps(3);
    h.state_mut().session.apply(ledger_model::Command::SetReportDate { date: Some("2026-01-31".into()) }).unwrap();
    assert!(h.state().session.is_dirty());
    h.state_mut().open_file_later(path);
    h.run_steps(3);
    assert_eq!(h.state().session.doc.meta.report_date.as_deref(), Some("2026-01-31"), "waits for the answer");
    // Do not save: the given file opens.
    h.get_by_label("Don't save").click();
    h.run_steps(3);
    assert_eq!(h.state().session.text_block(id).unwrap().text.text, "from Finder");
}
