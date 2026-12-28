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
mod extract;
mod figures;
mod running;
pub mod fonts;
mod hit;
mod markdown;
mod pdf;
mod source;
mod styles;
mod table;
mod text;
mod window;

use std::fmt::Write as _;

use ledger_calc::Calc;
use ledger_model::{Alignment, Block, BlockKind, Document, HeaderFooter, PageSetup, Paper};

pub use compile::{Assets, BlockPos, Compiler, Layout, PageImage, Rendered, Timings, Window};
pub use source::{DocSource, Part, Piece, SourceCache, Target};
pub use hit::{BlockBox, CaretBox, ColBox, GlyphBox, Hit, LineBox, RowBox, TableBox};
pub use table::TABLE_PT;
pub use extract::{pdf_attachments, plain_text, table_csv};
pub use text::str_lit;
pub use pdf::{PdfSettings, parse_pages};
pub use markdown::{Asset, AssetSource, Markdown, markdown};
pub use figures::{Figure, chart_figure, picture_figure, shape_figure};
pub use styles::styles_source;
pub use fonts::font_files;

/// The helpers every generated document starts with.
pub const PRELUDE: &str = include_str!("prelude.typ");

/// The whole document as Typst source. `calc` must be synced with `doc`.
pub fn typst_source(doc: &Document, calc: &Calc) -> String {
    source_with(doc, calc, &Ctx::new(doc))
}

/// [`typst_source`] with the invisible Markdown marks of the PDF's text layer
/// (P10-S3).
pub fn typst_source_marked(doc: &Document, calc: &Calc) -> String {
    source_with(doc, calc, &Ctx { marks: true, ..Ctx::new(doc) })
}

fn source_with(doc: &Document, calc: &Calc, ctx: &Ctx) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str(PRELUDE);
    out.push('\n');
    let fields = running::Fields::of(doc);
    out.push_str(&page_setup_full(&doc.page, &fields, None));
    out.push_str(&styles_source(&doc.styles));
    for block in &doc.blocks {
        out.push('\n');
        out.push_str(&block_part(doc, calc, ctx, block).0);
        if let Some(rules) = running::section_rules(&block.kind, &fields, None) {
            out.push_str(&rules);
        }
    }
    out.push_str(running::END_MARK);
    out
}

/// `#set page(...)` for paper, orientation and margins.
pub fn page_setup(page: &PageSetup) -> String {
    page_setup_full(page, &running::Fields::default(), None)
}

/// The page total of a layout that cannot know it yet (P15-S2): shown as "…".
pub(crate) const UNKNOWN_TOTAL: usize = 0;

/// [`page_setup`] with the document's fields for headers and footers (P9-S6),
/// and "of y" in the footer fixed to `total` pages: a window compile (P8-S2)
/// lays out a few pages and must not count only those.
pub(crate) fn page_setup_full(page: &PageSetup, fields: &running::Fields, total: Option<usize>) -> String {
    page_rules(page, fields, total, false)
}

/// The page rules; with `reset` (a section's), what the page does not set is
/// switched off, not carried on from the section before.
pub(crate) fn page_rules(page: &PageSetup, fields: &running::Fields, total: Option<usize>, reset: bool) -> String {
    let paper = match page.paper {
        Paper::A4 => "a4",
        Paper::Letter => "us-letter",
    };
    let m = page.margins;
    let mut run = if page.running.is_rich() { running::rich(&page.running, fields, total) } else { running(&page.running, total) };
    let mut mark = running::watermark(page);
    if reset {
        for k in ["header", "footer"] {
            if !run.contains(&format!(", {k}: ")) {
                run.push_str(&format!(", {k}: none"));
            }
        }
        if mark.is_empty() {
            mark = ", background: none".into();
        }
    }
    format!(
        "#set page(paper: \"{paper}\", flipped: {}, margin: (top: {}, right: {}, bottom: {}, left: {}){run}{})\n",
        page.landscape,
        mm(m.top_mm),
        mm(m.right_mm),
        mm(m.bottom_mm),
        mm(m.left_mm),
        mark,
    )
}

/// `, header: ..., footer: ...` arguments for the page, empty when nothing is set.
/// The footer is the text on the left and "Page x of y" on the right (P4-S3).
fn running(r: &HeaderFooter, total: Option<usize>) -> String {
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
        let n = match (r.page_numbers, total) {
            (true, None) => "context [Page #counter(page).display() of #counter(page).final().first()]".to_string(),
            (true, Some(UNKNOWN_TOTAL)) => "context [Page #counter(page).display() of …]".to_string(),
            (true, Some(t)) => format!("context [Page #counter(page).display() of #({t})]"),
            (false, _) => "[]".to_string(),
        };
        let _ = write!(s, ", footer: text(size: 9pt, fill: luma(90))[#grid(columns: (1fr, auto), {l}, {n})]");
    }
    s
}

/// One block, ending with a newline.
pub fn block_source(doc: &Document, calc: &Calc, block: &Block) -> String {
    block_part(doc, calc, &Ctx::new(doc), block).0
}

/// What a block's source needs from the rest of the document: list numbers
/// (P9-S2). Built once per document.
pub(crate) struct Ctx {
    pub markers: std::collections::HashMap<ledger_model::BlockId, ledger_model::lists::Marker>,
    /// Caption labels, "Table 2" (P9-S4).
    pub labels: std::collections::HashMap<ledger_model::BlockId, String>,
    /// Add the Markdown text layer's marks (P10-S3); export only.
    pub marks: bool,
}

impl Ctx {
    pub fn new(doc: &Document) -> Self {
        Self { markers: ledger_model::lists::markers(doc), labels: ledger_model::captions::caption_labels(doc), marks: false }
    }

    /// The part of the context block `id` shows: its list marker, its caption label.
    pub fn of(&self, id: ledger_model::BlockId) -> Option<String> {
        match (self.markers.get(&id), self.labels.get(&id)) {
            (None, None) => None,
            (m, l) => Some(format!("{}|{}", m.map(|m| m.text.as_str()).unwrap_or(""), l.map(String::as_str).unwrap_or(""))),
        }
    }

    /// What a reference to `target` shows (P9-S4).
    pub fn ref_text(&self, doc: &Document, target: ledger_model::BlockId) -> String {
        ledger_model::captions::ref_text(doc, &self.labels, target).unwrap_or_else(|| ledger_model::captions::MISSING_REF.into())
    }
}

/// [`block_source`] with its source map: where each text literal starts.
pub(crate) fn block_part(doc: &Document, calc: &Calc, ctx: &Ctx, block: &Block) -> (String, Vec<Piece>) {
    let label = format!("<b{}>", block.id.0);
    let mut map = Vec::new();
    // `wrap` holds `\0` where the body goes; the map is shifted by what comes before it.
    let text_block = |wrap: String, runs: &[ledger_model::Run], map: &mut Vec<Piece>| {
        let mut body_map = Vec::new();
        let body = text::mapped_runs(doc, calc, &|t| ctx.ref_text(doc, t), block.id.0, runs, ctx.marks, &mut body_map);
        let (pre, post) = wrap.split_once('\0').expect("placeholder");
        map.extend(body_map.into_iter().map(|p| Piece { at: p.at + pre.len(), ..p }));
        format!("{pre}{body}{post} {label}")
    };
    let mut s = match &block.kind {
        BlockKind::Paragraph { para } => {
            // A caption's label goes before its text (P9-S4).
            let mut cap = match (para.caption, ctx.labels.get(&block.id)) {
                (Some(_), Some(l)) => format!("#ledger-cap({})", str_lit(l)),
                _ => String::new(),
            };
            // A template's prompt while the paragraph is empty (P9-S9).
            if let Some(p) = para.prompt() {
                cap.push_str(&format!("#ledger-prompt({})", str_lit(p)));
            }
            let par = match para.align {
                Alignment::Justify => format!("par(justify: true)[{cap}\0]"),
                _ => format!("par[{cap}\0]"),
            };
            let par = para_format(&para.format, &aligned(para.align, &par));
            let mut s = text_block(par, &para.runs, &mut map);
            // A list item: its marker in a hanging column, indented by level (P9-S2).
            if let (Some(item), Some(marker)) = (para.list, ctx.markers.get(&block.id).map(|m| m.text.as_str())) {
                let marker = if ctx.marks && item.kind == ledger_model::ListKind::Bullet { "ledger-md-bullet".to_string() } else { str_lit(marker) };
                let pre = format!("#ledger-li({}, {marker}, [", item.level.min(ledger_model::lists::MAX_LEVEL));
                for p in &mut map {
                    p.at += pre.len();
                }
                s = format!("{pre}{s}])");
            }
            match styles::para_label(para.style.as_deref()) {
                // A named style's rules select this label (P9-S1).
                Some(l) => {
                    const PRE: &str = "#block[";
                    for p in &mut map {
                        p.at += PRE.len();
                    }
                    format!("{PRE}{s}] {l}")
                }
                None => s,
            }
        }
        BlockKind::Heading { level, para } => {
            let level = level.clamp(&1, &6);
            let mark = if ctx.marks { format!("#ledger-md-o(\"{} \")", "#".repeat(usize::from(*level))) } else { String::new() };
            let h = format!("heading(level: {level})[{mark}\0]");
            text_block(aligned(para.align, &h), &para.runs, &mut map)
        }
        BlockKind::Table { table } if !calc.prints_table(*table) => String::new(),
        BlockKind::Table { table } => match doc.tables.get(table) {
            Some(t) if !t.rows.is_empty() && !t.columns.is_empty() => {
                format!("{} {label}", table::mapped_table(calc, t, block.id.0, ctx.marks, &mut map))
            }
            _ => format!("// table {} is missing or empty", table.0),
        },
        BlockKind::Chart { chart } => format!("{} {label}", chart_call(doc, calc, *chart)),
        BlockKind::Columns { left, right } => {
            let side = |c: &Option<ledger_model::ColumnItem>| match c {
                Some(ledger_model::ColumnItem::Chart(c)) => format!("[{}]", chart_call(doc, calc, *c)),
                Some(ledger_model::ColumnItem::Image(i)) => format!("[{}]", image_call(doc, i)),
                None => "[]".to_string(),
            };
            format!("#grid(columns: (1fr, 1fr), column-gutter: 5mm, {}, {}) {label}", side(left), side(right))
        }
        // The mark before the break tells the page view where the page ends (P8-S8).
        BlockKind::PageBreak => format!("#metadata((ledger: \"break\", b: {}))#pagebreak()", block.id.0),
        BlockKind::Image { image } => format!("{} {label}", aligned(image.align, &image_call(doc, image)[1..])),
        BlockKind::Contents { contents } => format!("{} {label}", contents_call(doc, *contents, &mut map)),
        // The new page rules follow in `main.typ` (P9-S6); the mark tells where the section starts.
        BlockKind::SectionBreak { .. } => format!("#metadata((ledger: \"section\", b: {})) {label}", block.id.0),
        BlockKind::Shape { shape } => format!("{} {label}", aligned(shape.align, &shape_call(shape))),
    };
    s.push('\n');
    (s, map)
}

/// `#ledger-chart(svg, alt)` for one chart, with its width when it is not the full width.
fn chart_call(doc: &Document, calc: &Calc, chart: ledger_model::ChartId) -> String {
    let pct = doc.charts.get(&chart).map_or(100, |c| c.width_pct);
    let width = if pct < 100 { format!(", pct: {pct}%") } else { String::new() };
    format!("#{}", chart_svg_call(doc, calc, chart, &width))
}

/// `ledger-chart(svg, alt<width>)`, without the leading `#`.
pub(crate) fn chart_svg_call(doc: &Document, calc: &Calc, chart: ledger_model::ChartId, width: &str) -> String {
    let (svg, title) = match doc.charts.get(&chart) {
        Some(c) => (ledger_chart::chart_svg(doc, calc, c), c.title.as_str()),
        None => (ledger_chart::message("Chart missing", ledger_chart::WIDTH, ledger_chart::HEIGHT), "missing"),
    };
    format!("ledger-chart({}, {}{width})", str_lit(&svg), str_lit(title))
}

/// `#ledger-toc(title, ((level, [text], <target>), ...))` for a contents block
/// (P9-S5); each line's text is mapped so a click leads to its block.
fn contents_call(doc: &Document, kind: ledger_model::ContentsKind, map: &mut Vec<Piece>) -> String {
    let mut s = format!("#ledger-toc({}, (", str_lit(kind.title()));
    for e in ledger_model::contents::entries(doc, kind) {
        let lit = str_lit(if e.text.is_empty() { " " } else { &e.text });
        s.push_str(&format!("({}, [#", e.level));
        map.push(Piece { at: s.len(), target: source::Target::Link { to: e.block.0 } });
        s.push_str(&format!("{lit}], <b{}>), ", e.block.0));
    }
    s.push_str("))");
    s
}

/// `#ledger-image(path, alt, pct)` for a picture (P9-S3); a missing file shows a grey box.
fn image_call(doc: &Document, i: &ledger_model::ImageSpec) -> String {
    if !doc.media.contains_key(&i.media) {
        return format!("#ledger-missing({})", str_lit(&i.media));
    }
    format!("#ledger-image({}, {}, pct: {}%)", str_lit(&media_path(&i.media)), str_lit(&i.alt), i.width_pct.clamp(5, 100))
}

/// `ledger-shape(...)` for a shape (P9-S11), without the leading `#`.
pub(crate) fn shape_call(s: &ledger_model::ShapeSpec) -> String {
    let colour = |c: Option<ledger_model::Rgb>| c.map_or("none".to_string(), |c| format!("rgb(\"#{}\")", c.hex()));
    format!(
        "ledger-shape({}, {}, {}mm, {}, {}, {})",
        str_lit(s.kind.slug()),
        s.width_pct.clamp(5, 100),
        s.height_mm.clamp(5, ledger_model::ShapeSpec::MAX_HEIGHT_MM),
        colour(s.fill),
        colour(s.outline),
        str_lit(&s.text)
    )
}

/// Where a picture file is found when compiling: `media/<name>`.
pub fn media_path(name: &str) -> String {
    format!("media/{name}")
}

/// `#expr`, wrapped in `align` when centred or right-aligned.
/// Direct paragraph formatting (P9-S10) around a paragraph's markup: line
/// spacing and first-line indent as `par` rules, space, indent, shading and
/// border as a block.
fn para_format(f: &ledger_model::ParaFormat, markup: &str) -> String {
    if f.is_default() {
        return markup.to_string();
    }
    let mut rules = String::new();
    if let Some(pct) = f.line_pct {
        // Typst's single spacing is a 0.65em gap between lines of about 1em.
        rules.push_str(&format!("#set par(leading: {}em);", num(0.65 + (f32::from(pct) / 100.0 - 1.0) * 1.15)));
    }
    if let Some(m) = f.first_mm {
        rules.push_str(&format!("#set par(first-line-indent: (amount: {}mm, all: true));", m));
    }
    let mut args = vec!["width: 100%".to_string()];
    if let Some(b) = f.before_pt {
        args.push(format!("above: {b}pt"));
    }
    if let Some(a) = f.after_pt {
        args.push(format!("below: {a}pt"));
    }
    if let Some(c) = f.shading {
        args.push(format!("fill: rgb(\"#{}\")", c.hex()));
    }
    if f.border {
        args.push("stroke: 0.5pt + luma(90)".into());
    }
    if f.shading.is_some() || f.border {
        args.push("inset: 4pt".into());
    }
    let body = match f.indent_mm {
        Some(m) => format!("#pad(left: {m}mm)[{rules}{markup}]"),
        None => format!("{rules}{markup}"),
    };
    format!("#block({})[{body}]", args.join(", "))
}

pub(crate) fn aligned(align: Alignment, expr: &str) -> String {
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
