//! P7-S3: files written by every format version stay readable forever.
//!
//! `tests/fixtures/v<N>/report.ldg` is a file in format N, made from the sample
//! document (made-up numbers). `expect.txt` says what opening it must give. When
//! the format version goes up, add `v<N+1>` (`cargo test -p ledger-io --test
//! fixtures regenerate -- --ignored` writes it from the sample) and never change an
//! old fixture: a failing test here means old files no longer open.

use std::io::Write;
use std::path::{Path, PathBuf};

use ledger_io::*;
use ledger_model::*;

fn dir(version: u32) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/v{version}"))
}

/// What a document must look like, in words: stable across code changes.
fn summary(doc: &Document) -> String {
    let mut out = format!("title: {}\nblocks: {}\n", doc.meta.title, doc.blocks.len());
    for t in doc.tables.values() {
        out += &format!("table {}: {} rows x {} columns, {} cells\n", t.name, t.rows.len(), t.columns.len(), t.cells.len());
        for ((row, col), cell) in &t.cells {
            if let CellInput::Formula(f) = &cell.input {
                let at = format!("{}{}", col_letter(t.columns.iter().position(|c| c.id == *col).unwrap()), t.row_index(*row).unwrap() + 1);
                out += &format!("  {at} {}\n", formula::to_a1(doc, t.id, f));
            }
        }
    }
    for c in doc.charts.values() {
        out += &format!("chart: {} ({:?})\n", c.title, c.kind);
    }
    out
}

fn col_letter(i: usize) -> char {
    (b'A' + i as u8) as char
}

#[test]
fn every_format_version_has_a_fixture_that_opens() {
    for version in 1..=FORMAT_VERSION {
        let d = dir(version);
        let opened = open(&d.join("report.ldg")).unwrap_or_else(|e| panic!("v{version}: {e}"));
        assert_eq!(opened.manifest.format_version, version, "v{version} fixture has the wrong version");
        assert!(!opened.recovered_from_backup && !opened.from_newer);
        let expect = std::fs::read_to_string(d.join("expect.txt")).unwrap();
        assert_eq!(summary(&opened.doc), expect, "v{version}: opening gave a different document");
        // Saving it again writes the current format, and that reads back the same.
        let tmp = tempfile::tempdir().unwrap();
        let again = tmp.path().join("again.ldg");
        save(&opened.doc, &again).unwrap();
        let reopened = open(&again).unwrap();
        assert_eq!(reopened.manifest.format_version, FORMAT_VERSION);
        assert_eq!(reopened.doc, opened.doc, "v{version}: resaving changed the document");
    }
}

/// Older formats held less about a chart (no data labels, say), so charts are compared by what they show.
#[test]
fn all_fixtures_hold_the_same_document() {
    let first = open(&dir(1).join("report.ldg")).unwrap().doc;
    for version in 2..=FORMAT_VERSION {
        let doc = open(&dir(version).join("report.ldg")).unwrap().doc;
        assert!(doc.meta == first.meta && doc.page == first.page && doc.blocks == first.blocks, "v{version}: text");
        assert!(doc.tables == first.tables, "v{version}: tables");
        let charts = |d: &Document| d.charts.values().map(|c| (c.id, c.title.clone(), c.kind, c.range)).collect::<Vec<_>>();
        assert!(charts(&doc) == charts(&first), "v{version}: charts");
    }
}

/// Writes the fixtures. Run on purpose, never in CI.
#[test]
#[ignore]
fn regenerate() {
    let doc = sample::document();
    for version in 1..=FORMAT_VERSION {
        let d = dir(version);
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("report.ldg");
        let mut to_save = doc.clone();
        if version == 1 {
            // Format 1 stored formulas as A1 text.
            let ids: Vec<TableId> = to_save.tables.keys().copied().collect();
            for id in ids {
                let snapshot = to_save.clone();
                for cell in to_save.tables.get_mut(&id).unwrap().cells.values_mut() {
                    if let CellInput::Formula(f) = &mut cell.input {
                        *f = formula::to_a1(&snapshot, id, f);
                    }
                }
            }
        }
        save(&to_save, &path).unwrap();
        let _ = std::fs::remove_file(ledger_io::backup_path(&path));
        rewrite(&path, version, &doc);
        std::fs::write(d.join("expect.txt"), summary(&doc)).unwrap();
    }
}

/// Make the file look like one written by `version`: its manifest, and the older chart shape.
fn rewrite(path: &Path, version: u32, doc: &Document) {
    let bytes = std::fs::read(path).unwrap();
    let mut src = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..src.len() {
        let mut f = src.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        out.start_file(&name, opts).unwrap();
        if name == "manifest.json" && version < FORMAT_VERSION {
            let m = Manifest { format_version: version, minimum_reader_version: version, app: format!("ledger fixture v{version}") };
            out.write_all(&serde_json::to_vec_pretty(&m).unwrap()).unwrap();
        } else if name.starts_with("charts/") && version < 3 {
            let c = doc.charts.values().find(|c| name == format!("charts/{}.json", c.id.0)).unwrap();
            let t = &doc.tables[&c.range.table];
            let (a, b) = (t.row_index(c.range.top).unwrap(), t.row_index(c.range.bottom).unwrap());
            let (l, r) = (
                t.columns.iter().position(|x| x.id == c.range.left).unwrap(),
                t.columns.iter().position(|x| x.id == c.range.right).unwrap(),
            );
            let legacy = serde_json::json!({
                "id": c.id, "title": c.title, "kind": "column", "table": t.id,
                "rows": t.rows[a..=b], "cols": t.columns[l..=r].iter().map(|c| c.id).collect::<Vec<_>>(),
            });
            out.write_all(&serde_json::to_vec_pretty(&legacy).unwrap()).unwrap();
        } else {
            std::io::copy(&mut f, &mut out).unwrap();
        }
    }
    out.finish().unwrap();
}
