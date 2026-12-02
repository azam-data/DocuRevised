//! P9-S7: roll forward to the next month. Made-up figures only.
use std::collections::BTreeMap;

use ledger_app::Session;
use ledger_app::session::{PREVIOUS, RollOptions};
use ledger_calc::show::field_text;
use ledger_model::{
    Block, BlockKind, Cell, CellInput, ChartKind, ChartRange, ChartSpec, Column, Document, Paragraph, Run, Table, TableKind,
    TableStyle, TextStyle,
};

/// A table "Deposits" (header, two inputs, a total), a sentence quoting the
/// total, a chart of the inputs and a cell with TODAY().
fn session() -> Session {
    let mut doc = Document::new("Monthly report");
    doc.meta.report_date = Some("2026-11-30".into());
    let id = doc.ids.table();
    let rows: Vec<_> = (0..5).map(|_| doc.ids.row()).collect();
    let columns: Vec<Column> = (0..2).map(|_| Column::new(doc.ids.col())).collect();
    let (a, b) = (columns[0].id, columns[1].id);
    let mut cells = BTreeMap::new();
    let mut put = |r: usize, c, input, roll_clear| {
        cells.insert((rows[r], c), Cell { roll_clear, ..Cell::new(input) });
    };
    put(0, a, CellInput::Text("Branch".into()), false);
    put(0, b, CellInput::Text("Amount".into()), false);
    put(1, a, CellInput::Text("North".into()), false);
    put(1, b, CellInput::Number(120.0), true);
    put(2, a, CellInput::Text("South".into()), false);
    put(2, b, CellInput::Number(80.0), true);
    put(3, a, CellInput::Text("Total".into()), false);
    put(3, b, CellInput::Formula(format!("=SUM([t{0}!r{1}c{3}:r{2}c{3}])", id.0, rows[1].0, rows[2].0, b.0)), false);
    put(4, a, CellInput::Text("Year".into()), false);
    put(4, b, CellInput::Formula("=YEAR(TODAY())+MONTH(TODAY())/100".into()), false);
    let t = Table {
        id,
        name: "Deposits".into(),
        kind: TableKind::Computational,
        rows: rows.clone(),
        columns,
        header_rows: 1,
        style: TableStyle::default(),
        merges: vec![],
        cells,
    };
    doc.tables.insert(id, t);
    let chart = doc.ids.chart();
    let range = ChartRange { table: id, top: rows[0], bottom: rows[2], left: a, right: b };
    doc.charts.insert(chart, ChartSpec::new(chart, "Deposits", ChartKind::Column, range));
    let para = Paragraph {
        runs: vec![
            Run::Text { text: "Deposits stand at ".into(), style: TextStyle::default() },
            Run::Field { table: id, row: rows[3], col: b },
        ],
        ..Paragraph::plain("")
    };
    for kind in [BlockKind::Table { table: id }, BlockKind::Paragraph { para }, BlockKind::Chart { chart }] {
        let bid = doc.ids.block();
        doc.blocks.push(Block { id: bid, kind });
    }
    Session::with_document(doc)
}

fn amount(s: &Session, r: usize) -> String {
    let t = s.doc.tables.values().next().unwrap();
    let (row, col) = (t.rows[r], t.columns[1].id);
    field_text(&s.doc, s.calc(), t.id, row, col)
}

#[test]
fn today_reads_the_report_date() {
    let s = session();
    assert_eq!(amount(&s, 4), "2026.11");
}

#[test]
fn roll_forward_clears_inputs_and_everything_follows_when_they_are_filled() {
    let mut s = session();
    assert_eq!(amount(&s, 3), "200");
    let last = s.doc.clone();
    assert!(s.roll_forward(&RollOptions { report_date: "2026-12-31".into(), keep_previous: false }));
    assert!(s.path().is_none() && !s.can_undo(), "a new, unsaved document");
    assert_eq!(s.doc.meta.report_date.as_deref(), Some("2026-12-31"));
    assert_eq!(amount(&s, 4), "2026.12", "TODAY() moved with the report date");
    assert_eq!(amount(&s, 3), "0");
    let t = s.doc.tables.values().next().unwrap().clone();
    assert!(t.cell(t.rows[1], t.columns[1].id).is_some_and(|c| c.roll_clear && c.input == CellInput::Blank));
    assert!(matches!(t.cell(t.rows[3], t.columns[1].id).unwrap().input, CellInput::Formula(_)), "formulas stay");

    let issues = s.roll_issues();
    assert_eq!(issues.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["Deposits B2: input is blank", "Deposits B3: input is blank"]);
    assert_eq!(issues[0].block, Some(s.doc.blocks[0].id));

    let col = t.columns[1].id;
    assert!(s.set_cell_text(t.id, t.rows[1], col, "150"));
    assert!(s.set_cell_text(t.id, t.rows[2], col, "90"));
    assert!(s.doc.tables[&t.id].cell(t.rows[1], col).unwrap().roll_clear, "typing keeps the mark");
    assert!(s.roll_issues().is_empty());
    assert_eq!(amount(&s, 3), "240");
    let para = &s.doc.blocks[1];
    let BlockKind::Paragraph { para: p } = &para.kind else { panic!() };
    let Run::Field { table, row, col } = p.runs[1] else { panic!() };
    assert_eq!(field_text(&s.doc, s.calc(), table, row, col), "240", "the sentence's field");
    let spec = s.doc.charts.values().next().unwrap();
    let data = ledger_chart::chart_data(&s.doc, s.calc(), spec).unwrap();
    assert_eq!(data.series[0].values, [Some(150.0), Some(90.0)], "the chart");

    let changes = s.compare_with(&last);
    let places: Vec<_> = changes.iter().map(|c| (c.place.as_str(), c.before.as_str(), c.after.as_str())).collect();
    assert!(places.contains(&("Deposits B2", "120", "150")), "{places:?}");
    assert!(places.contains(&("Deposits B4", "200", "240")), "{places:?}");
    assert!(!places.iter().any(|p| p.0.starts_with("Paragraph")), "no text changed: {places:?}");
}

#[test]
fn previous_column_keeps_last_months_values() {
    let mut s = session();
    assert!(s.roll_forward(&RollOptions { report_date: "2026-12-31".into(), keep_previous: true }));
    let t = s.doc.tables.values().next().unwrap();
    assert_eq!(t.columns.len(), 3);
    let prev = t.columns[2].id;
    let input = |r: usize| t.cell(t.rows[r], prev).map(|c| c.input.clone());
    assert_eq!(input(0), Some(CellInput::Text(PREVIOUS.into())));
    assert_eq!(input(1), Some(CellInput::Number(120.0)));
    assert_eq!(input(3), Some(CellInput::Number(200.0)), "a formula's value, as a number");
    assert!(t.rows.iter().all(|&r| !t.cell(r, prev).is_some_and(|c| c.roll_clear)));
}

#[test]
fn marking_cells_toggles_in_one_step() {
    let mut s = session();
    let t = s.doc.tables.values().next().unwrap().clone();
    let (rows, cols) = (vec![t.rows[1], t.rows[4]], vec![t.columns[1].id]);
    assert!(s.toggle_roll_clear(t.id, &rows, &cols));
    let marked = |s: &Session, r| s.doc.tables[&t.id].cell(r, t.columns[1].id).is_some_and(|c| c.roll_clear);
    assert!(marked(&s, t.rows[4]));
    assert!(s.toggle_roll_clear(t.id, &rows, &cols));
    assert!(!marked(&s, t.rows[1]) && !marked(&s, t.rows[4]), "all marked, so unmarked");
    s.undo();
    assert!(marked(&s, t.rows[1]) && marked(&s, t.rows[4]));
    assert!(!s.roll_forward(&RollOptions { report_date: "December".into(), keep_previous: false }));
}

#[test]
fn the_mark_survives_save_and_open() {
    let s = session();
    let dir = std::env::temp_dir().join(format!("ledger-roll-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("m.ldg");
    ledger_io::save(&s.doc, &path).unwrap();
    let back = ledger_io::open(&path).unwrap().doc;
    let t = back.tables.values().next().unwrap();
    assert!(t.cell(t.rows[1], t.columns[1].id).unwrap().roll_clear);
    assert!(!t.cell(t.rows[3], t.columns[1].id).unwrap().roll_clear);
    let _ = std::fs::remove_dir_all(dir);
}
