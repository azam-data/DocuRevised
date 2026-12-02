//! A cell's own fill and edge lines (P9-S12) in the Word export.

use docx_rs::{BorderType, Shading, ShdType, TableCell, TableCellBorder, TableCellBorderPosition};
use ledger_model::{Cell, LineStyle};

pub fn look(mut tc: TableCell, cell: Option<&Cell>) -> TableCell {
    let Some(cell) = cell else { return tc };
    if let Some(f) = cell.fill {
        tc = tc.shading(Shading::new().shd_type(ShdType::Clear).fill(f.hex()));
    }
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
