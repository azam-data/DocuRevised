//! A small document with every block type, used in tests and demos. Dummy data.

use crate::{
    Block, BlockKind, Borders, Cell, CellInput, ChartKind, ChartRange, ChartSpec, Column, Command, Document, History, Merge, Paragraph,
    Run, Shading, Table, TableKind, TableStyle, TextStyle,
};

/// Builds the sample through commands, so it also exercises them.
pub fn document() -> Document {
    let mut doc = Document::new("Monthly liquidity report (sample)");
    let mut h = History::default();
    let heading = doc.ids.block();
    h.apply(
        &mut doc,
        Command::InsertBlock {
            index: 0,
            block: Block {
                id: heading,
                kind: BlockKind::Heading { level: 1, para: Paragraph::plain("Deposits") },
            },
        },
    )
    .unwrap();

    let table = deposits(&mut doc);
    let (tid, rows, cols) = (table.id, table.rows.clone(), table.columns.clone());
    let block = doc.ids.block();
    h.apply(&mut doc, Command::AddTable { index: 1, block, table }).unwrap();

    let para = doc.ids.block();
    let text = Paragraph {
        runs: vec![
            Run::Text { text: "Total deposits stand at ".into(), style: TextStyle::default() },
            Run::Field { table: tid, row: rows[3], col: cols[1].id },
            Run::Text {
                text: " taka.".into(),
                style: TextStyle { bold: true, ..TextStyle::default() },
            },
        ],
        ..Paragraph::default()
    };
    h.apply(
        &mut doc,
        Command::InsertBlock {
            index: 2,
            block: Block { id: para, kind: BlockKind::Paragraph { para: text } },
        },
    )
    .unwrap();

    let chart = doc.ids.chart();
    let range = ChartRange { table: tid, top: rows[1], bottom: rows[2], left: cols[0].id, right: cols[1].id };
    let spec = ChartSpec { data_labels: true, ..ChartSpec::new(chart, "Deposits by branch", ChartKind::Column, range) };
    h.apply(&mut doc, Command::SetChart { id: chart, chart: Some(Box::new(spec)) }).unwrap();
    let chart_block = doc.ids.block();
    h.apply(
        &mut doc,
        Command::InsertBlock {
            index: 3,
            block: Block { id: chart_block, kind: BlockKind::Chart { chart } },
        },
    )
    .unwrap();
    let br = doc.ids.block();
    h.apply(&mut doc, Command::InsertBlock { index: 4, block: Block { id: br, kind: BlockKind::PageBreak } })
        .unwrap();

    // A 6-column and a 9-column table on one page, both fitted to the width.
    let heading = doc.ids.block();
    let kind = BlockKind::Heading { level: 2, para: Paragraph::plain("Rates and maturity") };
    h.apply(&mut doc, Command::InsertBlock { index: 3, block: Block { id: heading, kind } }).unwrap();
    for (index, table) in [(4, rates(&mut doc)), (5, maturity(&mut doc))] {
        let block = doc.ids.block();
        h.apply(&mut doc, Command::AddTable { index, block, table }).unwrap();
    }
    // The formulas above are written as A1 text; cells store them by id.
    crate::formula::convert_document_a1(&mut doc);
    doc
}

/// A computational table from rows of cells, with column formats.
fn grid(doc: &mut Document, name: &str, header_rows: u32, formats: &[Option<&str>], data: Vec<Vec<CellInput>>) -> Table {
    let rows: Vec<_> = data.iter().map(|_| doc.ids.row()).collect();
    let columns: Vec<Column> = formats
        .iter()
        .map(|f| Column { format: f.map(String::from), ..Column::new(doc.ids.col()) })
        .collect();
    let mut t = Table {
        id: doc.ids.table(),
        name: name.into(),
        kind: TableKind::Computational,
        rows: rows.clone(),
        columns: columns.clone(),
        header_rows,
        style: TableStyle::default(),
        merges: vec![],
        cells: Default::default(),
    };
    for (r, row) in data.into_iter().enumerate() {
        for (c, input) in row.into_iter().enumerate() {
            if input != CellInput::Blank {
                t.cells.insert((rows[r], columns[c].id), Cell::new(input));
            }
        }
    }
    t
}

fn text(s: &str) -> CellInput {
    if s.is_empty() { CellInput::Blank } else { CellInput::Text(s.into()) }
}

fn rates(doc: &mut Document) -> Table {
    use CellInput::{Formula as F, Number as N};
    let pct = Some("0.00%");
    let change = Some("0.00%;(0.00%);\"-\"");
    let data = vec![
        ["Product", "Balance", "Share", "Rate", "Last month", "Change"].map(text).to_vec(),
        vec![text("Savings"), N(452_310.25), N(0.412), N(0.035), N(0.035), F("=D2-E2".into())],
        vec![text("Term deposit"), N(510_420.8), N(0.465), N(0.0725), N(0.07), F("=D3-E3".into())],
        vec![text("Current"), N(105_230.1), N(0.096), N(0.0), N(0.0), F("=D4-E4".into())],
        vec![text("Special notice"), N(29_180.4), N(0.027), N(0.045), N(0.0475), F("=D5-E5".into())],
        vec![text("Total"), F("=SUM(B2:B5)".into()), F("=SUM(C2:C5)".into()), text(""), text(""), text("")],
    ];
    let mut t = grid(doc, "Rates", 1, &[None, Some("#,##,##0.00"), Some("0.0%"), pct, pct, change], data);
    t.style = TableStyle { borders: Borders::Rows, unit: Some("figures in million".into()), ..TableStyle::default() };
    t
}

fn maturity(doc: &mut Document) -> Table {
    use CellInput::{Formula as F, Number as N};
    let mut data = vec![
        ["Bucket", "Outflow", "", "", "", "Inflow", "", "", ""].map(text).to_vec(),
        ["", "Deposits", "Borrowing", "Other", "Total", "Loans", "Placements", "Other", "Total"].map(text).to_vec(),
    ];
    let buckets = ["Up to 1 month", "1 to 3 months", "3 to 12 months", "1 to 5 years", "Over 5 years"];
    let figures = [
        [1840.5, 320.0, 95.25, 2150.0, 410.0, 75.5],
        [960.0, 150.75, 40.0, 1320.25, 260.0, 0.0],
        [2410.25, 0.0, 120.5, 2875.0, 180.0, 35.0],
        [1530.0, 410.0, 0.0, 3360.5, 0.0, 15.25],
        [620.75, 0.0, 0.0, 1890.0, 0.0, 0.0],
    ];
    for (i, (b, f)) in buckets.iter().zip(figures).enumerate() {
        let r = i + 3;
        data.push(vec![
            text(b),
            N(f[0]),
            N(f[1]),
            N(f[2]),
            F(format!("=SUM(B{r}:D{r})")),
            N(f[3]),
            N(f[4]),
            N(f[5]),
            F(format!("=SUM(F{r}:H{r})")),
        ]);
    }
    let num = Some("#,##,##0.00;(#,##,##0.00);\"-\"");
    let mut t = grid(doc, "Maturity", 2, &[None, num, num, num, num, num, num, num, num], data);
    let row = t.rows[0];
    t.merges = vec![Merge { row, col: t.columns[1].id, span: 4 }, Merge { row, col: t.columns[5].id, span: 4 }];
    t.style = TableStyle { shading: Shading::Banded, unit: Some("figures in crore".into()), ..TableStyle::default() };
    t
}

fn deposits(doc: &mut Document) -> Table {
    let rows: Vec<_> = (0..4).map(|_| doc.ids.row()).collect();
    let columns: Vec<Column> = (0..3)
        .map(|i| Column {
            id: doc.ids.col(),
            weight: if i == 0 { Some(2) } else { None },
            format: if i == 0 { None } else { Some("#,##,##0.00".into()) },
            align: None,
        })
        .collect();
    let mut t = Table {
        id: doc.ids.table(),
        name: "Deposits".into(),
        kind: TableKind::Computational,
        rows: rows.clone(),
        columns: columns.clone(),
        header_rows: 1,
        style: Default::default(),
        merges: vec![],
        cells: Default::default(),
    };
    let data: [[CellInput; 3]; 4] = [
        [CellInput::Text("Branch".into()), CellInput::Text("Balance".into()), CellInput::Text("As of".into())],
        [
            CellInput::Text("Dhaka".into()),
            CellInput::Number(12_345_678.9),
            CellInput::Date(chrono::NaiveDate::from_ymd_opt(2026, 11, 26).unwrap()),
        ],
        [CellInput::Text("Sylhet".into()), CellInput::Number(0.1), CellInput::Blank],
        [CellInput::Text("Total".into()), CellInput::Formula("=SUM(B2:B3)".into()), CellInput::Bool(true)],
    ];
    for (r, row) in data.into_iter().enumerate() {
        for (c, input) in row.into_iter().enumerate() {
            if input != CellInput::Blank {
                t.cells.insert((rows[r], columns[c].id), Cell::new(input));
            }
        }
    }
    t.cells.get_mut(&(rows[2], columns[1].id)).unwrap().format = Some("0.000".into());
    t
}
