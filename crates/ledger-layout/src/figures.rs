//! One block's picture as a page of its own (P13-S2): the chart, shape or
//! vector picture that the LaTeX export includes as a PDF, drawn by Typst as
//! it is on the Ledger page.

use ledger_calc::Calc;
use ledger_model::{Alignment, ChartId, Document, ImageSpec, ShapeSpec};

use crate::{Assets, Compiler, PRELUDE, aligned, chart_svg_call, num, shape_call, styles_source};

/// Source of a one-page document `width_pt` wide and as high as its content,
/// and the files it reads.
pub struct Figure {
    pub source: String,
    pub assets: Assets,
}

fn page(doc: &Document, width_pt: f32, body: &str, assets: Assets) -> Figure {
    let source = format!(
        "{PRELUDE}\n#set page(width: {}pt, height: auto, margin: 0pt)\n{}{body}\n",
        num(width_pt),
        styles_source(&doc.styles)
    );
    Figure { source, assets }
}

/// A chart filling the width.
pub fn chart_figure(doc: &Document, calc: &Calc, chart: ChartId, width_pt: f32) -> Figure {
    page(doc, width_pt, &format!("#{}", chart_svg_call(doc, calc, chart, "")), Assets::default())
}

/// A shape, `width_pct` of the width, aligned as on the page.
pub fn shape_figure(doc: &Document, shape: &ShapeSpec, width_pt: f32) -> Figure {
    // `aligned` gives `#expr` for left and justified shapes.
    let align = if shape.align == Alignment::Justify { Alignment::Left } else { shape.align };
    page(doc, width_pt, &aligned(align, &shape_call(shape)), Assets::default())
}

/// A picture file (the vector ones XeLaTeX cannot read), filling the width.
pub fn picture_figure(doc: &Document, image: &ImageSpec, width_pt: f32) -> Figure {
    let body = format!("#ledger-image({}, {})", crate::str_lit(&crate::media_path(&image.media)), crate::str_lit(&image.alt));
    page(doc, width_pt, &body, Assets::of_media(doc))
}

impl Figure {
    pub fn pdf(&self, compiler: &Compiler) -> Result<Vec<u8>, Vec<String>> {
        compiler.pdf_with(&self.source, &self.assets)
    }
}
