//! Text that survives extraction (P10-S1, D7): each table as CSV (attached to
//! the PDF) and the document as plain text with aligned tables (File > Export
//! text). Both use the same shown values as the page, so numbers match.

use ledger_calc::{Calc, show};
use ledger_model::{BlockKind, Document, HAlign, Run, Table};

use crate::text::str_lit;

/// The cells of `t` as shown, with the alignment of each: one entry per row and
/// column. A cell covered by a merge is empty. Returns `(text, align, span)`.
fn shown_rows(calc: &Calc, t: &Table) -> Vec<Vec<(String, HAlign, usize)>> {
    let spans = t.merged_spans();
    t.rows
        .iter()
        .enumerate()
        .map(|(r, &row)| {
            t.columns
                .iter()
                .enumerate()
                .map(|(c, col)| {
                    let span = spans.iter().find(|&&(mr, a, b)| mr == r && (a..=b).contains(&c));
                    if span.is_some_and(|&(_, a, _)| a != c) {
                        return (String::new(), HAlign::Left, 1);
                    }
                    let n = span.map_or(1, |&(_, a, b)| b - a + 1);
                    match t.cell(row, col.id) {
                        Some(cell) => (
                            show::shown(calc, t, row, col.id, &cell.input),
                            show::cell_align(calc, t, r, c, &cell.input, n > 1),
                            n,
                        ),
                        None => (String::new(), HAlign::Left, n),
                    }
                })
                .collect()
        })
        .collect()
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// The table as CSV text: every row, header rows first, values as shown.
pub fn table_csv(calc: &Calc, t: &Table) -> String {
    let mut out = String::new();
    for row in shown_rows(calc, t) {
        let line: Vec<String> = row.iter().map(|(s, _, _)| csv_field(s)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

/// A file name for a table's attachment: `Deposits.csv`, made safe and unique.
fn file_name(t: &Table, used: &mut Vec<String>) -> String {
    let stem: String = t.name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') { c } else { '_' }).collect();
    let stem = if stem.trim().is_empty() { format!("table-{}", t.id.0) } else { stem.trim().to_string() };
    let mut name = format!("{stem}.csv");
    let mut n = 2;
    while used.contains(&name) {
        name = format!("{stem}-{n}.csv");
        n += 1;
    }
    used.push(name.clone());
    name
}

/// Typst lines that attach every table in the document to the PDF as CSV.
/// Append them to the source for export; the preview does not need them.
pub fn pdf_attachments(doc: &Document, calc: &Calc) -> String {
    let mut used = Vec::new();
    let mut out = String::new();
    for block in &doc.blocks {
        let BlockKind::Table { table } = &block.kind else { continue };
        let Some(t) = doc.tables.get(table).filter(|t| !t.rows.is_empty() && !t.columns.is_empty()) else { continue };
        let name = file_name(t, &mut used);
        out.push_str(&format!(
            "#pdf.attach({}, bytes({}), mime-type: \"text/csv\", relationship: \"supplement\", description: {})\n",
            str_lit(&name),
            str_lit(&table_csv(calc, t)),
            str_lit(&format!("Table {} as comma-separated values", t.name)),
        ));
    }
    out
}

fn width(s: &str) -> usize {
    s.chars().count()
}

/// The table as aligned plain text: columns two spaces apart, numbers to the
/// right, a rule under the header rows.
fn table_text(calc: &Calc, t: &Table) -> String {
    let rows = shown_rows(calc, t);
    let n = t.columns.len();
    let mut w = vec![0usize; n];
    for row in &rows {
        for (c, (s, _, span)) in row.iter().enumerate() {
            if *span == 1 {
                w[c] = w[c].max(width(s));
            }
        }
    }
    let mut out = String::new();
    for (r, row) in rows.iter().enumerate() {
        let mut line = String::new();
        let mut c = 0;
        while c < n {
            let (s, align, span) = &row[c];
            let span = (*span).max(1).min(n - c);
            // A merged cell is as wide as the columns it covers and the gaps between.
            let cw: usize = w[c..c + span].iter().sum::<usize>() + 2 * (span - 1);
            let pad = cw.saturating_sub(width(s));
            let (left, right) = match align {
                HAlign::Left => (0, pad),
                HAlign::Right => (pad, 0),
                HAlign::Center => (pad / 2, pad - pad / 2),
            };
            if c > 0 {
                line.push_str("  ");
            }
            line.push_str(&" ".repeat(left));
            line.push_str(s);
            line.push_str(&" ".repeat(right));
            c += span;
        }
        out.push_str(line.trim_end());
        out.push('\n');
        if r + 1 == t.header_rows as usize && r + 1 < rows.len() {
            out.push_str(&"-".repeat(w.iter().sum::<usize>() + 2 * n.saturating_sub(1)));
            out.push('\n');
        }
    }
    out
}

fn runs_text(doc: &Document, calc: &Calc, runs: &[Run]) -> String {
    let labels = ledger_model::captions::caption_labels(doc);
    runs.iter()
        .map(|r| match r {
            Run::Text { text, .. } => text.clone(),
            Run::Field { table, row, col } => show::field_text(doc, calc, *table, *row, *col),
            Run::Note { text } => format!(" [Note: {text}]"),
            // Plain text has no pages.
            Run::Ref { page: true, .. } => "#".into(),
            Run::Ref { block, .. } => ledger_model::captions::ref_text(doc, &labels, *block).unwrap_or_else(|| ledger_model::captions::MISSING_REF.into()),
        })
        .collect()
}

/// The whole document as plain text: headings and paragraphs as written (fields
/// as their values), tables aligned, charts as their title, a page break as a
/// line of dashes. A blank line between blocks.
pub fn plain_text(doc: &Document, calc: &Calc) -> String {
    let mut parts: Vec<String> = Vec::new();
    for block in &doc.blocks {
        match &block.kind {
            BlockKind::Paragraph { para } => parts.push(runs_text(doc, calc, &para.runs)),
            BlockKind::Heading { level, para } => {
                let text = runs_text(doc, calc, &para.runs);
                let rule = if *level <= 1 { "=" } else { "-" };
                parts.push(format!("{text}\n{}", rule.repeat(text.chars().count().max(3))));
            }
            BlockKind::Table { table } => {
                if let Some(t) = doc.tables.get(table).filter(|t| !t.rows.is_empty() && !t.columns.is_empty()) {
                    parts.push(table_text(calc, t).trim_end().to_string());
                }
            }
            BlockKind::Chart { chart } => {
                if let Some(c) = doc.charts.get(chart) {
                    parts.push(format!("[Chart: {}]", c.title));
                }
            }
            BlockKind::Columns { left, right } => {
                for side in [left, right].into_iter().flatten() {
                    match side {
                        ledger_model::ColumnItem::Chart(id) => {
                            if let Some(c) = doc.charts.get(id) {
                                parts.push(format!("[Chart: {}]", c.title));
                            }
                        }
                        ledger_model::ColumnItem::Image(i) => parts.push(picture_text(i)),
                    }
                }
            }
            BlockKind::PageBreak => parts.push("----- page break -----".into()),
            BlockKind::SectionBreak { .. } => parts.push("===== section break =====".into()),
            BlockKind::Image { image } => parts.push(picture_text(image)),
            BlockKind::Shape { shape } => {
                if !shape.text.trim().is_empty() {
                    parts.push(shape.text.trim().to_string());
                }
            }
            BlockKind::Contents { contents } => {
                let mut s = contents.title().to_string();
                for e in ledger_model::contents::entries(doc, *contents) {
                    s.push_str(&format!("\n{}{}", "  ".repeat(e.level.saturating_sub(1) as usize), e.text));
                }
                parts.push(s);
            }
        }
    }
    let mut s = parts.join("\n\n");
    s.push('\n');
    s
}

/// A picture in plain text: its alternative text.
fn picture_text(i: &ledger_model::ImageSpec) -> String {
    if i.alt.trim().is_empty() { "[Picture]".to_string() } else { format!("[Picture: {}]", i.alt.trim()) }
}
