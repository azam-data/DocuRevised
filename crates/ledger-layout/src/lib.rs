//! Pages for Ledger: the document written as Typst source (P4-S1).
//!
//! [`typst_source`] turns every block into Typst: page setup, headings and
//! paragraphs with styled runs and live fields, tables through the prelude's
//! `ledger-table` helper (fit-to-content or weighted widths, repeated header
//! rows, merged header cells, borders, shading, unit caption), charts as
//! SVG from `ledger-chart` (P5-S1) and page breaks. Every value arrives already formatted by
//! `ledger_calc::show`, the same functions the editor uses, so screen and print
//! agree. All text goes into Typst as string literals, so nothing the user
//! types is read as Typst markup. Each block carries a label `<b{id}>` so the
//! preview can find it (P4-S2).
//!
//! Compiling the source is not done here yet; the preview pane brings Typst in.

pub mod bench;
mod compile;
mod table;
mod text;

use std::fmt::Write as _;

use ledger_calc::Calc;
use ledger_model::{Alignment, Block, BlockKind, Document, HeaderFooter, PageSetup, Paper};

pub use compile::{Assets, BlockPos, Compiler, PageImage, Rendered, Timings};
pub use text::str_lit;

/// The helpers every generated document starts with.
pub const PRELUDE: &str = include_str!("prelude.typ");

/// The whole document as Typst source. `calc` must be synced with `doc`.
pub fn typst_source(doc: &Document, calc: &Calc) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str(PRELUDE);
    out.push('\n');
    out.push_str(&page_setup(&doc.page));
    for block in &doc.blocks {
        out.push('\n');
        out.push_str(&block_source(doc, calc, block));
    }
    out
}

/// `#set page(...)` for paper, orientation and margins.
pub fn page_setup(page: &PageSetup) -> String {
    let paper = match page.paper {
        Paper::A4 => "a4",
        Paper::Letter => "us-letter",
    };
    let m = page.margins;
    format!(
        "#set page(paper: \"{paper}\", flipped: {}, margin: (top: {}, right: {}, bottom: {}, left: {}){})\n",
        page.landscape,
        mm(m.top_mm),
        mm(m.right_mm),
        mm(m.bottom_mm),
        mm(m.left_mm),
        running(&page.running),
    )
}

/// `, header: ..., footer: ...` arguments for the page, empty when nothing is set.
/// The footer is the text on the left and "Page x of y" on the right (P4-S3).
fn running(r: &HeaderFooter) -> String {
    let mut s = String::new();
    if !r.header.trim().is_empty() {
        let text = format!("text(size: 9pt, fill: luma(90))[#{}]", str_lit(&r.header));
        if r.first_page_different {
            let _ = write!(s, ", header: context if counter(page).get().first() > 1 {{ {text} }}");
        } else {
            let _ = write!(s, ", header: {text}");
        }
    }
    let left = r.footer.trim();
    if !left.is_empty() || r.page_numbers {
        let l = if left.is_empty() { "[]".to_string() } else { format!("[#{}]", str_lit(&r.footer)) };
        let n = if r.page_numbers {
            "context [Page #counter(page).display() of #counter(page).final().first()]"
        } else {
            "[]"
        };
        let _ = write!(s, ", footer: text(size: 9pt, fill: luma(90))[#grid(columns: (1fr, auto), {l}, {n})]");
    }
    s
}

/// One block, ending with a newline.
pub fn block_source(doc: &Document, calc: &Calc, block: &Block) -> String {
    let label = format!("<b{}>", block.id.0);
    let mut s = match &block.kind {
        BlockKind::Paragraph { para } => {
            let body = text::runs(doc, calc, &para.runs);
            let par = match para.align {
                Alignment::Justify => format!("par(justify: true)[{body}]"),
                _ => format!("par[{body}]"),
            };
            format!("{} {label}", aligned(para.align, &par))
        }
        BlockKind::Heading { level, para } => {
            let body = text::runs(doc, calc, &para.runs);
            let h = format!("heading(level: {})[{body}]", level.clamp(&1, &6));
            format!("{} {label}", aligned(para.align, &h))
        }
        BlockKind::Table { table } => match doc.tables.get(table) {
            Some(t) if !t.rows.is_empty() && !t.columns.is_empty() => format!("{} {label}", table::table(calc, t)),
            _ => format!("// table {} is missing or empty", table.0),
        },
        BlockKind::Chart { chart } => format!("{} {label}", chart_call(doc, calc, *chart)),
        BlockKind::Columns { left, right } => {
            let side = |c: &Option<ledger_model::ChartId>| match c {
                Some(c) => format!("[{}]", chart_call(doc, calc, *c)),
                None => "[]".to_string(),
            };
            format!("#grid(columns: (1fr, 1fr), column-gutter: 5mm, {}, {}) {label}", side(left), side(right))
        }
        BlockKind::PageBreak => "#pagebreak()".into(),
    };
    s.push('\n');
    s
}

/// `#ledger-chart(svg, alt)` for one chart, with its width when it is not the full width.
fn chart_call(doc: &Document, calc: &Calc, chart: ledger_model::ChartId) -> String {
    let (svg, title, pct) = match doc.charts.get(&chart) {
        Some(c) => (ledger_chart::chart_svg(doc, calc, c), c.title.as_str(), c.width_pct),
        None => (ledger_chart::message("Chart missing", ledger_chart::WIDTH, ledger_chart::HEIGHT), "missing", 100),
    };
    let width = if pct < 100 { format!(", pct: {pct}%") } else { String::new() };
    format!("#ledger-chart({}, {}{width})", str_lit(&svg), str_lit(title))
}

/// `#expr`, wrapped in `align` when centred or right-aligned.
fn aligned(align: Alignment, expr: &str) -> String {
    match align {
        Alignment::Center => format!("#align(center, {expr})"),
        Alignment::Right => format!("#align(right, {expr})"),
        Alignment::Left | Alignment::Justify => format!("#{expr}"),
    }
}

/// A length in millimetres, without trailing zeros: `20mm`, `12.5mm`.
fn mm(v: f32) -> String {
    format!("{}mm", num(v))
}

/// A number with at most two decimals and no trailing zeros.
pub(crate) fn num(v: f32) -> String {
    let mut s = String::new();
    write!(s, "{:.2}", v).unwrap();
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
