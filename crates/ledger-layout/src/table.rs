//! A table as a call to the prelude's `ledger-table`: one line per row, each
//! cell its shown text and alignment, as the editor shows it.

use ledger_calc::{Calc, show};
use ledger_model::{Borders, HAlign, Shading, Table};

use crate::num;
use crate::source::{Piece, Target};
use crate::text::str_lit;

/// The table's font size in points when it has none of its own: body size − 1,
/// as in the editor.
pub const TABLE_PT: f32 = 10.0;

/// `#ledger-table(...)` for a table with at least one row and column, recording
/// where each cell's text literal starts (P8-S2).
pub(crate) fn mapped_table(calc: &Calc, t: &Table, block: u64, marks: bool, map: &mut Vec<Piece>) -> String {
    let spans = t.merged_spans();
    let widths: Vec<String> = t.columns.iter().map(|c| c.weight.map_or("auto".into(), |w| w.to_string())).collect();
    let mut s = String::from("#ledger-table(\n");
    if marks {
        s.push_str("  md: true,\n");
    }
    s.push_str(&format!("  widths: ({},),\n", widths.join(", ")));
    s.push_str(&format!("  header: {},\n", t.header_rows.min(t.rows.len() as u32)));
    s.push_str(&format!("  size: {}pt,\n", num(t.style.font_pt.unwrap_or(TABLE_PT))));
    let borders = match t.style.borders {
        Borders::Grid => "grid",
        Borders::Rows => "rows",
        Borders::Outline => "outline",
        Borders::None => "none",
    };
    let shading = match t.style.shading {
        Shading::None => "none",
        Shading::Header => "header",
        Shading::Banded => "banded",
    };
    s.push_str(&format!("  borders: \"{borders}\",\n  shading: \"{shading}\",\n"));
    if t.style.total_row && t.rows.len() > 1 {
        s.push_str("  total-row: true,\n");
    }
    if t.style.total_col && t.columns.len() > 1 {
        s.push_str("  total-col: true,\n");
    }
    if let Some(unit) = t.style.caption_in(calc.doc_unit()) {
        s.push_str(&format!("  unit: {},\n", str_lit(&unit)));
    }
    // Ids for the marks that let the editor find cells on the page (P8-S6).
    let ids = |v: Vec<u64>| v.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
    s.push_str(&format!("  key: {block},\n"));
    s.push_str(&format!("  row-ids: ({},),\n", ids(t.rows.iter().filter(|r| calc.prints_row(t.id, **r)).map(|r| r.0).collect())));
    s.push_str(&format!("  col-ids: ({},),\n", ids(t.columns.iter().map(|c| c.id.0).collect())));
    s.push_str("  (\n");
    // Filtered rows are left out unless the table prints them all (P11-S8).
    for (r, &row) in t.rows.iter().enumerate().filter(|(_, r)| calc.prints_row(t.id, **r)) {
        let mut cells = Vec::with_capacity(t.columns.len());
        for (c, col) in t.columns.iter().enumerate() {
            let span = spans.iter().find(|&&(mr, a, b)| mr == r && (a..=b).contains(&c));
            if span.is_some_and(|&(_, a, _)| a != c) {
                cells.push("none".to_string());
                continue;
            }
            let span = span.map_or(1, |&(_, a, b)| b - a + 1);
            let rule = calc.look(t.id, row, col.id);
            let look = cell_look(t.cell(row, col.id), rule.fill);
            let text = show::cell_shown(calc, t, row, col.id);
            let align = match show::input_of(t, row, col.id) {
                // Nothing to align: written as before, so a page does not change.
                _ if t.cell(row, col.id).is_none() && text.is_empty() => HAlign::Left,
                input => show::cell_align(calc, t, r, c, input, span > 1),
            };
            let error = show::flag(calc, t, row, col.id);
            let align = match align {
                HAlign::Left => "l",
                HAlign::Center => "c",
                HAlign::Right => "r",
            };
            let lit = str_lit(&text);
            let before: usize = cells.iter().map(|c| c.len() + 2).sum();
            map.push(Piece { at: s.len() + 5 + before + 1, target: Target::Cell { row, col: col.id, text } });
            let flag = match error {
                show::Flag::None => "false",
                show::Flag::Red => "true",
                show::Flag::Green => "\"ok\"",
            };
            // An error or check colour says more than a rule's.
            let flag = match rule.text {
                Some(c) if flag == "false" => format!("\"#{}\"", c.hex()),
                _ => flag.to_string(),
            };
            // A tracked change (P18-S3): the author's colour, and what it showed before.
            if let Some(m) = t.cell(row, col.id).and_then(|c| c.markup.as_deref()) {
                let colors = ledger_model::review::COLORS;
                let was = m.was.as_deref().map_or("none".to_string(), str_lit);
                let color = colors[usize::from(m.mark.color) % colors.len()];
                let look = look.unwrap_or_else(|| "(:), (:)".into());
                cells.push(format!("({lit}, \"{align}\", {span}, {flag}, {look}, ({was}, \"#{color}\"))"));
                continue;
            }
            cells.push(match (span, error, look) {
                (n, _, Some(look)) => format!("({lit}, \"{align}\", {n}, {flag}, {look})"),
                (1, show::Flag::None, None) => format!("({lit}, \"{align}\")"),
                (n, show::Flag::None, None) => format!("({lit}, \"{align}\", {n})"),
                (n, _, None) => format!("({lit}, \"{align}\", {n}, {flag})"),
            });
        }
        s.push_str(&format!("    ({},),\n", cells.join(", ")));
    }
    s.push_str("  ),\n)");
    s
}

/// A cell's own fill and edge lines (P9-S12) as two dictionaries: the
/// arguments for `table.cell`, and the second lines of double edges.
fn cell_look(cell: Option<&ledger_model::Cell>, rule_fill: Option<ledger_model::Rgb>) -> Option<String> {
    use ledger_model::LineStyle;
    let own_fill = cell.and_then(|c| c.fill);
    let borders = cell.map(|c| c.borders).unwrap_or_default();
    if rule_fill.or(own_fill).is_none() && borders.is_empty() {
        return None;
    }
    let mut args = vec![];
    if let Some(f) = rule_fill.or(own_fill) {
        args.push(format!("fill: rgb(\"#{}\")", f.hex()));
    }
    let (mut sides, mut doubles) = (vec![], vec![]);
    let b = &borders;
    for (name, edge) in [("top", b.top), ("bottom", b.bottom), ("left", b.left), ("right", b.right)] {
        let Some(e) = edge else { continue };
        let dash = match e.style {
            LineStyle::Dashed => ", dash: \"dashed\"",
            LineStyle::Dotted => ", dash: \"dotted\"",
            _ => "",
        };
        let paint = format!("rgb(\"#{}\")", e.color.hex());
        let w = num(e.points().max(0.25));
        sides.push(format!("{name}: (paint: {paint}, thickness: {w}pt{dash})"));
        if e.style == LineStyle::Double && matches!(name, "top" | "bottom") {
            doubles.push(format!("{name}: {w}pt + {paint}"));
        }
    }
    if !sides.is_empty() {
        args.push(format!("stroke: ({})", sides.join(", ")));
    }
    let dict = |v: Vec<String>| if v.is_empty() { "(:)".to_string() } else { format!("({})", v.join(", ")) };
    Some(format!("{}, {}", dict(args), dict(doubles)))
}
