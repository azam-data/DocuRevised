//! Excel import with formulas and formats (P12-S2).

use ledger_app::Session;
use ledger_app::import_book::{Pick, all_sheets, import_xlsx};
use ledger_io::xlsx_import::read_book;
use ledger_model::{CellInput, HAlign, Rgb, Table};
use rust_xlsxwriter::{Format, FormatAlign, Formula, Workbook};

fn book(path: &std::path::Path) {
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold().set_background_color("#DDEBF7").set_align(FormatAlign::Center);
    let money = Format::new().set_num_format("#,##0.00");
    let total = Format::new().set_bold().set_num_format("#,##0.00");

    let rates = wb.add_worksheet().set_name("Rates").unwrap();
    rates.write_string(0, 0, "Rate").unwrap();
    rates.write_number(0, 1, 0.5).unwrap();
    rates.write_formula(1, 1, Formula::new("=[1]Other!A1").set_result("7")).unwrap();

    let s = wb.add_worksheet().set_name("Loan book").unwrap();
    s.set_column_width(0, 30).unwrap();
    s.merge_range(0, 1, 0, 2, "Balance", &bold).unwrap();
    s.write_string_with_format(0, 0, "Branch", &bold).unwrap();
    for (r, (name, v)) in [("North", 100.0), ("South", 250.0)].into_iter().enumerate() {
        let r = r as u32 + 1;
        s.write_string(r, 0, name).unwrap();
        s.write_number_with_format(r, 1, v, &money).unwrap();
        s.write_formula(r, 2, Formula::new(format!("=B{}*Rates!$B$1", r + 1)).set_result(format!("{}", v * 0.5))).unwrap();
    }
    s.write_string_with_format(3, 0, "Total", &bold).unwrap();
    s.write_formula_with_format(3, 1, Formula::new("=SUM(B2:B3)").set_result("350"), &total).unwrap();
    // A saved value Ledger does not agree with, and a formula of another file.
    s.write_formula_with_format(3, 2, Formula::new("=SUM(C2:C3)").set_result("999"), &total).unwrap();
    wb.save(path).unwrap();
}

fn input(t: &Table, r: usize, c: usize) -> CellInput {
    t.cell_at(r, c).map_or(CellInput::Blank, |c| c.input.clone())
}

#[test]
fn formulas_and_looks_come_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    book(&path);
    let mut s = Session::default();
    let report = import_xlsx(&mut s, None, &path);
    let t = s.doc.table_by_name("Loan_book").unwrap();
    assert_eq!(t.header_rows, 1);
    assert_eq!(t.merged_spans(), vec![(0, 1, 2)]);
    assert!(t.style.total_row);
    assert!(t.columns[0].weight.unwrap() > t.columns[1].weight.unwrap());
    assert_eq!(t.cell_at(0, 0).unwrap().fill, Some(Rgb(0xDD, 0xEB, 0xF7)));
    assert_eq!(t.cell_at(1, 1).unwrap().format.as_deref(), Some("#,##0.00"));
    assert_eq!(t.columns[1].align, None::<HAlign>);
    // Formulas refer by id, also to the other sheet.
    assert!(matches!(input(t, 1, 2), CellInput::Formula(f) if f.contains("!$r") && f.contains("[r")));
    assert!(matches!(input(t, 3, 1), CellInput::Formula(_)));
    let calc = s.calc();
    let total = calc.value(t.id, t.rows[3], t.columns[1].id);
    assert!(matches!(total, Some(ledger_calc::Value::Number(n)) if *n == 350.0));
    // The disagreeing and the external formula keep Excel's values, and are reported.
    assert_eq!(input(t, 3, 2), CellInput::Number(999.0));
    assert_eq!(input(s.doc.table_by_name("Rates").unwrap(), 1, 1), CellInput::Number(7.0));
    assert!(report.iter().any(|l| l.contains("different result") && l.contains("C4")), "{report:?}");
    assert!(report.iter().any(|l| l.contains("another workbook") && l.contains("B2")), "{report:?}");
    // One undo step.
    assert!(s.undo());
    assert!(s.doc.tables.is_empty());
}

#[test]
fn a_row_range_moves_references_or_keeps_values() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    book(&path);
    let book = read_book(&path).unwrap();
    let mut picks: Vec<Pick> = all_sheets(&book);
    picks.retain(|p| p.sheet == 1);
    picks[0].from = 2;
    let mut s = Session::default();
    let (n, report) = s.import_book(None, &book, &picks);
    assert_eq!(n, 1);
    let t = s.doc.table_by_name("Loan_book").unwrap();
    // The total moved up a row and still adds the rows above it.
    assert!(matches!(input(t, 2, 1), CellInput::Formula(_)));
    // Rates was not picked, so its users keep their values.
    assert_eq!(input(t, 0, 2), CellInput::Number(50.0));
    assert!(report.iter().any(|l| l.contains("not imported")), "{report:?}");
}

#[test]
fn what_ledger_exports_comes_back_with_the_same_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.xlsx");
    let sample = Session::with_document(ledger_model::sample::document());
    ledger_app::export::export_xlsx(&sample, &path).unwrap();
    let mut s = Session::default();
    let report = import_xlsx(&mut s, None, &path);
    assert_eq!(s.doc.tables.len(), sample.doc.tables.len());
    let formulas = |s: &Session| {
        s.doc.tables.values().flat_map(|t| t.cells.values()).filter(|c| matches!(c.input, CellInput::Formula(_))).count()
    };
    assert_eq!(formulas(&s), formulas(&sample), "{report:?}");
}
