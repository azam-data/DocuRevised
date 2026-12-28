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

/// Excel refuses the whole workbook ("We found a problem with some content") over a
/// formula it cannot read, so only formulas Excel can parse are written as formulas.
#[test]
fn formulas_excel_cannot_read_go_out_as_text() {
    let mut doc = sample::document();
    let t = doc.tables.values().find(|t| t.name == "Rates").unwrap().clone();
    let col = t.columns[1].id;
    let add = |doc: &mut Document, f: &str| {
        let row = doc.ids.row();
        let t = doc.tables.get_mut(&t.id).unwrap();
        t.rows.push(row);
        t.cells.insert((row, col), Cell::new(CellInput::Formula(f.into())));
    };
    for f in ["=B2+", "=1,21,654*2", "=B2)", "=sum(B2:B3)", "=sum(C2:C3", "=\"1e5\"", "=\"TRUE\"", "=1/0", "=Maturity!B3*2"] {
        add(&mut doc, f);
    }
    formula::convert_document_a1(&mut doc);
    let mut calc = Calc::new(&doc);
    calc.sync(&doc);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.xlsx");
    export_xlsx(&doc, &calc, &path).unwrap();
    let sheet = zip_text(&path, "xl/worksheets/sheet2.xml");
    let strings = zip_text(&path, "xl/sharedStrings.xml");
    assert!(!sheet.contains("<f>B2+</f>"), "unfinished formula written: {sheet}");
    assert!(strings.contains("=B2+"), "unfinished formula kept as text");
    // IronCalc reads only the first expression of these; Excel reads none of them.
    assert!(strings.contains("=1,21,654*2") && strings.contains("=B2)"));
    assert!(!sheet.contains("<f>1,21,654*2</f>") && !sheet.contains("<f>B2)</f>"));
    assert!(sheet.contains("<f>SUM(B2:B3)</f>"));
    // A missing `)` at the end is added, as Excel does when the formula is typed.
    assert!(sheet.contains("<f>SUM(C2:C3)</f>") && !sheet.contains("<f>SUM(C2:C3</f>"));
    // Text results that look like numbers or booleans are not cached with the wrong type.
    assert!(!sheet.contains("<v>1e5</v>") && !sheet.contains("t=\"b\""));
    assert!(sheet.contains("t=\"e\"><f>1/0</f><v>#DIV/0!</v>"));
    assert!(sheet.contains("<f>Maturity!B3*2</f>"));
    assert!(!sheet.contains("<f></f>") && !sheet.contains("<f> </f>"));
}

/// P14-S2: names, limit lines, column widths, lakh codes and display units.
#[test]
fn names_limits_widths_and_units_go_to_excel() {
    use ledger_model::*;
    let mut doc = sample::document();
    doc.meta.display_unit = Some(DisplayUnit::Million);
    let id = *doc.tables.keys().next().unwrap();
    let t = doc.tables.get_mut(&id).unwrap();
    for (i, c) in t.columns.iter_mut().enumerate() {
        c.weight = Some(if i == 0 { 3 } else { 1 });
    }
    let range = format!("[t{}!r{}c{}:r{}c{}]", id.0, t.rows[1].0, t.columns[1].id.0, t.rows[2].0, t.columns[1].id.0);
    doc.names.insert("Balances".into(), range);
    let chart = doc.charts.values_mut().next().unwrap();
    chart.limit = Some(LimitLine { value: 100.0, label: "Minimum".into() });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.xlsx");
    export_xlsx(&doc, &ledger_calc::Calc::new(&doc), &path).unwrap();
    let book = zip_text(&path, "xl/workbook.xml");
    assert!(book.contains("name=\"Balances\"") && book.contains("!$B$2:$B$3"), "{book}");
    assert!(zip_text(&path, "xl/styles.xml").contains(",,"), "no million scaling");
    assert!(zip_text(&path, "xl/sharedStrings.xml").contains("Minimum"));
    assert!(zip_text(&path, "xl/worksheets/sheet1.xml").contains("<col "));
    assert!(names(&path).iter().filter(|n| n.starts_with("xl/charts/chart")).count() >= 1);
}
