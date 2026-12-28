//! A Word table becomes a presentation table: text kept as typed, so it looks
//! the same, with number columns right aligned. "Make computational" then reads
//! the numbers.

use ledger_model::{
    Borders, Cell, CellInput, Column, Document, HAlign, Merge, Rgb, Shading, Table, TableId, TableKind, TableStyle,
};

use super::Report;
use super::xml::*;

struct RawCell {
    col: usize,
    span: usize,
    text: String,
    align: Option<HAlign>,
    fill: Option<Rgb>,
    bold: bool,
    shaded: bool,
}

fn cell_text(tc: N, report: &mut Report) -> String {
    let mut paragraphs = vec![];
    for p in all(tc, "p") {
        let mut s = String::new();
        for n in p.descendants().filter(N::is_element) {
            match n.tag_name().name() {
                "t" => s.push_str(n.text().unwrap_or("")),
                "tab" if n.parent().is_some_and(|x| is(x, "r")) => s.push(' '),
                "br" => s.push('\n'),
                "noBreakHyphen" => s.push('-'),
                "drawing" | "pict" => report.add("A picture inside a table was left out"),
                "footnoteReference" => report.add("A footnote inside a table was left out"),
                _ => {}
            }
        }
        paragraphs.push(s);
    }
    paragraphs.join("\n").trim().to_string()
}

fn raw_cell(tc: N, col: usize, report: &mut Report) -> RawCell {
    let pr = child(tc, "tcPr");
    let span = pr.and_then(|p| child_val(p, "gridSpan")).and_then(|v| v.parse().ok()).unwrap_or(1usize).clamp(1, 60);
    // The second and later cells of a vertical merge hold nothing.
    let continued = pr.and_then(|p| child(p, "vMerge")).is_some_and(|m| val(m) != Some("restart"));
    if pr.and_then(|p| child(p, "vMerge")).is_some() && !continued {
        report.add("Cells merged downwards were split; the text is in the top cell");
    }
    if child(tc, "tbl").is_some() {
        report.add("A table inside a table became plain text in its cell");
    }
    let align = all(tc, "jc").next().and_then(val).and_then(|v| match v {
        "center" => Some(HAlign::Center),
        "right" | "end" => Some(HAlign::Right),
        "left" | "start" => Some(HAlign::Left),
        _ => None,
    });
    let fill = pr.and_then(|p| child(p, "shd")).and_then(|s| attr(s, "fill")).and_then(Rgb::parse);
    let runs: Vec<N> = all(tc, "r").filter(|r| child(*r, "t").is_some()).collect();
    let bold = !runs.is_empty() && runs.iter().all(|r| child(*r, "rPr").is_some_and(|p| on(p, "b") == Some(true)));
    let shaded = fill.is_some_and(|f| f != Rgb(255, 255, 255));
    RawCell { col, span, text: if continued { String::new() } else { cell_text(tc, report) }, align, fill, bold, shaded }
}

/// Rows of the table, also those wrapped in content controls.
fn rows(tbl: N<'_>) -> Vec<N<'_>> {
    tbl.descendants().filter(|n| is(*n, "tr") && n.ancestors().find(|a| is(*a, "tbl")) == Some(tbl)).collect()
}

fn cells_of(tr: N<'_>) -> Vec<N<'_>> {
    tr.descendants().filter(|n| is(*n, "tc") && n.ancestors().find(|a| is(*a, "tr")) == Some(tr)).collect()
}

/// Add the table to `doc` and give its id; `None` for a table without cells.
pub fn read_table(tbl: N, doc: &mut Document, report: &mut Report) -> Option<TableId> {
    let mut header_flags = vec![];
    let mut grid: Vec<Vec<RawCell>> = vec![];
    for tr in rows(tbl) {
        header_flags.push(child(tr, "trPr").is_some_and(|p| on(p, "tblHeader") == Some(true)));
        let mut col = child(tr, "trPr").and_then(|p| child_val(p, "gridBefore")).and_then(|v| v.parse().ok()).unwrap_or(0);
        let mut row = vec![];
        for tc in cells_of(tr) {
            let c = raw_cell(tc, col, report);
            col += c.span;
            row.push(c);
        }
        grid.push(row);
    }
    let ncols = grid.iter().flatten().map(|c| c.col + c.span).max()?;
    let widths: Vec<f64> = child(tbl, "tblGrid").map(|g| children(g, "gridCol").filter_map(|c| num(c, "w")).collect()).unwrap_or_default();

    // Header rows: Word's repeated rows; else a bold or shaded first row.
    let mut header_rows = header_flags.iter().take_while(|h| **h).count();
    if header_rows == 0 && grid.len() > 1 && !grid[0].is_empty() && grid[0].iter().all(|c| c.text.is_empty() || c.bold || c.shaded) {
        header_rows = 1;
    }
    header_rows = header_rows.min(grid.len());

    let id = doc.ids.table();
    let rows: Vec<_> = grid.iter().map(|_| doc.ids.row()).collect();
    let mut columns: Vec<Column> = (0..ncols).map(|_| Column::new(doc.ids.col())).collect();
    if widths.len() == ncols && widths.iter().all(|w| *w > 0.0) {
        for (c, w) in columns.iter_mut().zip(&widths) {
            c.weight = Some((w / 100.0).round().max(1.0) as u32);
        }
    }

    // A column is a number column when every filled body cell reads as one.
    for (i, column) in columns.iter_mut().enumerate() {
        let body: Vec<&RawCell> =
            grid.iter().skip(header_rows).flatten().filter(|c| c.col == i && c.span == 1 && !c.text.is_empty()).collect();
        let numbers = !body.is_empty() && body.iter().all(|c| ledger_numfmt::read_shown(&c.text).is_some());
        let first = body.first().and_then(|c| c.align);
        column.align = if body.iter().all(|c| c.align == first) && first.is_some() {
            first
        } else {
            numbers.then_some(HAlign::Right)
        };
    }

    let mut merges = vec![];
    let mut cells = std::collections::BTreeMap::new();
    for (r, row) in grid.iter().enumerate() {
        for c in row {
            if c.span > 1 {
                if r < header_rows {
                    merges.push(Merge { row: rows[r], col: columns[c.col].id, span: c.span as u32 });
                } else {
                    report.add("Cells merged across columns below the header were split");
                }
            }
            let mut cell = Cell::new(if c.text.is_empty() { CellInput::Blank } else { CellInput::Text(c.text.clone()) });
            // Header shading is the table's own; other fills are the cell's.
            cell.fill = c.fill.filter(|_| c.shaded && r >= header_rows);
            if !cell.is_empty() {
                cells.insert((rows[r], columns[c.col].id), cell);
            }
        }
    }

    let last_is_total = grid.len() > header_rows + 1
        && grid.last().is_some_and(|row| row.iter().any(|c| !c.text.is_empty()) && row.iter().all(|c| c.text.is_empty() || c.bold));
    let borders = child(tbl, "tblPr").and_then(|p| child(p, "tblBorders"));
    let no_lines = borders.is_some_and(|b| b.children().filter(N::is_element).all(|e| matches!(val(e), Some("none" | "nil"))));
    let style = TableStyle {
        borders: if no_lines { Borders::None } else { Borders::Grid },
        shading: if header_rows > 0 && grid[0].iter().any(|c| c.shaded) { Shading::Header } else { Shading::None },
        total_row: last_is_total,
        ..TableStyle::default()
    };
    let name = (1..).map(|n| format!("Table{n}")).find(|n| doc.table_by_name(n).is_none())?;
    let table = Table {
        id,
        name,
        kind: TableKind::Presentation,
        rows,
        columns,
        header_rows: header_rows as u32,
        style,
        merges,
        cells,
    };
    doc.tables.insert(id, table);
    Some(id)
}
