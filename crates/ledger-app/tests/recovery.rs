//! P7-S1: autosave and crash recovery. The kill test starts a copy of this test
//! program as a child that writes a recovery file, kills it, and restores.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::recovery::{self, Writer};
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::{BlockKind, Command, Document};

fn doc_with(text: &str) -> Document {
    let mut s = Session::default();
    s.insert_paragraph_after(None).unwrap();
    let id = s.doc.blocks[0].id;
    s.apply(Command::SetBlock { id, kind: BlockKind::Paragraph { para: ledger_model::Paragraph::plain(text) } }).unwrap();
    s.doc.clone()
}

fn first_text(doc: &Document) -> String {
    match doc.blocks.first().map(|b| &b.kind) {
        Some(
BlockKind::Paragraph { para }) => para
            .runs
            .iter()
            .map(|r| match r {
                ledger_model::Run::Text { text, .. } => text.as_str(),
                _ => "",
            })
            .collect(),
        _ => String::new(),
    }
}

/// Child mode: write a recovery file, tell the parent, then wait to be killed.
#[test]
fn child_writer() {
    let Some(profile) = std::env::var_os("LEDGER_TEST_CHILD_PROFILE") else { return };
    let mut w = Writer::new(Path::new(&profile)).unwrap();
    w.write(&doc_with("typed before the crash"), Some(Path::new("/work/report.ldg")));
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn killed_process_leaves_a_recovery_file_that_restores_the_edit() {
    let profile = tempfile::tempdir().unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["child_writer", "--exact", "--nocapture"])
        .env("LEDGER_TEST_CHILD_PROFILE", profile.path())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // Wait until the meta file (written last) exists, then kill the child.
    let start = Instant::now();
    while recovery_files(profile.path(), "meta") == 0 {
        assert!(start.elapsed() < Duration::from_secs(60), "child never wrote a recovery file");
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().unwrap();
    child.wait().unwrap();

    let found = recovery::scan(profile.path());
    assert_eq!(found.len(), 1, "the dead instance's file is offered");
    assert_eq!(found[0].meta.original.as_deref(), Some(Path::new("/work/report.ldg")));
    assert_eq!(first_text(&found[0].load().unwrap()), "typed before the crash");
}

fn recovery_files(profile: &Path, ext: &str) -> usize {
    std::fs::read_dir(recovery::recovery_dir(profile))
        .map(|d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == ext)).count())
        .unwrap_or(0)
}

#[test]
fn a_running_instance_is_not_offered_and_a_clean_exit_leaves_nothing() {
    let profile = tempfile::tempdir().unwrap();
    let mut w = Writer::new(profile.path()).unwrap();
    w.write(&doc_with("mine"), None);
    // Wait for the worker.
    let start = Instant::now();
    while recovery_files(profile.path(), "meta") == 0 && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(recovery::scan(profile.path()).is_empty(), "this instance still runs");
    w.finish();
    assert_eq!(recovery_files(profile.path(), "meta"), 0);
    assert_eq!(recovery_files(profile.path(), "ldg"), 0);
    assert_eq!(recovery_files(profile.path(), "lock"), 0);
}

#[derive(Default)]
struct NoPicker;

impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<PathBuf> {
        None
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<PathBuf> {
        None
    }
}

/// Leave a recovery file behind the way a crashed run would: write it, then forget the writer.
fn crashed_run(profile: &Path, doc: &Document, original: Option<&Path>) {
    let mut w = Writer::new(profile).unwrap();
    w.write(doc, original);
    w.flush();
    // Dropping `w` releases the lock, like a dead process, and flush kept the files.
    drop(w);
}

fn restart(profile: &Path) -> Harness<'static, LedgerApp> {
    let mut app = LedgerApp::new(Session::default(), Box::new(NoPicker));
    app.enable_autosave(profile);
    let mut h = Harness::builder().with_size([1000.0, 800.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    h
}

#[test]
fn restore_shows_the_edit_and_discard_removes_the_file() {
    let profile = tempfile::tempdir().unwrap();
    let saved_as = profile.path().join("report.ldg");
    crashed_run(profile.path(), &doc_with("edit after last save"), Some(&saved_as));

    let mut h = restart(profile.path());
    h.get_by_label("Restore");
    h.get_by_label("Keep both");
    h.get_by_label("Discard");
    h.get_by_label("Restore").click();
    h.run();
    let app = h.state();
    assert_eq!(first_text(&app.session.doc), "edit after last save");
    assert!(app.session.is_dirty());
    assert_eq!(app.session.path(), Some(saved_as.as_path()));
    let left = recovery::scan(profile.path());
    assert!(left.is_empty(), "the offered file is consumed: {left:?} {:?}", std::fs::read_dir(recovery::recovery_dir(profile.path())).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());

    // A second crash, this time the user discards.
    crashed_run(profile.path(), &doc_with("throw away"), None);
    let mut h = restart(profile.path());
    h.get_by_label("Discard").click();
    h.run();
    assert_eq!(first_text(&h.state().session.doc), "");
    assert!(recovery::scan(profile.path()).is_empty());
}

#[test]
fn keep_both_opens_a_new_document_and_leaves_the_file_alone() {
    let profile = tempfile::tempdir().unwrap();
    let on_disk = profile.path().join("report.ldg");
    ledger_io::save(&doc_with("on disk"), &on_disk).unwrap();
    crashed_run(profile.path(), &doc_with("recovered"), Some(&on_disk));

    let mut h = restart(profile.path());
    h.get_by_label("Keep both").click();
    h.run();
    let app = h.state();
    assert_eq!(first_text(&app.session.doc), "recovered");
    assert_eq!(app.session.path(), None);
    assert_eq!(first_text(&ledger_io::open(&on_disk).unwrap().doc), "on disk");
}

#[test]
fn a_damaged_file_offers_open_backup_in_a_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.ldg");
    let doc = doc_with("good copy");
    ledger_io::save(&doc, &path).unwrap();
    ledger_io::save(&doc, &path).unwrap();
    std::fs::write(&path, b"damaged").unwrap();

    let mut session = Session::default();
    assert!(session.open(&path).is_err());
    let app = LedgerApp::new(session, Box::new(NoPicker));
    let mut h = Harness::builder().with_size([1000.0, 800.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    h.get_by_label("This file is damaged");
    h.get_by_label("Open backup").click();
    h.run();
    assert_eq!(first_text(&h.state().session.doc), "good copy");
    assert!(h.state().session.is_dirty());
}
