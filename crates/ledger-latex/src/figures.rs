//! What Typst does for the export: the column widths of every table, and a
//! one-page PDF of every chart, shape and vector picture in `figures/`.

use std::collections::HashMap;

use ledger_calc::Calc;
use ledger_layout::{Compiler, Figure, SourceCache};
use ledger_model::{BlockId, BlockKind, ColumnItem, Document, PageSetup};

use crate::tables::Measured;

/// The gap between the two halves of a two-column row, in millimetres.
const GUTTER_MM: f32 = 5.0;

fn pt(mm: f32) -> f32 {
    mm * 72.0 / 25.4
}

/// Column widths as laid out on the pages; empty if the document does not compile.
pub(crate) fn measure(doc: &Document, calc: &Calc) -> HashMap<BlockId, Measured> {
    let mut out = HashMap::new();
    if !doc.blocks.iter().any(|b| matches!(b.kind, BlockKind::Table { .. })) {
        return out;
    }
    let src = SourceCache::new().build(doc, calc);
    let Ok(layout) = Compiler::new().layout(&src) else { return out };
    for page in 0..layout.page_count() {
        for t in layout.tables(page) {
            out.entry(BlockId(t.block))
                .or_insert_with(|| Measured { cols: t.cols.iter().map(|c| c.x1 - c.x0).collect(), inset_x: t.inset_x });
        }
    }
    out
}

pub(crate) struct Drawn {
    /// Path by block and side: 0 for a block of its own, 1 and 2 for the
    /// halves of a two-column row.
    pub paths: HashMap<(BlockId, u8), String>,
    pub files: Vec<(String, Vec<u8>)>,
}

pub(crate) fn draw(doc: &Document, calc: &Calc, compiler: &Compiler) -> Drawn {
    let mut out = Drawn { paths: HashMap::new(), files: Vec::new() };
    let mut page: &PageSetup = &doc.page;
    for b in &doc.blocks {
        let full = pt(page.text_width_mm());
        let half = pt((page.text_width_mm() - GUTTER_MM) / 2.0);
        let mut add = |side: u8, name: String, figure: Figure| {
            let Ok(pdf) = figure.pdf(compiler) else { return };
            let path = format!("figures/{name}.pdf");
            out.paths.insert((b.id, side), path.clone());
            out.files.push((path, pdf));
        };
        match &b.kind {
            BlockKind::Chart { chart } => add(0, format!("chart-{}", b.id.0), ledger_layout::chart_figure(doc, calc, *chart, full)),
            BlockKind::Shape { shape } => add(0, format!("shape-{}", b.id.0), ledger_layout::shape_figure(doc, shape, full)),
            BlockKind::Image { image } if image.media.ends_with(".svg") && doc.media.contains_key(&image.media) => {
                add(0, format!("picture-{}", b.id.0), ledger_layout::picture_figure(doc, image, full));
            }
            BlockKind::Columns { left, right } => {
                for (side, item) in [(1, left), (2, right)] {
                    let name = format!("side-{}-{side}", b.id.0);
                    match item {
                        Some(ColumnItem::Chart(c)) => add(side, name, ledger_layout::chart_figure(doc, calc, *c, half)),
                        Some(ColumnItem::Image(i)) if i.media.ends_with(".svg") && doc.media.contains_key(&i.media) => {
                            add(side, name, ledger_layout::picture_figure(doc, i, half));
                        }
                        _ => {}
                    }
                }
            }
            BlockKind::SectionBreak { page: next, .. } => page = next,
            _ => {}
        }
    }
    out
}
