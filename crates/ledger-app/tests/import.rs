//! P6-S1: paste from Excel (TSV) and import of .xlsx sheets.

use std::io::Write;

use ledger_app::import::{parse_tsv, table_name_from_sheet};
use ledger_app::import_book::import_xlsx;
use ledger_app::{NewTable, Session};
use ledger_model::{CellInput, Table, TableId, TableKind};

fn with_table(kind: TableKind, rows: usize, cols: usize) -> (Session, TableId) {
    let mut s = Session::default();
    let spec = NewTable { name: "Loans".into(), kind, rows, cols, header_rows: 0 };
    let block = s.insert_table(None, &spec).unwrap();
    let id = s.table_of_block(block).unwrap();
    (s, id)
}

fn input(t: &Table, r: usize, c: usize) -> CellInput {
    t.cell(t.rows[r], t.columns[c].id).map(|c| c.input.clone()).unwrap_or(CellInput::Blank)
}

#[test]
fn tsv_parsing() {
    assert_eq!(parse_tsv("a\tb\r\nc\t\td\r\n"), vec![vec!["a", "b"], vec!["c", "", "d"]]);
    assert_eq!(parse_tsv("\"x\ty\"\t\"say \"\"hi\"\"\nnow\"\n"), vec![vec!["x\ty", "say \"hi\"\nnow"]]);
    assert!(parse_tsv("").is_empty());
}

#[test]
fn paste_keeps_numbers_as_numbers_and_grows_the_table() {
    let (mut s, id) = with_table(TableKind::Computational, 2, 2);
    assert!(s.paste_tsv(id, 1, 1, "Bank\t1,234.50\nTotal\t=B2+1\nx\t2026-11-30\n"));
    let t = &s.doc.tables[&id];
    assert_eq!((t.rows.len(), t.columns.len()), (4, 3));
    assert_eq!(input(t, 1, 1), CellInput::Text("Bank".into()));
    assert_eq!(input(t, 1, 2), CellInput::Number(1234.5));
    assert!(matches!(input(t, 2, 2), CellInput::Formula(_)));
    assert!(matches!(input(t, 3, 2), CellInput::Date(_)));
    // One undo step puts the table back.
    assert!(s.undo());
    let t = &s.doc.tables[&id];
    assert_eq!((t.rows.len(), t.columns.len()), (2, 2));
    assert!(t.cells.is_empty());
}

#[test]
fn paste_into_a_presentation_table_stays_text() {
    let (mut s, id) = with_table(TableKind::Presentation, 1, 2);
    s.paste_tsv(id, 0, 0, "12\t=1+1");
    let t = &s.doc.tables[&id];
    assert_eq!(input(t, 0, 0), CellInput::Text("12".into()));
    assert_eq!(input(t, 0, 1), CellInput::Text("=1+1".into()));
}

/// A tiny workbook: two sheets, strings written inline.
fn write_xlsx(path: &std::path::Path) {
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let o = zip::write::SimpleFileOptions::default();
    let mut put = |name: &str, body: &str| {
        z.start_file(name, o).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    };
    put(
        "[Content_Types].xml",
        r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
    );
    put(
        "_rels/.rels",
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
    );
    put(
        "xl/workbook.xml",
        r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Loans 2026" sheetId="1" r:id="rId1"/><sheet name="Loans" sheetId="2" r:id="rId2"/></sheets></workbook>"#,
    );
    put(
        "xl/_rels/workbook.xml.rels",
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#,
    );
    put(
        "xl/worksheets/sheet1.xml",
        r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Name</t></is></c><c r="B1" t="inlineStr"><is><t>Amount</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>North</t></is></c><c r="B2"><v>1250.75</v></c></row></sheetData></worksheet>"#,
    );
    put(
        "xl/worksheets/sheet2.xml",
        r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><v>7</v></c></row></sheetData></worksheet>"#,
    );
    z.finish().unwrap();
}

#[test]
fn xlsx_sheets_become_tables_with_unique_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_xlsx(&path);
    let (mut s, _) = with_table(TableKind::Computational, 1, 1); // already holds "Loans"
    import_xlsx(&mut s, None, &path);
    let a = s.doc.table_by_name("Loans_2026").expect("first sheet");
    assert_eq!((a.rows.len(), a.columns.len(), a.header_rows), (2, 2, 1));
    assert_eq!(input(a, 1, 1), CellInput::Number(1250.75));
    assert_eq!(input(a, 1, 0), CellInput::Text("North".into()));
    let b = s.doc.table_by_name("Loans_2").expect("second sheet renamed");
    assert_eq!(input(b, 0, 0), CellInput::Number(7.0));
    // Both tables arrive in one undo step.
    let n = s.doc.tables.len();
    assert!(s.undo());
    assert_eq!(s.doc.tables.len(), n - 2);
}

#[test]
fn bad_workbook_gives_an_error_notice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.xlsx");
    std::fs::write(&path, b"not a workbook").unwrap();
    let mut s = Session::default();
    import_xlsx(&mut s, None, &path);
    assert!(matches!(s.notice, Some(ledger_app::session::Notice::Error(_))));
}

#[test]
fn sheet_names_become_valid_table_names() {
    assert_eq!(table_name_from_sheet("Q1 Report"), "Q1_Report");
    assert_eq!(table_name_from_sheet("2026"), "S2026");
    assert_eq!(table_name_from_sheet("ঢাকা"), "S____");
}

#[test]
fn export_xlsx_round_trips_through_import() {
    use ledger_app::{Session, export};
    let session = Session::with_document(ledger_model::sample::document());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    let n = export::export_xlsx(&session, &path).unwrap();
    assert_eq!(n, session.doc.tables.len());
    assert_eq!(ledger_io::xlsx_import::read_xlsx(&path).unwrap().len(), n);
}
