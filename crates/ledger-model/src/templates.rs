//! Built-in templates (P9-S9). Made-up content only.

use std::collections::BTreeMap;

use crate::{
    Block, BlockKind, Borders, CaptionKind, Cell, CellInput, Column, DisplayUnit, Document, Paragraph, Run, Shading, Table,
    TableKind, TableStyle, TextStyle,
};

/// The built-in templates: name and builder.
/// Builds a template document.
pub type Builder = fn() -> Document;

pub const BUILT_IN: [(&str, Builder); 1] = [("Monthly board memo", board_memo)];

fn prompt(text: &str) -> Paragraph {
    Paragraph { runs: vec![], placeholder: Some(text.into()), ..Paragraph::default() }
}

fn push(doc: &mut Document, kind: BlockKind) {
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind });
}

fn heading(doc: &mut Document, text: &str) {
    push(doc, BlockKind::Heading { level: 1, para: Paragraph::plain(text) });
}

/// A memo to the board: a memo header block (To, From, Date, Subject), the
/// purpose, the financial position as a live table with a check row and a
/// sentence quoting its total, and the recommendation. Inputs are marked to
/// clear on roll forward.
pub fn board_memo() -> Document {
    let mut doc = Document::new("Monthly board memo");
    doc.meta.report_date = Some("2026-12-31".into());
    doc.meta.display_unit = Some(DisplayUnit::Million);
    doc.page.running.header_right = "As at {date}".into();
    doc.page.running.footer_center = "Page {page} of {pages}".into();
    doc.page.running.header = "{title}".into();
    push(&mut doc, BlockKind::Paragraph { para: Paragraph { style: Some("Title".into()), ..Paragraph::plain("Board memo") } });
    let memo = memo_header(&mut doc);
    let id = memo.id;
    doc.tables.insert(id, memo);
    push(&mut doc, BlockKind::Table { table: id });

    heading(&mut doc, "Purpose");
    push(&mut doc, BlockKind::Paragraph { para: prompt("Say in one or two sentences what the board is asked to note or decide.") });

    heading(&mut doc, "Financial position");
    let caption = Paragraph { caption: Some(CaptionKind::Table), style: Some("Caption".into()), ..Paragraph::plain("Balances at month end") };
    push(&mut doc, BlockKind::Paragraph { para: caption });
    let position = position(&mut doc);
    let (tid, total_row, col) = (position.id, position.rows[3], position.columns[1].id);
    doc.tables.insert(tid, position);
    push(&mut doc, BlockKind::Table { table: tid });
    let para = Paragraph {
        runs: vec![
            Run::Text { text: "Total balances stand at ".into(), style: TextStyle::default() },
            Run::Field { table: tid, row: total_row, col },
            Run::Text { text: " million.".into(), style: TextStyle::default() },
        ],
        ..Paragraph::default()
    };
    push(&mut doc, BlockKind::Paragraph { para });
    push(&mut doc, BlockKind::Paragraph { para: prompt("Explain the main movements since last month.") });

    heading(&mut doc, "Recommendation");
    push(&mut doc, BlockKind::Paragraph { para: prompt("Write what the board is asked to approve.") });
    crate::formula::convert_document_a1(&mut doc);
    doc
}

/// To, From, Date and Subject: a plain table with no lines.
fn memo_header(doc: &mut Document) -> Table {
    let id = doc.ids.table();
    let rows: Vec<_> = (0..4).map(|_| doc.ids.row()).collect();
    let columns = vec![Column { weight: Some(1), ..Column::new(doc.ids.col()) }, Column { weight: Some(4), ..Column::new(doc.ids.col()) }];
    let mut cells = BTreeMap::new();
    let lines = [("To", "Board of Directors"), ("From", "Chief Financial Officer"), ("Date", "31 December 2026"), ("Subject", "Monthly financial position")];
    for (row, (k, v)) in rows.iter().zip(lines) {
        cells.insert((*row, columns[0].id), Cell::new(CellInput::Text(k.into())));
        cells.insert((*row, columns[1].id), Cell::new(CellInput::Text(v.into())));
    }
    let style = TableStyle { borders: Borders::None, shading: Shading::None, ..TableStyle::default() };
    Table { id, name: "Memo".into(), kind: TableKind::Presentation, rows, columns, header_rows: 0, style, merges: vec![], cells }
}

/// Item, this month, last month, change; a total and a check row. Made-up figures.
fn position(doc: &mut Document) -> Table {
    let id = doc.ids.table();
    let rows: Vec<_> = (0..5).map(|_| doc.ids.row()).collect();
    let columns: Vec<Column> = (0..4)
        .map(|i| Column { format: (i > 0).then(|| "#,##0.0;(#,##0.0);\"-\"".to_string()), ..Column::new(doc.ids.col()) })
        .collect();
    let mut cells = BTreeMap::new();
    let mut put = |r: usize, c: usize, input: CellInput, roll_clear: bool, check: bool| {
        cells.insert((rows[r], columns[c].id), Cell { roll_clear, check, ..Cell::new(input) });
    };
    for (c, h) in ["Item", "This month", "Last month", "Change"].iter().enumerate() {
        put(0, c, CellInput::Text((*h).into()), false, false);
    }
    for (r, (item, now, last)) in [(1, ("Deposits", 1_250_400_000.0, 1_198_200_000.0)), (2, ("Advances", 1_034_800_000.0, 1_002_500_000.0))] {
        put(r, 0, CellInput::Text(item.into()), false, false);
        put(r, 1, CellInput::Number(now), true, false);
        put(r, 2, CellInput::Number(last), true, false);
        put(r, 3, CellInput::Formula(format!("=B{0}-C{0}", r + 1)), false, false);
    }
    put(3, 0, CellInput::Text("Total".into()), false, false);
    for c in 1..4 {
        let l = (b'A' + c as u8) as char;
        put(3, c, CellInput::Formula(format!("=SUM({l}2:{l}3)")), false, false);
    }
    put(4, 0, CellInput::Text("Check: change = this month - last month".into()), false, false);
    put(4, 3, CellInput::Formula("=D4-(B4-C4)".into()), false, true);
    let style = TableStyle { total_row: false, footing: false, ..TableStyle::default() };
    Table { id, name: "Position".into(), kind: TableKind::Computational, rows, columns, header_rows: 1, style, merges: vec![], cells }
}
