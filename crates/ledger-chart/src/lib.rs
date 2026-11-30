//! Charts for Ledger (P5-S1): a [`ChartSpec`] read against its table and drawn
//! as SVG. Column, bar, line, pie and line-plus-column combo; series from a
//! table range; title, axis titles, legend and data labels in each cell's own
//! number format (the same text the table shows). The only crate that draws
//! charts: `ledger-layout` puts the SVG in the page (vector in the PDF), the
//! editor will rasterise it (P5-S2).

mod data;
mod scale;
mod svg;

use ledger_calc::Calc;
use ledger_model::{ChartSpec, Document};

pub use data::{ChartData, DataError, Series, chart_data};
pub use scale::Axis;
pub use svg::{PALETTE, message, render, text_width};

/// Default drawing size in points: about the text width of an A4 page.
pub const WIDTH: f64 = 480.0;
pub const HEIGHT: f64 = 270.0;

/// The chart as SVG at the default size, or a box saying why it cannot be drawn.
/// `calc` must be synced with `doc`.
pub fn chart_svg(doc: &Document, calc: &Calc, spec: &ChartSpec) -> String {
    match chart_data(doc, calc, spec) {
        Ok(d) => render(&d, WIDTH, HEIGHT),
        Err(e) => message(e.message(), WIDTH, HEIGHT),
    }
}
