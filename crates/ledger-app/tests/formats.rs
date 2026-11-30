//! P2-S2: number formats on columns and cells, blank vs zero, the picker.

use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::number_format::{FormatScope, display, effective_format};
use ledger_app::{FilePicker, LedgerApp, NewTable, Session};
use ledger_model::{BlockKind, CellInput, Table, TableId, TableKind};

fn with_table() -> (Session, TableId) {
    let mut s = Session::default();
    let spec = NewTable { name: "Loans".into(), kind: TableKind::Computational, rows: 3, cols: 2, header_rows: 0 };
    let block = s.insert_table(None, &spec).unwrap();
    let id = s.table_of_block(block).unwrap();
    (s, id)
}

fn t(s: &Session, id: TableId) -> &Table {
    &s.doc.tables[&id]
}

fn shown(s: &Session, id: TableId, r: usize, c: usize) -> String {
    let t = t(s, id);
    let (row, col) = (t.rows[r], t.columns[c].id);
    let input = t.cell(row, col).map(|c| c.input.clone()).unwrap_or(CellInput::Blank);
    display(&input, effective_format(t, row, col).as_deref())
}

fn put(s: &mut Session, id: TableId, r: usize, c: usize, text: &str) {
    let (row, col) = (t(s, id).rows[r], t(s, id).columns[c].id);
    s.set_cell_text(id, row, col, text);
}

const DASH: &str = "#,##0.00_);(#,##0.00);\"-\"_)";

#[test]
fn column_format_applies_and_a_cell_override_wins() {
    let (mut s, id) = with_table();
    put(&mut s, id, 0, 0, "1234567.891");
    put(&mut s, id, 1, 0, "-5");
    assert_eq!(shown(&s, id, 0, 0), "1234567.891", "General until a format is set");
    let (rows, cols) = (t(&s, id).rows.clone(), vec![t(&s, id).columns[0].id]);
    assert!(s.set_number_format(id, &rows, &cols, FormatScope::Columns, Some("#,##,##0.00")));
    assert_eq!(shown(&s, id, 0, 0), "12,34,567.89");
    assert_eq!(shown(&s, id, 1, 0), "-5.00");
    assert!(s.set_number_format(id, &rows[..1], &cols, FormatScope::Cells, Some("0.0%")));
    assert_eq!(shown(&s, id, 0, 0), "123456789.1%");
    assert_eq!(shown(&s, id, 1, 0), "-5.00", "other cells keep the column format");
    // Typing into a formatted cell keeps its override.
    put(&mut s, id, 0, 0, "0.5");
    assert_eq!(shown(&s, id, 0, 0), "50.0%");
}

#[test]
fn blank_is_empty_and_zero_is_a_dash_under_the_dash_format() {
    let (mut s, id) = with_table();
    let (rows, cols) = (t(&s, id).rows.clone(), vec![t(&s, id).columns[0].id]);
    s.set_number_format(id, &rows, &cols, FormatScope::Columns, Some(DASH));
    put(&mut s, id, 0, 0, "0");
    put(&mut s, id, 1, 0, "12.5");
    assert_eq!(shown(&s, id, 0, 0), "- ", "zero");
    assert_eq!(shown(&s, id, 1, 0), "12.50 ");
    assert_eq!(shown(&s, id, 2, 0), "", "blank is empty, not zero");
    put(&mut s, id, 1, 0, "");
    assert_eq!(shown(&s, id, 1, 0), "", "a cleared cell is blank too");
}

#[test]
fn format_changes_are_one_undo_step_and_bad_codes_are_refused() {
    let (mut s, id) = with_table();
    let rows = t(&s, id).rows.clone();
    let cols: Vec<_> = t(&s, id).columns.iter().map(|c| c.id).collect();
    assert!(!s.set_number_format(id, &rows, &cols, FormatScope::Columns, Some("hello")), "bad code refused");
    assert!(s.set_number_format(id, &rows, &cols, FormatScope::Columns, Some("0.00")));
    assert!(t(&s, id).columns.iter().all(|c| c.format.as_deref() == Some("0.00")));
    assert!(!s.set_number_format(id, &rows, &cols, FormatScope::Columns, Some("0.00")), "no change, no step");
    s.undo();
    assert!(t(&s, id).columns.iter().all(|c| c.format.is_none()), "both columns undone together");
    s.redo();
    assert!(s.set_number_format(id, &rows, &cols, FormatScope::Columns, None));
    assert!(t(&s, id).columns.iter().all(|c| c.format.is_none()), "empty code clears");
}

#[test]
fn a_blank_cell_can_hold_a_format_and_dates_use_date_codes() {
    let (mut s, id) = with_table();
    let (rows, cols) = (t(&s, id).rows.clone(), vec![t(&s, id).columns[1].id]);
    s.set_number_format(id, &rows[..1], &cols, FormatScope::Cells, Some("0.00"));
    assert_eq!(shown(&s, id, 0, 1), "");
    put(&mut s, id, 0, 1, "3");
    assert_eq!(shown(&s, id, 0, 1), "3.00");
    put(&mut s, id, 1, 1, "2026-01-31");
    assert_eq!(shown(&s, id, 1, 1), "31-Jan-2026");
    s.set_number_format(id, &rows[1..2], &cols, FormatScope::Cells, Some("yyyy-mm-dd"));
    assert_eq!(shown(&s, id, 1, 1), "2026-01-31");
}

// ---- Window -----------------------------------------------------------

struct NoFiles;

impl FilePicker for NoFiles {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn menu(h: &mut Harness<'_, LedgerApp>, top: &str, item: &str) {
    h.get_by_label(top).click();
    h.run();
    h.get_by_label(item).click();
    h.run();
}

#[test]
fn format_picker_sets_the_column_format_and_undo_reverts_it() {
    let (mut s, id) = with_table();
    put(&mut s, id, 0, 0, "1234567");
    let app = LedgerApp::new(s, Box::new(NoFiles));
    let mut h = Harness::builder().with_size([1000.0, 800.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    // Select the first cell (click it), then open the picker from the Table menu.
    h.get_by_label("Cell A1").click();
    h.run();
    menu(&mut h, "Table", "Number format…");
    assert!(h.query_by_label("Number format").is_some(), "dialog open");
    h.get_by_label("Format code").click();
    h.run();
    h.event(Event::Text("#,##,##0.00".into()));
    h.run();
    h.get_by_label("OK").click();
    h.run();
    h.run();
    fn tbl(h: &Harness<'_, LedgerApp>) -> Table {
        let doc = &h.state().session.doc;
        doc.blocks
            .iter()
            .find_map(|b| match b.kind {
                BlockKind::Table { table } => doc.tables.get(&table).cloned(),
                _ => None,
            })
            .unwrap()
    }
    assert_eq!(tbl(&h).columns[0].format.as_deref(), Some("#,##,##0.00"));
    assert_eq!(tbl(&h).columns[1].format, None, "only the selected column");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(tbl(&h).columns[0].format, None, "undo");
}
