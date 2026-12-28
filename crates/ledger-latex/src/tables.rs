//! A table as `longtblr` (tabularray): columns as wide as Typst measured
//! them, header rows repeated, merged header cells, fills and edge lines.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ledger_calc::show;
use ledger_model::{Borders, CellBorders, HAlign, LineStyle, Rgb, Shading, Table};

use crate::escape::escape;
use crate::num;
use crate::preamble::LEADING;
use crate::text::Ctx;

/// What Typst made of a table: column widths and cell padding, in points.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Measured {
    pub cols: Vec<f32>,
    pub inset_x: f32,
}

/// Lines as the prelude draws them.
const LINE: &str = "0.5bp, lc969696";
const HEAVY: &str = "0.9bp, lc5A5A5A";
const FRAME: Rgb = Rgb(0x96, 0x96, 0x96);
const HEAVY_INK: Rgb = Rgb(0x5A, 0x5A, 0x5A);

/// Error and check colours, as the prelude's.
const ERROR: Rgb = Rgb(0xBE, 0x1E, 0x1E);
const OK: Rgb = Rgb(0x14, 0x82, 0x3C);

fn color_name(used: &mut BTreeSet<String>, c: Rgb) -> String {
    used.insert(c.hex());
    format!("lc{}", c.hex())
}

fn line_spec(used: &mut BTreeSet<String>, e: ledger_model::Edge) -> String {
    let dash = match e.style {
        LineStyle::Dashed => "dashed, ",
        LineStyle::Dotted => "dotted, ",
        _ => "",
    };
    format!("{dash}{}bp, {}", num(e.points().max(0.25)), color_name(used, e.color))
}

/// `hline{row}={col}{...}` and `vline{col}={row}{...}` for one cell's own
/// lines; rows and columns count from 1.
fn edge_lines(used: &mut BTreeSet<String>, b: &CellBorders, r: usize, c: usize, last_col: usize, out: &mut Vec<String>) {
    let horizontal = [(b.top, r), (b.bottom, r + 1)];
    for (edge, line) in horizontal {
        let Some(e) = edge else { continue };
        let cols = if last_col > c { format!("{c}-{last_col}") } else { c.to_string() };
        if e.style == LineStyle::Double {
            out.push(format!("hline{{{line}}} = {{1}}{{{cols}}}{{{}}}", line_spec(used, e)));
            out.push(format!("hline{{{line}}} = {{2}}{{{cols}}}{{{}}}", line_spec(used, e)));
        } else {
            out.push(format!("hline{{{line}}} = {{{cols}}}{{{}}}", line_spec(used, e)));
        }
    }
    for (edge, line) in [(b.left, c), (b.right, last_col + 1)] {
        if let Some(e) = edge {
            out.push(format!("vline{{{line}}} = {{{r}}}{{{}}}", line_spec(used, e)));
        }
    }
}

/// The table's lines: borders, the heavy line under the header and the totals.
fn frame_lines(t: &Table, nrows: usize, header: usize, used: &mut BTreeSet<String>) -> Vec<String> {
    let n = t.columns.len();
    color_name(used, FRAME);
    color_name(used, HEAVY_INK);
    let mut out = Vec::new();
    match t.style.borders {
        Borders::Grid => out.extend([format!("hlines = {{{LINE}}}"), format!("vlines = {{{LINE}}}")]),
        Borders::Rows => out.push(format!("hlines = {{{LINE}}}")),
        Borders::Outline => out.extend([
            format!("hline{{1,{}}} = {{{LINE}}}", nrows + 1),
            format!("vline{{1,{}}} = {{{LINE}}}", n + 1),
        ]),
        Borders::None => {}
    }
    if header > 0 && header < nrows && t.style.borders != Borders::None {
        out.push(format!("hline{{{}}} = {{{HEAVY}}}", header + 1));
    }
    if t.style.total_row && nrows > 1 {
        out.push(format!("hline{{{nrows}}} = {{{HEAVY}}}"));
    }
    if t.style.total_col && n > 1 {
        out.push(format!("vline{{{n}}} = {{{HEAVY}}}"));
    }
    out
}

/// The whole table, or nothing when it has no rows to print.
pub(crate) fn table(cx: &Ctx, t: &Table, measured: Option<&Measured>) -> String {
    let calc = cx.calc;
    let spans = t.merged_spans();
    let n = t.columns.len();
    let rows: Vec<(usize, ledger_model::RowId)> =
        t.rows.iter().copied().enumerate().filter(|(_, r)| calc.prints_row(t.id, *r)).collect();
    if n == 0 || rows.is_empty() {
        return String::new();
    }
    let header = (t.header_rows as usize).min(rows.len());
    let inset = measured.map_or(0.75 * t.style.font_pt.unwrap_or(ledger_layout::TABLE_PT), |m| m.inset_x);
    // Typst shrinks a fitted table's font; the padding follows it.
    let size = inset / 0.75;
    let mut used = BTreeSet::new();
    let colspec: Vec<String> = match measured {
        // A fitted column is exactly as wide as its longest text, so the text
        // keeps that width and the padding gives room for the rules.
        Some(m) if m.cols.len() == n => m.cols.iter().map(|w| format!("Q[l,wd={}bp]", num((w - 2.0 * inset + 0.2).max(1.0)))).collect(),
        _ => t.columns.iter().map(|c| c.weight.map_or("X[l]".to_string(), |w| format!("X[{w},l]"))).collect(),
    };
    let mut lines = frame_lines(t, rows.len(), header, &mut used);
    let mut body = String::new();
    for (shown, &(r, row)) in rows.iter().enumerate() {
        let mut cells = Vec::with_capacity(n);
        for (c, col) in t.columns.iter().enumerate() {
            let span = spans.iter().find(|&&(mr, a, b)| mr == r && (a..=b).contains(&c));
            if span.is_some_and(|&(_, a, _)| a != c) {
                cells.push(String::new());
                continue;
            }
            let span = span.map_or(1, |&(_, a, b)| b - a + 1);
            let text = show::cell_shown(calc, t, row, col.id);
            let align = show::cell_align(calc, t, r, c, show::input_of(t, row, col.id), span > 1);
            let cell = t.cell(row, col.id);
            let rule = calc.look(t.id, row, col.id);
            let total_row = t.style.total_row && rows.len() > 1 && shown + 1 == rows.len();
            let total_col = t.style.total_col && n > 1 && c + 1 == n;
            let fill = rule.fill.or(cell.and_then(|x| x.fill)).or_else(|| {
                if total_row || total_col {
                    Some(Rgb(214, 214, 214))
                } else if t.style.shading != Shading::None && shown < header {
                    Some(Rgb(232, 232, 232))
                } else if t.style.shading == Shading::Banded && shown >= header && (shown - header) % 2 == 1 {
                    Some(Rgb(246, 246, 246))
                } else {
                    None
                }
            });
            let ink = match show::flag(calc, t, row, col.id) {
                show::Flag::Red => Some(ERROR),
                show::Flag::Green => Some(OK),
                show::Flag::None => rule.text,
            };
            let mut spec = Vec::new();
            match align {
                HAlign::Left => {}
                HAlign::Center => spec.push("halign=c".to_string()),
                HAlign::Right => spec.push("halign=r".to_string()),
            }
            if let Some(f) = fill {
                spec.push(format!("bg={}", color_name(&mut used, f)));
            }
            if let Some(f) = ink {
                spec.push(format!("fg={}", color_name(&mut used, f)));
            }
            if total_row || total_col {
                spec.push("font=\\bfseries".to_string());
            }
            let mut content = escape(&text);
            // A number never wraps, as on the Ledger page.
            if align == HAlign::Right && !content.is_empty() {
                content = format!("\\mbox{{{content}}}");
            }
            let set = if span > 1 {
                format!("\\SetCell[c={span}]{{{}}} ", if spec.is_empty() { "l".to_string() } else { spec.join(", ") })
            } else if spec.is_empty() {
                String::new()
            } else {
                format!("\\SetCell{{{}}} ", spec.join(", "))
            };
            cells.push(format!("{set}{content}"));
            if let Some(x) = cell {
                edge_lines(&mut used, &x.borders, shown + 1, c + 1, c + span, &mut lines);
            }
        }
        let _ = writeln!(body, "  {} \\\\", cells.join(" & "));
    }
    let mut out = String::new();
    for c in &used {
        let _ = writeln!(out, "\\definecolor{{lc{c}}}{{HTML}}{{{c}}}");
    }
    if let Some(unit) = t.style.caption_in(calc.doc_unit()) {
        let _ = writeln!(out, "{{\\raggedleft\\fontsize{{{}bp}}{{{}bp}}\\selectfont\\color[HTML]{{8C8C8C}}{}\\par}}\\nopagebreak", num(0.9 * size), num(0.9 * size * LEADING), escape(&unit));
    }
    let mut inner = vec![
        format!("colspec = {{{}}}", colspec.join("")),
        format!("leftsep = {0}bp, rightsep = {0}bp", num((inset - 0.7).max(0.5))),
        format!("rowsep = {}bp", num(0.35 * size)),
    ];
    if header > 0 {
        inner.push(format!("rowhead = {header}"));
    }
    inner.extend(lines);
    let _ = write!(
        out,
        "{{\\fontsize{{{}bp}}{{{}bp}}\\selectfont\n\\begin{{longtblr}}[entry=none, label=none]{{\n  {},\n}}\n{body}\\end{{longtblr}}}}",
        num(size),
        num(size * LEADING),
        inner.join(",\n  "),
    );
    out
}
