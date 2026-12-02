//! Snapshot tests of the generated Typst source (P4-S1). A snapshot that
//! differs fails the test; run with `UPDATE_SNAPSHOTS=1` to rewrite it, then
//! check the diff. `cargo run -q --release -p typst-spike -- <file.typ>`
//! compiles a snapshot with the real Typst (slow to build).

use std::path::PathBuf;

use chrono::NaiveDate;
use ledger_calc::Calc;
use ledger_layout::{PRELUDE, block_source, str_lit, typst_source};
use ledger_model::{
    Alignment, Block, BlockKind, ListKind, Borders, Cell, CellInput, Column, Document, HAlign, Merge, Paper, Paragraph, Run,
    Shading, Table, TableKind, TableStyle, TextStyle, sample,
};

fn snapshot(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots").join(name);
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    if expected != actual {
        let line = expected.lines().zip(actual.lines()).position(|(a, b)| a != b).unwrap_or(0);
        panic!(
            "snapshot {name} differs at line {}:\n  expected: {:?}\n  actual:   {:?}\n(UPDATE_SNAPSHOTS=1 rewrites it)",
            line + 1,
            expected.lines().nth(line),
            actual.lines().nth(line)
        );
    }
}

/// The source without the prelude, which has no values in it.
fn body(src: &str) -> &str {
    src.strip_prefix(PRELUDE).expect("source starts with the prelude")
}

#[test]
fn sample_document_snapshot() {
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let src = typst_source(&doc, &calc);
    snapshot("sample.typ", &src);
    // Every block appears, in order, with its label.
    let labels: Vec<String> = doc.blocks.iter().filter(|b| b.kind != BlockKind::PageBreak).map(|b| format!("<b{}>", b.id.0)).collect();
    let mut at = 0;
    for l in &labels {
        at += body(&src)[at..].find(l.as_str()).unwrap_or_else(|| panic!("{l} missing or out of order"));
    }
}

/// A document with one of everything the writer handles, built by hand.
fn every_block() -> Document {
    let mut doc = Document::new("Every block");
    doc.page.paper = Paper::Letter;
    doc.page.landscape = true;
    doc.page.margins.left_mm = 12.5;
    let t = table(&mut doc);
    let (tid, rows, cols) = (t.id, t.rows.clone(), t.columns.clone());
    doc.tables.insert(tid, t);
    let style = |bold, italic, underline| TextStyle { bold, italic, underline, ..TextStyle::default() };
    let mut blocks = vec![
        BlockKind::Heading { level: 1, para: Paragraph { runs: plain("Title with *stars* and #hash"), align: Alignment::Center, style: None, list: None, caption: None, placeholder: None, format: Default::default() } },
        BlockKind::Heading { level: 3, para: Paragraph::plain("Third level") },
        BlockKind::Paragraph {
            para: Paragraph {
                runs: vec![
                    Run::Text { text: "Plain, ".into(), style: style(false, false, false) },
                    Run::Text { text: "bold".into(), style: style(true, false, false) },
                    Run::Text { text: ", italic".into(), style: style(false, true, false) },
                    Run::Text { text: " and all three".into(), style: style(true, true, true) },
                    Run::Text { text: ". Rate: ".into(), style: style(false, false, false) },
                    Run::Field { table: tid, row: rows[2], col: cols[1].id },
                    Run::Text { text: "; gone: ".into(), style: style(false, false, false) },
                    Run::Field { table: tid, row: ledger_model::RowId(9999), col: cols[1].id },
                ],
                align: Alignment::Justify,
                style: None,
                list: None, caption: None, placeholder: None, format: Default::default(),
            },
        },
        BlockKind::Paragraph { para: Paragraph { runs: plain("Markup stays text: $x$ _a_ `b` <c> @d \\e \"f\" // g = h [i]\nsecond line"), align: Alignment::Right, style: None, list: None, caption: None, placeholder: None, format: Default::default() } },
        BlockKind::Paragraph { para: Paragraph { runs: vec![], align: Alignment::Left, style: None, list: None, caption: None, placeholder: None, format: Default::default() } },
        // P9-S1: a named paragraph style, character styles and a soft line break.
        BlockKind::Paragraph {
            para: Paragraph {
                runs: vec![
                    Run::Text { text: "Quarterly\u{2028}review ".into(), style: TextStyle::default() },
                    Run::Text {
                        text: "strong".into(),
                        style: TextStyle { char_style: Some(ledger_model::CharStyleName::Strong), ..TextStyle::default() },
                    },
                    Run::Text {
                        text: " emphasis".into(),
                        style: TextStyle { char_style: Some(ledger_model::CharStyleName::Emphasis), ..TextStyle::default() },
                    },
                ],
                align: Alignment::Center,
                style: Some("Title".into()),
                list: None, caption: None, placeholder: None, format: Default::default(),
            },
        },
        // P9-S2: a bullet, then a numbered list with a second level.
        item("Bullet", ListKind::Bullet, 0),
        item("First", ListKind::Number, 0),
        item("Inner", ListKind::Number, 1),
        item("Second", ListKind::Number, 0),
        BlockKind::Table { table: tid },
        BlockKind::PageBreak,
        BlockKind::Chart { chart: ledger_model::ChartId(404) },
        BlockKind::Table { table: ledger_model::TableId(404) },
    ];
    for kind in blocks.drain(..) {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind });
    }
    doc
}

fn item(text: &str, kind: ListKind, level: u8) -> BlockKind {
    let list = Some(ledger_model::ListItem { level, ..ledger_model::ListItem::new(kind) });
    BlockKind::Paragraph { para: Paragraph { list, ..Paragraph::plain(text) } }
}

fn plain(s: &str) -> Vec<Run> {
    Paragraph::plain(s).runs
}

/// Two header rows (a merge over columns 2 and 3), a number, a formula with a
/// fixed format, a date, an error, a blank cell and a column alignment.
fn table(doc: &mut Document) -> Table {
    let id = doc.ids.table();
    let rows: Vec<_> = (0..5).map(|_| doc.ids.row()).collect();
    let mut columns: Vec<_> = (0..3).map(|_| Column::new(doc.ids.col())).collect();
    columns[0].weight = Some(2);
    columns[2].align = Some(HAlign::Center);
    columns[1].format = Some("#,##0.00".into());
    let c = |i: usize| columns[i].id;
    let mut cells = std::collections::BTreeMap::new();
    let mut put = |r: usize, col, input| {
        cells.insert((rows[r], col), Cell::new(input));
    };
    put(0, c(0), CellInput::Text("Item".into()));
    put(0, c(1), CellInput::Text("Amounts".into()));
    put(1, c(1), CellInput::Text("Value".into()));
    put(1, c(2), CellInput::Text("Date".into()));
    put(2, c(0), CellInput::Text("Rate \"A\"".into()));
    put(2, c(1), CellInput::Number(1234567.891));
    put(2, c(2), CellInput::Date(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()));
    put(3, c(0), CellInput::Text("Half".into()));
    put(3, c(1), CellInput::Formula(format!("=[t{}!r{}c{}]/2", id.0, rows[2].0, c(1).0)));
    put(4, c(0), CellInput::Text("Broken".into()));
    put(4, c(1), CellInput::Formula("=1/0".into()));
    let merges = vec![Merge { row: rows[0], col: c(1), span: 2 }];
    let style = TableStyle { font_pt: Some(9.5), borders: Borders::Outline, shading: Shading::None, unit: Some("in \"USD\"".into()), ..TableStyle::default() };
    Table { id, name: "Rates".into(), kind: TableKind::Computational, rows, columns, header_rows: 2, style, merges, cells }
}

#[test]
fn every_block_snapshot() {
    let doc = every_block();
    let calc = Calc::new(&doc);
    snapshot("every_block.typ", &typst_source(&doc, &calc));
}

#[test]
fn values_match_the_editor() {
    let doc = every_block();
    let calc = Calc::new(&doc);
    let src = typst_source(&doc, &calc);
    let t = doc.tables.values().next().unwrap();
    // Same text as ledger_calc::show, which the editor's grid uses.
    for (r, &row) in t.rows.iter().enumerate() {
        for col in &t.columns {
            if let Some(cell) = t.cell(row, col.id) {
                let shown = ledger_calc::show::shown(&calc, t, row, col.id, &cell.input);
                assert!(src.contains(&str_lit(&shown)), "row {r}: {shown:?} not in the source");
            }
        }
    }
    assert!(src.contains(r#"("1,234,567.89", "r")"#), "fixed format, right aligned");
    assert!(src.contains(r#"("617,283.95", "r")"#), "formula value, rounded by format");
    assert!(src.contains(r##"("#DIV/0!", "r", 1, true)"##), "error flagged");
    assert!(src.contains(r#"("Amounts", "c", 2), none"#), "merged header cell");
    assert!(src.contains(r#"#"1,234,567.89""#), "field shows the formatted value");
    assert!(src.contains(r##"#"#REF!""##), "a field to a missing row shows #REF!");
}

#[test]
fn user_text_cannot_become_markup() {
    assert_eq!(str_lit(r#"a "b" \c"#), r#""a \"b\" \\c""#);
    assert_eq!(str_lit("tab\there\u{7}"), "\"tab\\there\\u{7}\"");
    assert_eq!(str_lit("#set page(width: 1mm)"), "\"#set page(width: 1mm)\"");
    let doc = every_block();
    let calc = Calc::new(&doc);
    let markup = &doc.blocks[3];
    let src = block_source(&doc, &calc, markup);
    assert_eq!(
        src,
        format!(
            "#align(right, par[#\"Markup stays text: $x$ _a_ `b` <c> @d \\\\e \\\"f\\\" // g = h [i]\"#linebreak()#\"second line\"]) <b{}>\n",
            markup.id.0
        )
    );
}

#[test]
fn page_setup_follows_the_document() {
    let doc = every_block();
    assert_eq!(
        ledger_layout::page_setup(&doc.page),
        "#set page(paper: \"us-letter\", flipped: true, margin: (top: 20mm, right: 20mm, bottom: 20mm, left: 12.5mm))\n"
    );
}
