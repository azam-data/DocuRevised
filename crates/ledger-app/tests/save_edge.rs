//! P7-S4: a failing disk, a file held by a sync service, and a second Ledger window,
//! as the person using the app meets them. Disk failures are simulated with
//! `Session::save_hook`; the byte-level cases are in `ledger-io/tests/save_failures.rs`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;

use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use ledger_app::session::{NeedsName, Notice};
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_io::Stage;
use ledger_model::{Command, sample};

#[derive(Clone, Default)]
struct FakePicker(Rc<RefCell<VecDeque<PathBuf>>>);

impl FilePicker for FakePicker {
    fn pick_open(&mut self) -> Option<PathBuf> {
        self.0.borrow_mut().pop_front()
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<PathBuf> {
        self.0.borrow_mut().pop_front()
    }
}

fn harness(session: Session) -> (Harness<'static, LedgerApp>, FakePicker) {
    let picker = FakePicker::default();
    let app = LedgerApp::new(session, Box::new(picker.clone()));
    let mut h = Harness::builder().with_size([1000.0, 800.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    (h, picker)
}

fn menu(h: &mut Harness<'_, LedgerApp>, top: &str, item: &str) {
    h.get_by_label(top).click();
    h.run();
    h.get(by().predicate(move |n| n.label().is_some_and(|l| l == item || l.starts_with(&format!("{item} Ctrl"))))).click();
    h.run();
}

/// A saved file, opened in a session with one unsaved edit.
fn edited_session(dir: &std::path::Path) -> (Session, PathBuf) {
    let path = dir.join("report.ldg");
    ledger_io::save(&sample::document(), &path).unwrap();
    let mut s = Session::default();
    s.open(&path).unwrap();
    s.apply(Command::SetTitle { title: "Edited".into() }).unwrap();
    (s, path)
}

fn error_text(s: &Session) -> String {
    match &s.notice {
        Some(Notice::Error(t)) => t.clone(),
        other => panic!("expected an error notice, got {other:?}"),
    }
}

#[test]
fn a_read_only_folder_sends_save_to_save_as() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, path) = edited_session(dir.path());
    let before = std::fs::read(&path).unwrap();
    session.save_hook = Some(Box::new(move |stage, p| {
        // This file's folder refuses new files; the file chosen next is fine.
        if stage == Stage::CreateTemp && p.file_name().is_some_and(|n| n == "report.ldg") {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        } else {
            Ok(())
        }
    }));
    let (mut h, picker) = harness(session);
    let elsewhere = dir.path().join("elsewhere.ldg");
    picker.0.borrow_mut().push_back(elsewhere.clone());
    menu(&mut h, "File", "Save");
    let s = &h.state().session;
    assert_eq!(s.path(), Some(elsewhere.as_path()), "Save As was offered and used");
    assert!(!s.is_dirty());
    assert_eq!(ledger_io::open(&elsewhere).unwrap().doc.meta.title, "Edited");
    assert_eq!(std::fs::read(&path).unwrap(), before, "the read-only file is untouched");
}

#[test]
fn a_full_disk_says_so_and_keeps_the_work_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, path) = edited_session(dir.path());
    let before = std::fs::read(&path).unwrap();
    session.save_hook = Some(Box::new(|stage, _| {
        if stage == Stage::WriteTemp { Err(io::Error::from(io::ErrorKind::StorageFull)) } else { Ok(()) }
    }));
    assert!(session.save().unwrap().is_err());
    assert!(session.is_dirty(), "still unsaved");
    let text = error_text(&session);
    assert!(text.contains("disk is full") && text.contains("Save As"), "{text}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_file_held_by_a_sync_service_is_saved_as_a_copy_and_the_person_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, path) = edited_session(dir.path());
    session.save_hook = Some(Box::new(move |stage, p| {
        if stage == Stage::Replace && p.file_name().is_some_and(|n| n == "report.ldg") {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        } else {
            Ok(())
        }
    }));
    session.save().unwrap().unwrap();
    let copy = dir.path().join("report (Ledger copy).ldg");
    assert_eq!(ledger_io::open(&copy).unwrap().doc.meta.title, "Edited", "the work is in the copy");
    let text = error_text(&session);
    assert!(text.contains("report (Ledger copy).ldg") && text.contains("another program"), "{text}");
    assert!(session.is_dirty(), "the file itself is not updated, so the window still shows unsaved changes");
    assert_eq!(ledger_io::open(&path).unwrap().doc, sample::document());
}

#[test]
fn a_second_ledger_warns_before_opening_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.ldg");
    ledger_io::save(&sample::document(), &path).unwrap();
    // The first window.
    let mut first = Session::default();
    first.open(&path).unwrap();

    let mut second = Session::default();
    assert!(matches!(second.open(&path), Err(ledger_io::FileError::InUse(_))));
    assert!(second.path().is_none(), "nothing was opened yet");
    let (mut h, _) = harness(second);
    h.get_by_label("File is already open");

    // Open read-only: can look, cannot save over it.
    h.get_by_label("Open read-only").click();
    h.run();
    let s = &mut h.state_mut().session;
    assert!(s.is_read_only() && s.path() == Some(path.as_path()));
    assert_eq!(s.save().unwrap_err(), NeedsName::ReadOnly);
    drop(first);
}

#[test]
fn open_anyway_is_possible_and_cancel_opens_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.ldg");
    ledger_io::save(&sample::document(), &path).unwrap();
    let mut first = Session::default();
    first.open(&path).unwrap();

    let mut second = Session::default();
    assert!(second.open(&path).is_err());
    let (mut h, _) = harness(second);
    h.get_by_label("Cancel").click();
    h.run();
    assert!(h.state().session.path().is_none());

    let mut third = Session::default();
    assert!(third.open(&path).is_err());
    let (mut h, _) = harness(third);
    h.get_by_label("Open anyway").click();
    h.run();
    assert!(!h.state().session.is_read_only() && h.state().session.path() == Some(path.as_path()));
    drop(first);
}

#[test]
fn closing_a_document_frees_it_for_another_window() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.ldg");
    ledger_io::save(&sample::document(), &path).unwrap();
    let mut first = Session::default();
    first.open(&path).unwrap();
    first.new_document();
    let mut second = Session::default();
    second.open(&path).unwrap();
    assert!(second.in_use.is_none());
    // Opening the file that is already open here is not a clash with itself.
    second.open(&path).unwrap();
}
