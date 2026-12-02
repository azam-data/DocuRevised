//! A big report made up for speed measurements (P8-S1). Dummy data only.
//!
//! [`report`] builds a document through the model; [`structured`] writes the same
//! document as Typst source with what Ledger does not have yet (contents list,
//! cross-references, "page x of y", pictures), so their cost can be measured
//! now: a footer that needs the final page count and a contents list make Typst
//! lay the document out more than once.

use std::fmt::Write as _;

use ledger_calc::Calc;
use ledger_model::{
    Alignment, Block, BlockKind, Cell, CellInput, ChartKind, ChartRange, ChartSpec, Column, Document, HeaderFooter,
    Paragraph, Run, Table, TableKind, TableStyle, TextStyle, formula,
};

use crate::{Assets, PRELUDE, block_source, page_setup};

/// Sizes at `scale` 1.0: the 200-page report of the roadmap.
pub const TABLES: usize = 100;
pub const ROWS: usize = 50;
pub const COLS: usize = 10;
pub const CHARTS: usize = 40;
pub const IMAGES: usize = 30;

const WORDS: &[&str] = &[
    "deposit", "balance", "liquidity", "maturity", "branch", "customer", "reserve", "ratio", "quarter", "growth", "advance",
    "profit", "income", "expense", "capital", "risk", "asset", "liability", "rate", "margin", "portfolio", "exposure",
    "the", "of", "and", "in", "stood", "rose", "fell", "against", "during", "month", "compared", "with", "last", "year",
];

/// A small repeatable number stream (no `rand` dependency).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn words(&mut self, n: usize) -> String {
        let mut s = String::new();
        for i in 0..n {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(WORDS[self.next() as usize % WORDS.len()]);
        }
        s.push('.');
        s
    }
}

fn scaled(n: usize, scale: f64) -> usize {
    ((n as f64 * scale).round() as usize).max(1)
}

/// The report: `scale` 1.0 is 100 tables of 50 x 10 cells, 40 charts and about 200 pages.
pub fn report(scale: f64) -> Document {
    let mut rng = Lcg(7);
    let mut doc = Document::new("Annual report (speed baseline)");
    let tables = scaled(TABLES, scale);
    let charts = scaled(CHARTS, scale);
    let charts = charts.min(tables);
    let mut blocks = Vec::new();
    for i in 0..tables {
        let id = doc.ids.block();
        let title = format!("Section {}: {}", i + 1, rng.words(3).trim_end_matches('.'));
        blocks.push(Block { id, kind: BlockKind::Heading { level: 1, para: Paragraph::plain(title) } });
        for _ in 0..3 {
            let id = doc.ids.block();
            let text = rng.words(190);
            blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(text) } });
        }
        let table = table(&mut doc, &mut rng, i);
        let (tid, rows, cols) = (table.id, table.rows.clone(), table.columns.clone());
        let id = doc.ids.block();
        blocks.push(Block { id, kind: BlockKind::Table { table: tid } });
        doc.tables.insert(tid, table);
        // A sentence quoting the table's total, as a live field.
        let id = doc.ids.block();
        let para = Paragraph {
            runs: vec![
                Run::Text { text: "The total stands at ".into(), style: TextStyle::default() },
                Run::Field { table: tid, row: rows[ROWS - 1], col: cols[1].id },
                Run::Text { text: format!(". {}", rng.words(30)), style: TextStyle::default() },
            ],
            align: Alignment::Justify,
            style: None,
            list: None, caption: None, placeholder: None, format: Default::default(),
        };
        blocks.push(Block { id, kind: BlockKind::Paragraph { para } });
        if (i + 1) * charts / tables > i * charts / tables {
            let chart = doc.ids.chart();
            let range = ChartRange { table: tid, top: rows[1], bottom: rows[6], left: cols[0].id, right: cols[3].id };
            let kind = [ChartKind::Column, ChartKind::Line, ChartKind::Bar][i % 3];
            let spec = ChartSpec { data_labels: i % 2 == 0, ..ChartSpec::new(chart, format!("Figure {}", i + 1), kind, range) };
            doc.charts.insert(chart, spec);
            let id = doc.ids.block();
            blocks.push(Block { id, kind: BlockKind::Chart { chart } });
        }
    }
    doc.blocks = blocks;
    formula::convert_document_a1(&mut doc);
    doc
}

/// The report with the structure of a real one (P9-S5): a table of contents
/// and a list of tables at the start, a caption above every table and a
/// footnote in the second paragraph of every section.
pub fn with_structure(doc: &mut Document) {
    use ledger_model::{CaptionKind, ContentsKind};
    let mut blocks = Vec::with_capacity(doc.blocks.len() * 2);
    for kind in [ContentsKind::Headings, ContentsKind::Tables] {
        let id = doc.ids.block();
        blocks.push(Block { id, kind: BlockKind::Contents { contents: kind } });
    }
    let mut para_in_section = 0;
    for b in std::mem::take(&mut doc.blocks) {
        match &b.kind {
            BlockKind::Heading { .. } => para_in_section = 0,
            BlockKind::Table { .. } => {
                let id = doc.ids.block();
                let para = Paragraph { caption: Some(CaptionKind::Table), style: Some("Caption".into()), ..Paragraph::plain("Balances by quarter") };
                blocks.push(Block { id, kind: BlockKind::Paragraph { para } });
            }
            _ => {}
        }
        let mut b = b;
        if let BlockKind::Paragraph { para } = &mut b.kind {
            para_in_section += 1;
            if para_in_section == 2 {
                para.runs.push(Run::Note { text: "Figures are unaudited and rounded to the nearest thousand.".into() });
            }
        }
        blocks.push(b);
    }
    doc.blocks = blocks;
}

/// 50 rows x 10 columns: a text column, eight numbers, a row total (formula); a column total row.
fn table(doc: &mut Document, rng: &mut Lcg, n: usize) -> Table {
    let rows: Vec<_> = (0..ROWS).map(|_| doc.ids.row()).collect();
    let columns: Vec<Column> = (0..COLS)
        .map(|i| Column { format: (i > 0).then(|| "#,##,##0.00;(#,##,##0.00);\"-\"".to_string()), ..Column::new(doc.ids.col()) })
        .collect();
    let mut t = Table {
        id: doc.ids.table(),
        name: format!("T{}", n + 1),
        kind: TableKind::Computational,
        rows: rows.clone(),
        columns: columns.clone(),
        header_rows: 1,
        style: TableStyle { unit: Some("figures in million".into()), ..TableStyle::default() },
        merges: vec![],
        cells: Default::default(),
    };
    let col = |c: usize| (b'A' + c as u8) as char;
    for (r, row) in rows.iter().enumerate() {
        for (c, column) in columns.iter().enumerate() {
            let input = if r == 0 {
                CellInput::Text(if c == 0 { "Item".into() } else { format!("Col {c}") })
            } else if c == 0 {
                CellInput::Text(if r == ROWS - 1 { "Total".into() } else { rng.words(2).trim_end_matches('.').into() })
            } else if r == ROWS - 1 {
                CellInput::Formula(format!("=SUM({0}2:{0}{1})", col(c), ROWS - 1))
            } else if c == COLS - 1 {
                CellInput::Formula(format!("=SUM(C{0}:{1}{0})", r + 1, col(c - 1)))
            } else if c == 1 {
                CellInput::Number((rng.next() % 90_000_000) as f64 / 100.0)
            } else {
                CellInput::Number((rng.next() % 9_000_000) as f64 / 100.0)
            };
            t.cells.insert((*row, column.id), Cell::new(input));
        }
    }
    t
}

/// The report as source with a contents list, cross-references, "page x of y"
/// and `IMAGES` pictures (at `scale`), plus the picture files.
pub fn structured(doc: &Document, calc: &Calc, scale: f64) -> (String, Assets) {
    let mut doc = doc.clone();
    doc.page.running = HeaderFooter {
        header: "Annual report".into(),
        footer: "Speed baseline".into(),
        page_numbers: true,
        first_page_different: true,
        ..Default::default()
    };
    let mut src = String::from(PRELUDE);
    src.push('\n');
    src.push_str(&page_setup(&doc.page));
    src.push_str("#set heading(numbering: \"1.1\")\n#outline(depth: 1)\n#pagebreak()\n");
    let mut assets = Assets::default();
    let images = scaled(IMAGES, scale);
    let mut headings = Vec::new();
    let mut tables_seen = 0;
    for block in &doc.blocks {
        src.push_str(&block_source(&doc, calc, block));
        match &block.kind {
            BlockKind::Heading { .. } => headings.push(block.id.0),
            BlockKind::Table { .. } => {
                tables_seen += 1;
                // A reference back to an earlier section.
                if headings.len() > 1 {
                    let back = headings[(tables_seen * 7) % (headings.len() - 1)];
                    let _ = writeln!(src, "See @b{back} for the earlier discussion.\n");
                }
            }
            _ => {}
        }
        if matches!(block.kind, BlockKind::Chart { .. }) && assets_len(&assets) < images {
            let name = format!("pic{}.png", assets_len(&assets));
            let _ = writeln!(src, "#figure(image(\"{name}\", width: 60%), caption: [Picture {}])\n", assets_len(&assets) + 1);
            assets.add(name, png(320, 200, assets_len(&assets) as u32));
        }
    }
    (src, assets)
}

fn assets_len(a: &Assets) -> usize {
    a.len()
}

/// A plain RGB picture as a PNG (uncompressed deflate blocks, so no extra crate).
pub fn png(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let mut raw = Vec::with_capacity((h * (w * 3 + 1)) as usize);
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            raw.extend([((x + seed * 9) % 256) as u8, ((y * 2 + seed * 31) % 256) as u8, ((x ^ y) % 256) as u8]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(u8::from(chunks.peek().is_none()));
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    for (kind, data) in [(b"IHDR", ihdr), (b"IDAT", z), (b"IEND", vec![])] {
        out.extend((data.len() as u32).to_be_bytes());
        let mut crc_in = kind.to_vec();
        crc_in.extend(&data);
        out.extend(&crc_in);
        out.extend(crc32(&crc_in).to_be_bytes());
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}
