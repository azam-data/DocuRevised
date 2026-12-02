//! P7-S3: a file from a newer minor version keeps what this version does not know
//! when it is saved: extra fields (at the top, inside blocks, columns and cells)
//! and extra files.

use std::io::{Read, Write};
use std::path::Path;

use ledger_io::*;
use ledger_model::*;
use serde_json::{Value, json};

/// Read every entry of a `.ldg` as (name, bytes).
fn entries(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).unwrap();
            (f.name().unwrap().to_string(), buf)
        })
        .collect()
}

fn write_entries(path: &Path, entries: &[(String, Vec<u8>)]) {
    let mut out = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        out.start_file(name, opts).unwrap();
        out.write_all(bytes).unwrap();
    }
    out.finish().unwrap();
}

fn json_of(path: &Path, name: &str) -> Value {
    let (_, bytes) = entries(path).into_iter().find(|(n, _)| n == name).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// A file as "version 4" might write it: a minor step above this version, readable by it.
fn newer_file(path: &Path) -> Document {
    let doc = sample::document();
    save(&doc, path).unwrap();
    let table = *doc.tables.keys().next().unwrap();
    let out: Vec<(String, Vec<u8>)> = entries(path)
        .into_iter()
        .map(|(name, bytes)| {
            let mut v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            match name.as_str() {
                "manifest.json" => {
                    v["format_version"] = json!(FORMAT_VERSION + 1);
                    v["minimum_reader_version"] = json!(MINIMUM_READER_VERSION);
                    v["written_by_plugin"] = json!("pdf-tags");
                }
                "document.json" => {
                    v["watermark"] = json!({"text": "DRAFT"});
                    v["blocks"][0]["glow"] = json!(true);
                }
                n if n == format!("tables/{}.json", table.0) => {
                    v["accessible_name"] = json!("Deposits table");
                    v["columns"][0]["tint"] = json!("#ccddee");
                    v["cells"][0]["comment"] = json!("checked");
                }
                _ => return (name, bytes),
            }
            (name, serde_json::to_vec_pretty(&v).unwrap())
        })
        .chain([("attachments/logo.png".to_string(), vec![137, 80, 78, 71, 1, 2, 3])])
        .collect();
    write_entries(path, &out);
    doc
}

#[test]
fn unknown_fields_and_files_survive_open_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("newer.ldg");
    let original = newer_file(&path);
    let table = *original.tables.keys().next().unwrap();

    let opened = open(&path).unwrap();
    assert!(opened.from_newer && !opened.extras.is_empty());
    assert_eq!(opened.doc, original, "this version reads what it knows");
    assert_eq!(opened.extras.file_names().collect::<Vec<_>>(), ["attachments/logo.png"]);

    // Edit: change the title, move a block, add a row (cells keep their ids).
    let mut doc = opened.doc.clone();
    doc.meta.title = "Edited".into();
    let first = doc.blocks.remove(0);
    doc.blocks.push(first.clone());
    let row = doc.ids.row();
    Command::InsertRow { table, at: 1, row, cells: vec![] }.apply(&mut doc).unwrap();
    save_with_extras(&doc, &path, &opened.extras).unwrap();

    let manifest = json_of(&path, "manifest.json");
    assert_eq!(manifest["format_version"], FORMAT_VERSION + 1, "still says what wrote the extras");
    assert_eq!(manifest["written_by_plugin"], "pdf-tags");
    let d = json_of(&path, "document.json");
    assert_eq!(d["watermark"]["text"], "DRAFT");
    assert_eq!(d["meta"]["title"], "Edited");
    let moved = d["blocks"].as_array().unwrap().last().unwrap();
    assert_eq!(moved["glow"], true, "the field follows its block when it moves");
    assert_eq!(d["blocks"][0].get("glow"), None);
    let t = json_of(&path, &format!("tables/{}.json", table.0));
    assert_eq!(t["accessible_name"], "Deposits table");
    assert_eq!(t["columns"][0]["tint"], "#ccddee");
    assert_eq!(t["cells"][0]["comment"], "checked");
    assert!(entries(&path).iter().any(|(n, b)| n == "attachments/logo.png" && b == &[137, 80, 78, 71, 1, 2, 3]));

    // And it still opens, with the edit, and keeps the extras on the next save.
    let again = open(&path).unwrap();
    assert_eq!(again.doc, doc);
    assert!(again.from_newer);
    save_with_extras(&again.doc, &path, &again.extras).unwrap();
    assert_eq!(json_of(&path, "document.json")["watermark"]["text"], "DRAFT");
}

#[test]
fn a_current_file_has_no_extras_and_saves_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("now.ldg");
    save(&sample::document(), &path).unwrap();
    let opened = open(&path).unwrap();
    assert!(!opened.from_newer && opened.extras.is_empty());
}
