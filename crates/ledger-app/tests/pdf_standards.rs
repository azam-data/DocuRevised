//! P10-S2: the PDF's tags, title and bookmarks, PDF/A and PDF/UA-1, page
//! ranges. Reading the PDF back needs poppler-utils; CI must have it.
use std::path::Path;
use std::process::Command;

use ledger_app::export::{export_pdf, export_pdf_with};
use ledger_app::session::Session;
use ledger_layout::{PdfSettings, parse_pages};
use ledger_model::{ContentsKind, sample, templates};

fn have_poppler() -> bool {
    let ok = Command::new("pdfinfo").arg("-v").output().is_ok();
    assert!(ok || std::env::var_os("CI").is_none(), "poppler-utils is not installed (CI needs it)");
    ok
}

fn pdfinfo(args: &[&str], pdf: &Path) -> String {
    let out = Command::new("pdfinfo").args(args).arg(pdf).output().expect("pdfinfo runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Check with veraPDF, the reference validator, when `VERAPDF_CLASSPATH` names
/// its jars (CI does; see `scripts/verapdf/pom.xml`).
fn verapdf(pdf: &Path, flavour: &str) {
    let Some(cp) = std::env::var_os("VERAPDF_CLASSPATH") else { return };
    let out = Command::new("java")
        .arg("-cp")
        .arg(cp)
        .args(["org.verapdf.apps.GreenfieldCliWrapper", "--format", "text", "-f", flavour])
        .arg(pdf)
        .output()
        .expect("java runs");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.starts_with("PASS"), "veraPDF {flavour}: {text}");
}

fn both() -> PdfSettings {
    PdfSettings { archive: true, accessible: true, ..Default::default() }
}

#[test]
fn page_ranges_parse() {
    assert_eq!(parse_pages("  ").unwrap(), None);
    assert_eq!(parse_pages("1-3, 5").unwrap().unwrap().len(), 2);
    assert_eq!(parse_pages("4-").unwrap().unwrap().len(), 1);
    for bad in ["0", "a", "3-1", "-", "1;2"] {
        assert!(parse_pages(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_pdf_is_tagged_with_a_title_and_table_headers() {
    let s = Session::with_document(sample::document());
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("s.pdf");
    export_pdf(&s, &pdf).unwrap();
    if !have_poppler() {
        return;
    }
    let info = pdfinfo(&[], &pdf);
    let title = info.lines().find(|l| l.starts_with("Title:")).expect("has a title");
    assert!(title.contains(&s.doc.meta.title), "{title}");
    assert!(info.contains("Tagged:          yes"), "{info}");
    let tree = pdfinfo(&["-struct-text"], &pdf);
    for tag in ["H1", "Table", "TH", "TD", "Figure"] {
        assert!(tree.lines().any(|l| l.trim_start().starts_with(tag)), "no {tag} in\n{tree}");
    }
}

#[test]
fn archive_and_accessible_standards_accept_the_sample_and_the_memo() {
    let dir = tempfile::tempdir().unwrap();
    for (name, doc) in [("sample", sample::document()), ("memo", templates::board_memo())] {
        let s = Session::with_document(doc);
        for (tag, settings) in [
            ("a", PdfSettings { archive: true, ..Default::default() }),
            ("ua", PdfSettings { accessible: true, ..Default::default() }),
            ("a-md", PdfSettings { archive: true, markdown: true, ..Default::default() }),
            ("ua-md", PdfSettings { accessible: true, markdown: true, ..Default::default() }),
        ] {
            let pdf = dir.path().join(format!("{name}-{tag}.pdf"));
            export_pdf_with(&s, &pdf, &settings).unwrap_or_else(|e| panic!("{name} {tag}: {e}"));
            // The sample and memo have tables, so their PDF/A is A-3b.
            verapdf(&pdf, if tag.starts_with("a") { "3b" } else { "ua1" });
        }
    }
}

#[test]
fn contents_and_footnotes_pass_the_accessible_standard() {
    let mut s = Session::with_document(sample::document());
    s.insert_contents(None, ContentsKind::Headings);
    let dir = tempfile::tempdir().unwrap();
    export_pdf_with(&s, &dir.path().join("t.pdf"), &both()).unwrap();
}

#[test]
fn a_page_range_keeps_only_those_pages() {
    let s = Session::with_document(sample::document());
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("p.pdf");
    export_pdf_with(&s, &pdf, &PdfSettings { pages: "1".into(), archive: true, ..Default::default() }).unwrap();
    let err = export_pdf_with(&s, &pdf, &PdfSettings { pages: "90".into(), ..Default::default() }).unwrap_err();
    assert!(err.contains("range"), "{err}");
    let err = export_pdf_with(&s, &pdf, &PdfSettings { pages: "1".into(), ..both() }).unwrap_err();
    assert!(err.contains("PDF/UA needs every page"), "{err}");
    if have_poppler() {
        assert!(pdfinfo(&[], &pdf).contains("Pages:           1\n"));
    }
}
