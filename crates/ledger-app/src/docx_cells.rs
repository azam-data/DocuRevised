//! A cell's own fill and edge lines (P9-S12) in the Word export.

use docx_rs::{BorderType, Shading, ShdType, TableCell, TableCellBorder, TableCellBorderPosition};
use ledger_model::{Cell, LineStyle, Rgb};

pub fn look(mut tc: TableCell, cell: Option<&Cell>, rule_fill: Option<Rgb>) -> TableCell {
    if let Some(f) = rule_fill.or(cell.and_then(|c| c.fill)) {
        tc = tc.shading(Shading::new().shd_type(ShdType::Clear).fill(f.hex()));
    }
    let Some(cell) = cell else { return tc };
    let b = &cell.borders;
    for (pos, edge) in [
        (TableCellBorderPosition::Top, b.top),
        (TableCellBorderPosition::Bottom, b.bottom),
        (TableCellBorderPosition::Left, b.left),
        (TableCellBorderPosition::Right, b.right),
    ] {
        let Some(e) = edge else { continue };
        let kind = match e.style {
            LineStyle::Solid => BorderType::Single,
            LineStyle::Dashed => BorderType::Dashed,
            LineStyle::Dotted => BorderType::Dotted,
            LineStyle::Double => BorderType::Double,
        };
        tc = tc.set_border(TableCellBorder::new(pos).border_type(kind).size(usize::from(e.eighths.max(2))).color(e.color.hex()));
    }
    tc
}
