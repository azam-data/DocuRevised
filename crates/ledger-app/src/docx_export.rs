//! Export Word (P6-S3): the document as a .docx with native Word tables (shown values,
//! column widths from weights) and charts as PNG pictures. No egui, so it is testable
//! without a window.

use std::path::Path;

use docx_rs::{
    AlignmentType, BreakType, Docx, PageMargin, Paragraph, Pic, Run, RunFonts, Style, StyleType, Table, TableAlignmentType,
    TableBorder, TableBorderPosition, BorderType, TableBorders, TableCell, TableRow,
    WidthType,
};
use ledger_calc::{Calc, show};
use ledger_chart::{HEIGHT, WIDTH};
use ledger_model::{
    Alignment, BlockKind, ChartId, Document, HAlign, Run as ModelRun, Shading, Table as ModelTable,
    Borders as ModelBorders,
};

const TWIPS_PER_MM: f32 = 56.692_9;
const EMU_PER_TWIP: u32 = 635;
/// The table font size when a table has none of its own, as in the editor and the PDF.
const TABLE_PT: f32 = 10.0;
const FONT: &str = "Libertinus Serif";
const BODY_HALF_PT: usize = 22;
const HEADER_FILL: &str = "E7E6E6";
const TOTAL_FILL: &str = "D6D6D6";
const BAND_FILL: &str = "F2F2F2";
const ERROR_COLOR: &str = "C00000";

fn twips(mm: f32) -> i32 {
    (mm * TWIPS_PER_MM).round() as i32
}

fn jc(a: Alignment) -> AlignmentType {
    match a {
        Alignment::Left => AlignmentType::Left,
        Alignment::Center => AlignmentType::Center,
        Alignment::Right => AlignmentType::Right,
        Alignment::Justify => AlignmentType::Both,
    }
}

/// Render `svg` to PNG bytes `px_width` pixels wide. `None` if it does not parse.
fn svg_png(svg: &str, px_width: u32) -> Option<Vec<u8>> {
    let img = crate::chart_view::rasterize(svg, px_width)?;
    let mut pm = resvg::tiny_skia::Pixmap::new(img.size[0] as u32, img.size[1] as u32)?;
    // `rasterize` gives premultiplied RGBA; copy back, then paint onto white so the picture
    // does not depend on the page colour.
    let mut white = resvg::tiny_skia::Pixmap::new(pm.width(), pm.height())?;
    white.fill(resvg::tiny_skia::Color::WHITE);
    for (dst, src) in pm.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(img.pixels.iter()) {
        dst.copy_from_slice(&[src.r(), src.g(), src.b(), src.a()]);
    }
    white.draw_pixmap(0, 0, pm.as_ref(), &resvg::tiny_skia::PixmapPaint::default(), Default::default(), None);
    white.encode_png().ok()
}

/// Write `doc` to `path` (through a temp file). `calc` must be synced with `doc`.
/// Returns the number of blocks written. The error is one line for the status bar.
pub fn export_docx(doc: &Document, calc: &Calc, path: &Path) -> Result<usize, String> {
    let text_w = twips(doc.page.text_width_mm());
    let (pw, ph) = doc.page.page_size_mm();
    let m = doc.page.margins;
    let mut d = Docx::new()
        .default_fonts(RunFonts::new().ascii(FONT).hi_ansi(FONT).east_asia(FONT).cs(FONT))
        .default_size(BODY_HALF_PT)
        .page_size(twips(pw) as u32, twips(ph) as u32)
        .page_margin(
            PageMargin::new().top(twips(m.top_mm)).bottom(twips(m.bottom_mm)).left(twips(m.left_mm)).right(twips(m.right_mm)),
        );
    for (id, name, half_pt) in [("Heading1", "heading 1", 32), ("Heading2", "heading 2", 28), ("Heading3", "heading 3", 24)] {
        d = d.add_style(Style::new(id, StyleType::Paragraph).name(name).bold().size(half_pt));
    }
    for level in 4..=6 {
        d = d.add_style(Style::new(format!("Heading{level}"), StyleType::Paragraph).name(format!("heading {level}")).bold().size(BODY_HALF_PT));
    }
    // No title paragraph: the document name is not content (the PDF never prints it, and
    // Word showed "Untitled" above the text).
    for block in &doc.blocks {
        match &block.kind {
            BlockKind::Paragraph { para } => d = d.add_paragraph(paragraph(doc, calc, &para.runs, para.align, None)),
            BlockKind::Heading { level, para } => {
                let style = format!("Heading{}", level.clamp(&1, &6));
                d = d.add_paragraph(paragraph(doc, calc, &para.runs, para.align, Some(&style)));
            }
            BlockKind::Table { table } => {
                if let Some(t) = doc.tables.get(table).filter(|t| !t.rows.is_empty() && !t.columns.is_empty()) {
                    if let Some(unit) = &t.style.unit {
                        let run = Run::new().add_text(unit.clone()).italic().size(18);
                        d = d.add_paragraph(Paragraph::new().align(AlignmentType::Right).add_run(run));
                    }
                    d = d.add_table(word_table(calc, t, text_w));
                    d = d.add_paragraph(Paragraph::new());
                }
            }
            BlockKind::Chart { chart } => d = d.add_paragraph(chart_paragraph(doc, calc, *chart, text_w)),
            BlockKind::Columns { left, right } => {
                let half = (text_w - 240) / 2;
                let cell = |c: &Option<ChartId>| {
                    let p = match c {
                        Some(c) => chart_paragraph(doc, calc, *c, half),
                        None => Paragraph::new(),
                    };
                    TableCell::new().add_paragraph(p).width(half as usize, WidthType::Dxa)
                };
                let t = Table::new(vec![TableRow::new(vec![cell(left), cell(right)])])
                    .set_grid(vec![half as usize, half as usize])
                    .set_borders(TableBorders::with_empty());
                d = d.add_table(t).add_paragraph(Paragraph::new());
            }
            BlockKind::PageBreak => {}
        }
        if matches!(block.kind, BlockKind::PageBreak) {
            d = d.add_paragraph(Paragraph::new().add_run(Run::new().add_break(BreakType::Page)));
        }
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let file = std::fs::File::create(&tmp).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    d.build().pack(file).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not write the Word file: {e}")
    })?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not write {}: {e}", path.display())
    })?;
    Ok(doc.blocks.len())
}

fn paragraph(doc: &Document, calc: &Calc, runs: &[ModelRun], align: Alignment, style: Option<&str>) -> Paragraph {
    let mut p = Paragraph::new().align(jc(align));
    if let Some(s) = style {
        p = p.style(s);
    }
    for run in runs {
        match run {
            ModelRun::Text { text, style } => {
                for (i, line) in text.split('\n').enumerate() {
                    let mut r = Run::new();
                    if i > 0 {
                        r = r.add_break(BreakType::TextWrapping);
                    }
                    r = r.add_text(line);
                    if style.bold {
                        r = r.bold();
                    }
                    if style.italic {
                        r = r.italic();
                    }
                    if style.underline {
                        r = r.underline("single");
                    }
                    p = p.add_run(r);
                }
            }
            ModelRun::Field { table, row, col } => {
                p = p.add_run(Run::new().add_text(show::field_text(doc, calc, *table, *row, *col)));
            }
        }
    }
    p
}

fn chart_paragraph(doc: &Document, calc: &Calc, chart: ChartId, avail_twips: i32) -> Paragraph {
    let Some(c) = doc.charts.get(&chart) else { return Paragraph::new().add_run(Run::new().add_text("[chart missing]")) };
    let svg = ledger_chart::chart_svg(doc, calc, c);
    let w = (avail_twips.max(1) as u32) * u32::from(c.width_pct) / 100;
    let h = (f64::from(w) * HEIGHT / WIDTH) as u32;
    // 4 pixels per twip-ish: render at roughly 200 dpi (1 twip = 1/1440 inch).
    let px = (w as f32 * 200.0 / 1440.0).round() as u32;
    let p = Paragraph::new().align(AlignmentType::Center);
    match svg_png(&svg, px.clamp(64, 2400)) {
        Some(png) => p.add_run(Run::new().add_image(Pic::new(&png).size(w * EMU_PER_TWIP, h * EMU_PER_TWIP))),
        None => p.add_run(Run::new().add_text(format!("[chart: {}]", c.title))),
    }
}

fn word_table(calc: &Calc, t: &ModelTable, text_w: i32) -> Table {
    let spans = t.merged_spans();
    let given: Vec<u32> = t.columns.iter().filter_map(|c| c.weight).collect();
    let fallback = if given.is_empty() { 1.0 } else { given.iter().sum::<u32>() as f32 / given.len() as f32 };
    let weights: Vec<f32> = t.columns.iter().map(|c| c.weight.map_or(fallback, |w| w as f32).max(0.1)).collect();
    let total: f32 = weights.iter().sum();
    let grid: Vec<usize> = weights.iter().map(|w| (w / total * text_w as f32).floor() as usize).collect();
    let half_pt = (t.style.font_pt.unwrap_or(TABLE_PT) * 2.0).round() as usize;
    let header = t.header_rows as usize;
    let mut rows = vec![];
    for (r, &row) in t.rows.iter().enumerate() {
        let mut cells = vec![];
        let mut c = 0;
        while c < t.columns.len() {
            let col = &t.columns[c];
            let span = spans.iter().find(|&&(mr, a, b)| mr == r && (a..=b).contains(&c));
            let n = span.map_or(1, |&(_, a, b)| b - a + 1);
            let (text, align, error) = match t.cell(row, col.id) {
                Some(cell) => (
                    show::shown(calc, t, row, col.id, &cell.input),
                    show::cell_align(calc, t, r, c, &cell.input, n > 1),
                    show::is_error(calc, t.id, row, col.id),
                ),
                None => (String::new(), HAlign::Left, false),
            };
            let al = match align {
                HAlign::Left => AlignmentType::Left,
                HAlign::Center => AlignmentType::Center,
                HAlign::Right => AlignmentType::Right,
            };
            let mut run = Run::new().add_text(text).size(half_pt);
            let total = t.style.is_total(t.rows.len(), t.columns.len(), r, c + n - 1);
            if r < header || total {
                run = run.bold();
            }
            if error {
                run = run.color(ERROR_COLOR);
            }
            let width: usize = grid[c..c + n].iter().sum();
            let mut cell = TableCell::new()
                .add_paragraph(Paragraph::new().align(al).add_run(run))
                .width(width, WidthType::Dxa);
            if n > 1 {
                cell = cell.grid_span(n);
            }
            let fill = if total { Some(TOTAL_FILL) } else { match t.style.shading {
                Shading::Header if r < header => Some(HEADER_FILL),
                Shading::Banded if r < header => Some(HEADER_FILL),
                Shading::Banded if (r - header.min(r)) % 2 == 1 => Some(BAND_FILL),
                _ => None,
            } };
            if let Some(f) = fill {
                cell = cell.shading(docx_rs::Shading::new().shd_type(docx_rs::ShdType::Clear).fill(f));
            }
            cells.push(cell);
            c += n;
        }
        rows.push(TableRow::new(cells));
    }
    let line = |pos| TableBorder::new(pos).border_type(BorderType::Single).size(4).color("808080");
    let none = |pos| TableBorder::new(pos).border_type(BorderType::Nil);
    let borders = match t.style.borders {
        ModelBorders::Grid => TableBorders::new(),
        ModelBorders::None => TableBorders::with_empty(),
        ModelBorders::Rows => TableBorders::with_empty()
            .set(line(TableBorderPosition::Top))
            .set(line(TableBorderPosition::Bottom))
            .set(line(TableBorderPosition::InsideH)),
        ModelBorders::Outline => TableBorders::with_empty()
            .set(line(TableBorderPosition::Top))
            .set(line(TableBorderPosition::Bottom))
            .set(line(TableBorderPosition::Left))
            .set(line(TableBorderPosition::Right))
            .set(none(TableBorderPosition::InsideH))
            .set(none(TableBorderPosition::InsideV)),
    };
    Table::new(rows).set_grid(grid).set_borders(borders).align(TableAlignmentType::Center)
}
