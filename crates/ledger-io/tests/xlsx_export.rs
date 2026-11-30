use std::io::Read;

use ledger_calc::Calc;
use ledger_io::xlsx_export::export_xlsx;
use ledger_io::xlsx_import::read_xlsx;
use ledger_model::*;

fn zip_text(path: &std::path::Path, name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn names(path: &std::path::Path) -> Vec<String> {
    let z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    z.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).collect()
}

#[test]
fn sample_exports_sheets_formulas_and_charts() {
    let doc = sample::document();
    let mut calc = Calc::new(&doc);
    calc.sync(&doc);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.xlsx");
    let n = export_xlsx(&doc, &calc, &path).unwrap();
    assert_eq!(n, doc.tables.len());
    assert!(!path.with_extension("xlsx.tmp").exists());

    // One sheet per table, same names, cells re-readable.
    let sheets = read_xlsx(&path).unwrap();
    assert_eq!(sheets.len(), doc.tables.len());
    for t in doc.tables.values() {
        assert!(sheets.iter().any(|s| s.name == t.name), "sheet {}", t.name);
    }
    // Formulas are real formulas in A1 form, never id references.
    let has_formula = doc.tables.values().any(|t| t.cells.values().any(|c| matches!(c.input, CellInput::Formula(_))));
    let all = (1..=doc.tables.len()).map(|i| zip_text(&path, &format!("xl/worksheets/sheet{i}.xml"))).collect::<String>();
    if has_formula {
        assert!(all.contains("<f>"));
    }
    assert!(!all.contains("[t") && !all.contains("!r"), "id references leaked");
    // Native charts, one per chart spec.
    let charts = names(&path).iter().filter(|n| n.starts_with("xl/charts/chart")).count();
    assert_eq!(charts, doc.charts.len());
    assert!(!doc.charts.is_empty());
}

#[test]
fn no_tables_is_an_error() {
    let doc = Document::new("empty");
    let calc = Calc::new(&doc);
    let dir = tempfile::tempdir().unwrap();
    assert!(export_xlsx(&doc, &calc, &dir.path().join("x.xlsx")).is_err());
}
