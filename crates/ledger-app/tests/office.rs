//! P14-S1: the files of the real-Office check. With `LEDGER_SOFFICE=1` (CI job
//! `office`) LibreOffice opens each one, as the cheaper check before Excel and
//! Word on the owner's PC (`scripts/office_check.ps1`).

use std::path::Path;
use std::process::Command;

fn convert(soffice_args: &[&str], out: &Path, file: &Path) {
    let profile = format!("-env:UserInstallation=file://{}", out.join("profile").display());
    let status = Command::new("soffice")
        .arg(&profile)
        .arg("--headless")
        .args(soffice_args)
        .arg("--outdir")
        .arg(out)
        .arg(file)
        .output()
        .expect("soffice runs");
    assert!(status.status.success(), "{}: {}", file.display(), String::from_utf8_lossy(&status.stderr));
}

#[test]
fn the_office_corpus_is_written_and_opens() {
    let dir = tempfile::tempdir().unwrap();
    let n = ledger_app::office_corpus::write(dir.path()).unwrap();
    let text = std::fs::read_to_string(dir.path().join("expected.json")).unwrap();
    let expected: serde_json::Value = serde_json::from_str(&text).unwrap();
    let files = expected["files"].as_array().unwrap();
    assert_eq!(files.len(), n);
    assert!(files.iter().all(|f| !f["cells"].as_array().unwrap().is_empty()));
    assert!(files.iter().any(|f| f["tracked"] == true && f["comments"] == 1));
    if std::env::var_os("LEDGER_SOFFICE").is_none() {
        return;
    }
    let out = dir.path().join("lo");
    for f in files {
        let name = f["name"].as_str().unwrap();
        // Every sheet to CSV, with the values as shown.
        let csv = "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true,true,false,false,-1";
        convert(&["--convert-to", csv], &out, &dir.path().join(format!("{name}.xlsx")));
        convert(&["--convert-to", "pdf"], &out, &dir.path().join(format!("{name}.docx")));
        assert!(out.join(format!("{name}.pdf")).exists(), "{name}.docx did not open");
    }
    let mut sheets = 0;
    for entry in std::fs::read_dir(&out).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "csv") {
            sheets += 1;
            let csv = std::fs::read_to_string(&path).unwrap();
            for code in ["#NAME?", "#REF!", "#VALUE!", "#DIV/0!", "Err:"] {
                assert!(!csv.contains(code), "{}: {code}", path.display());
            }
        }
    }
    assert!(sheets >= files.len(), "only {sheets} sheets converted");
}
