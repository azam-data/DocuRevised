//! P7-S4: saving when the folder is read-only, the disk is full, the network drive
//! is away or OneDrive holds the file. A bad disk is simulated by failing a step of
//! the save (`save_resilient_with`), because the real thing cannot be made in a test
//! on every system.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ledger_io::*;
use ledger_model::*;

fn denied() -> io::Error {
    io::Error::from(io::ErrorKind::PermissionDenied)
}

fn network() -> io::Error {
    io::Error::from_raw_os_error(if cfg!(windows) { 64 } else { 100 })
}

fn opts(fallback: Option<&Path>) -> SaveOptions {
    SaveOptions { retry_waits: vec![Duration::ZERO, Duration::ZERO], fallback_dir: fallback.map(Path::to_path_buf) }
}

/// A file on disk and the edited document that should replace it.
fn setup() -> (tempfile::TempDir, PathBuf, Document, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.ldg");
    save(&sample::document(), &path).unwrap();
    let before = std::fs::read(&path).unwrap();
    let mut edited = sample::document();
    edited.meta.title = "Edited".into();
    (dir, path, edited, before)
}

/// Nothing but the report (and its backup, if any) is left in the folder.
fn only_report_files(dir: &Path) {
    let names: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(names.iter().all(|n| n == "report.ldg" || n == "report.ldg.bak"), "stray files: {names:?}");
}

fn kind_of(e: &FileError) -> SaveKind {
    match e {
        FileError::Save { kind, .. } => *kind,
        other => panic!("expected a classified save error, got {other}"),
    }
}

#[test]
fn a_read_only_folder_is_reported_and_nothing_changes() {
    let (dir, path, edited, before) = setup();
    let mut attempts = 0;
    let err = save_resilient_with(&edited, &path, &Extras::default(), &opts(None), &mut |stage, _| {
        attempts += 1;
        if stage == Stage::CreateTemp { Err(denied()) } else { Ok(()) }
    })
    .unwrap_err();
    assert_eq!(kind_of(&err), SaveKind::ReadOnly);
    assert_eq!(attempts, 1, "no point retrying a read-only folder");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    only_report_files(dir.path());
}

#[cfg(unix)]
#[test]
fn a_really_read_only_folder_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, path, edited, before) = setup();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    // Root ignores folder permissions; nothing to test then.
    let root = std::fs::File::create(dir.path().join("probe")).is_ok();
    if !root {
        let err = save_resilient(&edited, &path, &Extras::default(), &opts(None)).unwrap_err();
        assert_eq!(kind_of(&err), SaveKind::ReadOnly);
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_full_disk_leaves_the_old_file_and_no_litter() {
    for failing in [Stage::WriteTemp, Stage::Backup, Stage::Replace] {
        let (dir, path, edited, before) = setup();
        let mut attempts = 0;
        let err = save_resilient_with(&edited, &path, &Extras::default(), &opts(None), &mut |stage, _| {
            attempts += 1;
            if stage == failing { Err(io::Error::from(io::ErrorKind::StorageFull)) } else { Ok(()) }
        })
        .unwrap_err();
        assert_eq!(kind_of(&err), SaveKind::DiskFull, "{failing:?}");
        assert_eq!(attempts, [Stage::CreateTemp, Stage::WriteTemp, Stage::Backup, Stage::Replace].iter().position(|s| *s == failing).unwrap() + 1);
        assert_eq!(std::fs::read(&path).unwrap(), before, "{failing:?}: the old file is intact");
        assert_eq!(open(&path).unwrap().doc, sample::document());
        only_report_files(dir.path());
    }
}

#[test]
fn a_file_held_by_onedrive_is_retried_and_then_saved() {
    let (_dir, path, edited, _) = setup();
    let mut failures = 0;
    let saved = save_resilient_with(&edited, &path, &Extras::default(), &opts(None), &mut |stage, p| {
        if stage == Stage::Replace && p == path && failures < 2 {
            failures += 1;
            Err(denied())
        } else {
            Ok(())
        }
    })
    .unwrap();
    assert_eq!(saved, Saved::InPlace, "the sync passed on the third try");
    assert_eq!(open(&path).unwrap().doc.meta.title, "Edited");
}

#[test]
fn a_file_that_stays_held_is_saved_as_a_copy_beside_it() {
    let (dir, path, edited, before) = setup();
    let mut tries = 0;
    let saved = save_resilient_with(&edited, &path, &Extras::default(), &opts(None), &mut |stage, p| {
        if stage == Stage::Replace && p == path {
            tries += 1;
            Err(denied())
        } else {
            Ok(())
        }
    })
    .unwrap();
    assert_eq!(tries, 3, "one try and two retries");
    let Saved::Copy { path: copy, why } = saved else { panic!("expected a copy") };
    assert_eq!(why, SaveKind::Locked);
    assert_eq!(copy, dir.path().join("report (Ledger copy).ldg"));
    assert_eq!(open(&copy).unwrap().doc.meta.title, "Edited", "the work is in the copy");
    assert_eq!(std::fs::read(&path).unwrap(), before, "the held file is untouched");
}

#[test]
fn a_network_drive_that_goes_away_saves_to_the_local_fallback_folder() {
    let (dir, path, edited, before) = setup();
    let local = tempfile::tempdir().unwrap();
    let saved = save_resilient_with(&edited, &path, &Extras::default(), &opts(Some(local.path())), &mut |stage, p| {
        // Everything on the "drive" fails; the local folder is fine.
        if p.starts_with(dir.path()) && stage != Stage::CreateTemp { Err(network()) } else { Ok(()) }
    })
    .unwrap();
    let Saved::Copy { path: copy, why } = saved else { panic!("expected a copy") };
    assert_eq!(why, SaveKind::Network);
    assert!(copy.starts_with(local.path()), "not beside the file on the dead drive: {copy:?}");
    assert_eq!(open(&copy).unwrap().doc.meta.title, "Edited");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_network_drive_that_comes_back_in_time_saves_in_place() {
    let (_dir, path, edited, _) = setup();
    let mut failures = 0;
    let saved = save_resilient_with(&edited, &path, &Extras::default(), &opts(None), &mut |stage, _| {
        if stage == Stage::WriteTemp && failures < 1 {
            failures += 1;
            Err(network())
        } else {
            Ok(())
        }
    })
    .unwrap();
    assert_eq!(saved, Saved::InPlace);
}

#[test]
fn when_no_copy_can_be_made_either_the_error_comes_back() {
    let (_dir, path, edited, before) = setup();
    let err = save_resilient_with(&edited, &path, &Extras::default(), &opts(None), &mut |stage, _| {
        if stage == Stage::Replace { Err(denied()) } else { Ok(()) }
    })
    .unwrap_err();
    assert_eq!(kind_of(&err), SaveKind::Locked);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn an_unknown_error_is_not_retried_and_not_copied() {
    let (dir, path, edited, before) = setup();
    let mut attempts = 0;
    let err = save_resilient_with(&edited, &path, &Extras::default(), &opts(None), &mut |stage, _| {
        attempts += 1;
        if stage == Stage::WriteTemp { Err(io::Error::other("odd")) } else { Ok(()) }
    })
    .unwrap_err();
    assert_eq!(kind_of(&err), SaveKind::Other);
    assert_eq!(attempts, 2);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    only_report_files(dir.path());
}

#[test]
fn a_good_save_is_in_place_and_keeps_a_backup() {
    let (dir, path, edited, _) = setup();
    assert_eq!(save_resilient(&edited, &path, &Extras::default(), &opts(None)).unwrap(), Saved::InPlace);
    assert!(dir.path().join("report.ldg.bak").exists());
}
