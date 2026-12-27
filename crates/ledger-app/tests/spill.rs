//! P11-S4: a list that fills cells looks the same on the page, in charts, Word,
//! Excel and copied text. Made-up figures.
use std::io::Read;

use ledger_app::Session;
use ledger_app::session::RollOptions;
use ledger_calc::show::cell_shown;
use ledger_model::{
    Cell, CellInput, ChartId, ChartKind, ChartRange, ChartSpec, Column, Command, Document, Table, TableKind, TableStyle,
};

/// "Book": a header, amounts 30, 10, 20 in A, and in B their sorted list with one decimal, from B2.
fn session() -> Session {
    let mut doc = Document::new("Spill");
    let id = doc.ids.table();
    let rows: Vec<_> = (0..5).map(|_| doc.ids.row()).collect();
    let columns: Vec<Column> = (0..3).map(|_| Column::new(doc.ids.col())).collect();
    let mut t = Table {
        id,
        name: "Book".into(),
        kind: TableKind::Computational,
        rows,
        columns,
        header_rows: 1,
        style: TableStyle::default(),
        merges: vec![],
        cells: Default::default(),
    };
    let mut put = |r: usize, c: usize, input, format: Option<&str>| {
        let cell = Cell { format: format.map(String::from), ..Cell::new(input) };
        t.cells.insert((t.rows[r], t.columns[c].id), cell);
    };
    put(0, 0, CellInput::Text("Amount".into()), None);
    put(0, 1, CellInput::Text("Sorted".into()), None);
    for (r, n) in [30.0, 10.0, 20.0].into_iter().enumerate() {
        put(r + 1, 0, CellInput::Number(n), None);
    }
    put(1, 1, CellInput::Formula("=SORT(A2:A4)".into()), Some("0.0"));
    put(1, 2, CellInput::Formula("=SUM(B2#)".into()), None);
    let block = doc.ids.block();
    Command::AddTable { index: 0, block, table: t }.apply(&mut doc).unwrap();
    ledger_model::formula::convert_document_a1(&mut doc);
    Session::with_document(doc)
}

fn table(s: &Session) -> Table {
    s.doc.tables.values().next().unwrap().clone()
}

fn column_b(s: &Session) -> Vec<String> {
    let t = table(s);
    t.rows[1..].iter().map(|&r| cell_shown(s.calc(), &t, r, t.columns[1].id)).collect()
}

#[test]
fn the_page_the_chart_and_plain_text_show_the_whole_list() {
    let s = session();
    let t = table(&s);
    assert_eq!(column_b(&s), ["10.0", "20.0", "30.0", ""]);
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(src.contains(r#"("20.0", "r")"#), "right-aligned with the formula cell's format");
    assert!(ledger_layout::plain_text(&s.doc, s.calc()).contains("30.0"));
    let range = ChartRange { table: t.id, top: t.rows[0], bottom: t.rows[3], left: t.columns[0].id, right: t.columns[1].id };
    let spec = ChartSpec::new(ChartId(9), "Sorted", ChartKind::Column, range);
    let data = ledger_chart::chart_data(&s.doc, s.calc(), &spec).unwrap();
    assert_eq!(data.series[0].values, [Some(10.0), Some(20.0), Some(30.0)]);
}

#[test]
fn the_pointer_note_names_the_formula_cell_and_undo_brings_the_list_back() {
    let mut s = session();
    let t = table(&s);
    let (row, col) = (t.rows[2], t.columns[1].id);
    assert_eq!(s.cell_note(t.id, row, col).as_deref(), Some("Filled by the formula in B2"));
    s.apply(Command::SetCell { table: t.id, row, col, cell: Some(Cell::new(CellInput::Number(5.0))) }).unwrap();
    assert_eq!(column_b(&s), ["#SPILL!", "5", "", ""]);
    assert!(s.cell_note(t.id, t.rows[1], col).unwrap().contains("B3 is in use"));
    s.undo();
    assert_eq!(column_b(&s), ["10.0", "20.0", "30.0", ""]);
}

fn part(path: &std::path::Path, name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut out = String::new();
    z.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

#[test]
fn excel_gets_a_formula_that_spills_and_word_gets_the_values() {
    let s = session();
    let dir = tempfile::tempdir().unwrap();
    let xlsx = dir.path().join("out.xlsx");
    ledger_app::export::export_xlsx(&s, &xlsx).unwrap();
    let sheet = part(&xlsx, "xl/worksheets/sheet1.xml");
    let sort = r#"<f t="array" ref="B2:B4">_xlfn._xlws.SORT(A2:A4)</f><v>10</v>"#;
    assert!(sheet.contains(sort) && sheet.contains(r#" cm="1""#), "{sheet}");
    assert!(sheet.contains("SUM(_xlfn.ANCHORARRAY(B2))</f><v>60</v>"), "{sheet}");
    assert!(sheet.contains(r#"<c r="B4" s="#) && sheet.contains("<v>30</v>"), "{sheet}");
    let docx = dir.path().join("out.docx");
    ledger_app::export::export_docx(&s, &docx).unwrap();
    assert!(part(&docx, "word/document.xml").contains("20.0"));
}

#[test]
fn last_months_column_keeps_the_list_as_values() {
    let mut s = session();
    let t = table(&s);
    s.toggle_roll_clear(t.id, &t.rows[1..4], &[t.columns[1].id]);
    let opts = RollOptions { report_date: "2026-12-31".into(), keep_previous: true };
    assert!(s.roll_forward(&opts));
    let n = s.doc.tables.values().next().unwrap();
    let before: Vec<_> = (1..4).map(|r| n.cell_at(r, 2).map(|c| c.input.clone())).collect();
    assert_eq!(before, [10.0, 20.0, 30.0].map(|x| Some(CellInput::Number(x))));
}
