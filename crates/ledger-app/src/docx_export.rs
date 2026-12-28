//! Export Word (P6-S3): the document as a .docx with native Word tables (shown values,
//! column widths from weights) and charts as PNG pictures. No egui, so it is testable
//! without a window.

use std::path::Path;

use docx_rs::{
    AlignmentType, BreakType, Docx, PageMargin, Paragraph, Pic, Run, Style, StyleType, Table, TableAlignmentType,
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
const BODY_HALF_PT: usize = 22;
const HEADER_FILL: &str = "E7E6E6";
const TOTAL_FILL: &str = "D6D6D6";
const BAND_FILL: &str = "F2F2F2";
const ERROR_COLOR: &str = "C00000";

use crate::docx_comments::DocxComments;
use ledger_model::comments::CellAnchor;

fn twips(mm: f32) -> i32 {
    (mm * TWIPS_PER_MM).round() as i32
}

pub(crate) fn jc(a: Alignment) -> AlignmentType {
    match a {
        Alignment::Left => AlignmentType::Left,
        Alignment::Center => AlignmentType::Center,
        Alignment::Right => AlignmentType::Right,
        Alignment::Justify => AlignmentType::Both,
    }
}

/// Render `svg` to PNG bytes `px_width` pixels wide. `None` if it does not parse.
pub(crate) fn svg_png(svg: &str, px_width: u32) -> Option<Vec<u8>> {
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
    // Tracked changes go out as Word's own revisions (P18-S3).
    let marked = doc.review.as_ref().is_some_and(|r| !r.is_clean()).then(|| ledger_model::review::markup(doc));
    let doc = marked.as_ref().unwrap_or(doc);
    let text_w = twips(doc.page.text_width_mm());
    // The document's own setup ends the last section (P9-S6): with section
    // breaks, that is the last break's setup.
    let last = doc.blocks.iter().rev().find_map(|b| match &b.kind {
        BlockKind::SectionBreak { page, .. } => Some(&**page),
        _ => None,
    });
    let (pw, ph) = last.unwrap_or(&doc.page).page_size_mm();
    let m = last.unwrap_or(&doc.page).margins;
    let d = Docx::new()
        .page_size(twips(pw) as u32, twips(ph) as u32)
        .page_margin(
            PageMargin::new().top(twips(m.top_mm)).bottom(twips(m.bottom_mm)).left(twips(m.left_mm)).right(twips(m.right_mm)),
        );
    let d = crate::docx_styles::add_styles(d, &doc.styles);
    let (mut d, markers) = crate::docx_lists::add_numberings(d, doc);
    for level in 4..=6 {
        d = d.add_style(Style::new(format!("Heading{level}"), StyleType::Paragraph).name(format!("heading {level}")).bold().size(BODY_HALF_PT));
    }
    d = crate::docx_running::add_running(d, doc, text_w);
    // The setup of the section a break ends, and the page it restarts at.
    let mut section: (&ledger_model::PageSetup, Option<u32>) = (&doc.page, None);
    // No title paragraph: the document name is not content (the PDF never prints it, and
    // Word showed "Untitled" above the text).
    let labels = ledger_model::captions::caption_labels(doc);
    let notes = DocxComments::of(doc);
    for block in &doc.blocks {
        match &block.kind {
            BlockKind::Paragraph { para } => {
                let style = para.style.as_deref().filter(|s| *s != ledger_model::NORMAL).map(crate::docx_styles::style_id);
                let mut p = para_start(para.align, style.as_deref());
                if let (Some(k), Some(l)) = (para.caption, labels.get(&block.id)) {
                    p = crate::docx_captions::caption_head(p, block.id, k, l);
                }
                let mut p = crate::docx_format::para(add_runs(p, doc, calc, &labels, (block.id, &notes), &para.runs), &para.format);
                if let Some(item) = para.list {
                    p = crate::docx_lists::list_paragraph(p, item, markers.get(&block.id));
                }
                d = d.add_paragraph(p)
            }
            BlockKind::Heading { level, para } => {
                let style = format!("Heading{}", level.clamp(&1, &6));
                let p = crate::docx_captions::bookmarked(para_start(para.align, Some(&style)), block.id, |p| add_runs(p, doc, calc, &labels, (block.id, &notes), &para.runs));
                d = d.add_paragraph(p);
            }
            BlockKind::Table { table } if calc.prints_table(*table) => {
                if let Some(t) = doc.tables.get(table).filter(|t| !t.rows.is_empty() && !t.columns.is_empty()) {
                    if let Some(unit) = t.style.caption_in(calc.doc_unit()) {
                        let run = Run::new().add_text(unit).italic().size(18);
                        d = d.add_paragraph(Paragraph::new().align(AlignmentType::Right).add_run(run));
                    }
                    d = d.add_table(word_table(doc, calc, t, text_w, &notes));
                    d = d.add_paragraph(Paragraph::new());
                }
            }
            BlockKind::Table { .. } => {
            }
            BlockKind::Chart { chart } => d = d.add_paragraph(chart_paragraph(doc, calc, *chart, text_w)),
            BlockKind::Columns { left, right } => {
                let half = (text_w - 240) / 2;
                let cell = |c: &Option<ledger_model::ColumnItem>| {
                    let p = match c {
                        Some(ledger_model::ColumnItem::Chart(c)) => chart_paragraph(doc, calc, *c, half),
                        Some(ledger_model::ColumnItem::Image(i)) => crate::docx_images::image_paragraph(doc, i, half),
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
            BlockKind::SectionBreak { page, restart_at } => {
                let ends = crate::docx_running::section(section.0, section.1);
                d = d.add_paragraph(Paragraph::new().section_property(ends));
                section = (page, *restart_at);
            }
            BlockKind::Image { image } => d = d.add_paragraph(crate::docx_images::image_paragraph(doc, image, text_w)),
            BlockKind::Shape { shape } => d = d.add_paragraph(crate::docx_images::shape_paragraph(shape, text_w)),
            BlockKind::Contents { contents } => d = crate::docx_captions::add_contents(d, doc, *contents),
        }
        if matches!(block.kind, BlockKind::PageBreak) {
            d = d.add_paragraph(Paragraph::new().add_run(Run::new().add_break(BreakType::Page)));
        }
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    if let Some(n) = section.1 {
        d = d.page_num_type(docx_rs::PageNumType::new().start(n));
    }
    if section.0.landscape {
        d = d.page_orient(docx_rs::PageOrientationType::Landscape);
    }
    let file = std::fs::File::create(&tmp).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    let packed = match doc.page.watermark.trim() {
        "" => d.build().pack(file).map_err(|e| e.to_string()),
        mark => crate::docx_watermark::pack(d, mark, file),
    };
    packed.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not write the Word file: {e}")
    })?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not write {}: {e}", path.display())
    })?;
    Ok(doc.blocks.len())
}

fn para_start(align: Alignment, style: Option<&str>) -> Paragraph {
    let p = Paragraph::new().align(jc(align));
    match style {
        Some(s) => p.style(s),
        None => p,
    }
}

fn add_runs(
    mut p: Paragraph,
    doc: &Document,
    calc: &Calc,
    labels: &std::collections::HashMap<ledger_model::BlockId, String>,
    (block, notes): (ledger_model::BlockId, &DocxComments),
    runs: &[ModelRun],
) -> Paragraph {
    let mut at = 0;
    for run in runs {
        p = notes.open(p, block, at);
        at += match run {
            ModelRun::Text { text, .. } => text.chars().count(),
            _ => 1,
        };
        match run {
            ModelRun::Text { text, style } => {
                for (i, line) in text.split(['\n', '\u{2028}']).enumerate() {
                    let mut r = Run::new();
                    if let Some(c) = style.char_style {
                        r = r.style(crate::docx_styles::char_style_id(c));
                    }
                    if i > 0 {
                        r = r.add_break(BreakType::TextWrapping);
                    }
                    let deleted = style.markup.is_some_and(|m| m.deleted);
                    r = if deleted { r.add_delete_text(line) } else { r.add_text(line) };
                    if style.bold {
                        r = r.bold();
                    }
                    if style.italic {
                        r = r.italic();
                    }
                    if style.underline {
                        r = r.underline("single");
                    }
                    r = crate::docx_format::run(r, style);
                    p = match (style.markup, ledger_model::links::target(doc, style.link)) {
                        (Some(m), _) => crate::docx_changes::run(p, doc, m, r),
                        (None, Some(link)) => p.add_hyperlink(crate::docx_format::hyperlink(link, r, style)),
                        (None, None) => p.add_run(r),
                    };
                }
            }
            ModelRun::Field { table, row, col } => {
                p = p.add_run(Run::new().add_text(show::field_text(doc, calc, *table, *row, *col)));
            }
            ModelRun::Note { text } => p = p.add_run(crate::docx_captions::footnote_run(text)),
            ModelRun::Ref { block, page } => {
                for r in crate::docx_captions::ref_runs(doc, labels, *block, *page) {
                    p = p.add_run(r);
                }
            }
        }
        p = notes.close(p, block, at);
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

/// Twips a cell's text needs, padding included (Word's default 0.08" each side,
/// plus a little room). Digits get 0.6 em, more than Libertinus Serif's 0.5 em:
/// where that font is not installed, Word draws another one, and digits differ
/// (Times New Roman 0.5 em, Inter 0.62 em). Bold is a few percent wider.
fn text_twips(text: &str, half_pt: usize, bold: bool) -> f32 {
    let em = half_pt as f32 * 10.0; // twips per em: pt × 20
    let w: f32 = text.chars().map(|c| if ",.:;' ".contains(c) { 0.3 } else { 0.6 }).sum();
    w * em * if bold { 1.06 } else { 1.0 } + 216.0 + 60.0
}

/// Column widths in twips that fill `text_w`, as in the editor (`col_width`): columns
/// without a weight follow their widest text. Then no column is narrower than its
/// longest word or number, so Word never breaks digits over two lines: columns with
/// room to spare give it up. Also returns the font size, smaller when even that does
/// not fit.
pub(crate) fn docx_widths(texts: &[Vec<(String, bool)>], weights: &[Option<u32>], half_pt: usize, text_w: i32) -> (Vec<usize>, usize) {
    let n = weights.len();
    let width = text_w.max(1) as f32;
    let measure = |hp: usize| -> (Vec<f32>, Vec<f32>) {
        let mut natural = vec![1.0f32; n];
        let mut min = vec![0.0f32; n];
        for (c, col) in texts.iter().enumerate().take(n) {
            for (text, bold) in col {
                natural[c] = natural[c].max(text_twips(text, hp, *bold));
                let word = text.split_whitespace().map(|w| text_twips(w, hp, *bold)).fold(0.0, f32::max);
                min[c] = min[c].max(word);
            }
        }
        (natural, min)
    };
    let mut hp = half_pt;
    let (mut natural, mut min) = measure(hp);
    while min.iter().sum::<f32>() > width && hp > 12 {
        hp -= 1;
        (natural, min) = measure(hp);
    }
    let mut w = crate::col_width::column_widths(weights, &natural, width);
    let short: f32 = w.iter().zip(&min).map(|(a, m)| (m - a).max(0.0)).sum();
    let spare: f32 = w.iter().zip(&min).map(|(a, m)| (a - m).max(0.0)).sum();
    if short > 0.0 && spare > 0.0 {
        let (give, take) = ((spare / short).min(1.0), (short / spare).min(1.0));
        for (a, m) in w.iter_mut().zip(&min) {
            *a = if *a < *m { *a + (*m - *a) * give } else { *a - (*a - *m) * take };
        }
    }
    (w.iter().map(|x| x.floor().max(1.0) as usize).collect(), hp)
}

fn word_table(doc: &Document, calc: &Calc, t: &ModelTable, text_w: i32, notes: &DocxComments) -> Table {
    let spans = t.merged_spans();
    let header_rows = t.header_rows as usize;
    // Each column's texts (single-column cells only) and whether they are bold.
    let mut texts = vec![vec![]; t.columns.len()];
    for (r, &row) in t.rows.iter().enumerate() {
        for (c, col) in t.columns.iter().enumerate() {
            if spans.iter().any(|&(mr, a, b)| mr == r && (a..=b).contains(&c) && b > a) {
                continue;
            }
            let bold = r < header_rows || t.style.is_total(t.rows.len(), t.columns.len(), r, c);
            texts[c].push((show::cell_shown(calc, t, row, col.id), bold));
        }
    }
    let weights: Vec<Option<u32>> = t.columns.iter().map(|c| c.weight).collect();
    let (grid, half_pt) = docx_widths(&texts, &weights, (t.style.font_pt.unwrap_or(TABLE_PT) * 2.0).round() as usize, text_w);
    let header = t.header_rows as usize;
    let mut rows = vec![];
    for (r, &row) in t.rows.iter().enumerate().filter(|(_, r)| calc.prints_row(t.id, **r)) {
        let mut cells = vec![];
        let mut c = 0;
        while c < t.columns.len() {
            let col = &t.columns[c];
            let span = spans.iter().find(|&&(mr, a, b)| mr == r && (a..=b).contains(&c));
            let n = span.map_or(1, |&(_, a, b)| b - a + 1);
            let text = show::cell_shown(calc, t, row, col.id);
            let align = show::cell_align(calc, t, r, c, show::input_of(t, row, col.id), n > 1);
            let error = show::is_error(calc, t.id, row, col.id);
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
            let rule = calc.look(t.id, row, col.id);
            if error {
                run = run.color(ERROR_COLOR);
            } else if let Some(c) = rule.text {
                run = run.color(c.hex());
            }
            let width: usize = grid[c..c + n].iter().sum();
            let mut cell = TableCell::new()
                .add_paragraph(notes.cell(Paragraph::new().align(al), CellAnchor { table: t.id, row, col: col.id }, |p| {
                    crate::docx_changes::cell(p, doc, t.cell(row, col.id), half_pt, run)
                }))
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
            cells.push(crate::docx_cells::look(cell, t.cell(row, col.id), rule.fill));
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

#[cfg(test)]
mod tests {
    use super::{docx_widths, text_twips};

    fn col(texts: &[&str]) -> Vec<(String, bool)> {
        texts.iter().map(|t| (t.to_string(), false)).collect()
    }

    #[test]
    fn numbers_get_room_for_their_digits() {
        // A long label column and seven number columns, all with equal weights:
        // equal shares would leave the numbers too narrow for "1,23,45,678.00".
        let mut texts = vec![col(&["A long row label that could wrap over two lines"])];
        texts.extend((0..7).map(|_| col(&["1,23,45,678.00", "12"])));
        let weights = vec![Some(1); 8];
        let text_w = 9638; // A4 text width with 2 cm margins
        let (w, hp) = docx_widths(&texts, &weights, 20, text_w);
        let need = text_twips("1,23,45,678.00", hp, false);
        assert!(w[1..].iter().all(|&x| x as f32 >= need.floor()), "{w:?} need {need}");
        assert!(w.iter().sum::<usize>() <= text_w as usize);
        assert!(w[0] < w[1] * 2, "the label gives up room: {w:?}");
    }

    #[test]
    fn too_many_numbers_shrink_the_font() {
        let texts: Vec<_> = (0..7).map(|_| col(&["1,23,45,678.00"])).collect();
        let (w, hp) = docx_widths(&texts, &[None; 7], 20, 9638);
        assert!(hp < 20);
        assert!(w.iter().sum::<usize>() <= 9638);
        assert!(w.iter().all(|&x| x as f32 >= text_twips("1,23,45,678.00", hp, false).floor()));
    }

    #[test]
    fn widths_without_need_follow_weights() {
        let texts = vec![col(&["a"]), col(&["b"])];
        let (w, hp) = docx_widths(&texts, &[Some(1), Some(3)], 20, 8000);
        assert_eq!((w, hp), (vec![2000, 6000], 20));
    }
}
