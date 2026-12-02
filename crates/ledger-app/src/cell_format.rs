//! Cell formatting buttons (P9-S12): number-format steps on the selected
//! cells (currency, percent, comma style, more and fewer decimals,
//! lakh/crore, dash for zero), fill colour, edge lines and the cell format
//! painter. No egui; each change is one undo step.

use ledger_model::{Cell, CellBorders, CellInput, ColId, Command, Edge, Rgb, RowId, TableId};

use crate::session::Session;

/// A number-format button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumStep {
    Currency,
    Percent,
    Comma,
    MoreDecimals,
    FewerDecimals,
    /// Group as lakh and crore (`#,##,##0`), or back to thousands.
    Lakh,
    /// Show zero as a dash, or as a number again.
    DashZero,
}

pub const CURRENCY: &str = "\"৳ \"#,##0.00_);(\"৳ \"#,##0.00);\"-\"_)";
pub const COMMA: &str = "#,##0.00_);(#,##0.00);\"-\"_)";

/// Where `;` splits sections, outside quotes, `\x` and `[...]`.
fn sections(code: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let (mut quoted, mut bracket, mut escaped) = (false, false, false);
    for ch in code.chars() {
        let last = out.last_mut().expect("one section");
        if escaped {
            escaped = false;
        } else if quoted {
            quoted = ch != '"';
        } else if bracket {
            bracket = ch != ']';
        } else {
            match ch {
                '"' => quoted = true,
                '[' => bracket = true,
                '\\' | '_' => escaped = true,
                ';' => {
                    out.push(String::new());
                    continue;
                }
                _ => {}
            }
        }
        last.push(ch);
    }
    out
}

/// Byte positions of digit placeholders and the decimal point, outside literals.
fn digits(section: &str) -> (Vec<usize>, Option<usize>) {
    let (mut quoted, mut bracket, mut escaped) = (false, false, false);
    let (mut places, mut point) = (vec![], None);
    for (i, ch) in section.char_indices() {
        if escaped {
            escaped = false;
        } else if quoted {
            quoted = ch != '"';
        } else if bracket {
            bracket = ch != ']';
        } else {
            match ch {
                '"' => quoted = true,
                '[' => bracket = true,
                '\\' | '_' => escaped = true,
                '0' | '#' | '?' => places.push(i),
                '.' if point.is_none() => point = Some(i),
                _ => {}
            }
        }
    }
    (places, point)
}

/// One more (`more`) or one fewer decimal place in each section that shows digits.
pub fn change_decimals(code: &str, more: bool) -> String {
    let code = if code.trim().is_empty() || code.eq_ignore_ascii_case("general") { "#,##0" } else { code };
    let out: Vec<String> = sections(code)
        .into_iter()
        .map(|mut s| {
            let (places, point) = digits(&s);
            let Some(&last) = places.last() else { return s };
            if more {
                s.insert_str(last + 1, if point.is_some() { "0" } else { ".0" });
            } else if let Some(p) = point.filter(|p| *p < last) {
                s.remove(last);
                if !digits(&s).0.iter().any(|&i| i > p) {
                    s.remove(p);
                }
            }
            s
        })
        .collect();
    out.join(";")
}

/// Lakh/crore grouping on, or (when it is on) back to thousands.
pub fn toggle_lakh(code: &str) -> String {
    if code.contains("#,##,##0") {
        code.replace("#,##,##0", "#,##0")
    } else if code.contains("#,##0") {
        code.replace("#,##0", "#,##,##0")
    } else {
        "#,##,##0.00".to_string()
    }
}

/// Zero shown as a dash, or (when it is) as a number again.
pub fn toggle_dash(code: &str) -> String {
    let code = if code.trim().is_empty() || code.eq_ignore_ascii_case("general") { "#,##0.00" } else { code };
    let s = sections(code);
    if s.len() >= 3 && s[2].contains('-') && digits(&s[2]).0.is_empty() {
        return s[..2].join(";");
    }
    let pos = s[0].clone();
    let neg = s.get(1).cloned().unwrap_or_else(|| format!("-{pos}"));
    format!("{pos};{neg};\"-\"")
}

/// The code a button gives a cell now showing `code`.
pub fn step(code: Option<&str>, step: NumStep) -> String {
    let code = code.unwrap_or("General");
    match step {
        NumStep::Currency => CURRENCY.into(),
        NumStep::Percent => "0%".into(),
        NumStep::Comma => COMMA.into(),
        NumStep::MoreDecimals => change_decimals(code, true),
        NumStep::FewerDecimals => change_decimals(code, false),
        NumStep::Lakh => toggle_lakh(code),
        NumStep::DashZero => toggle_dash(code),
    }
}

/// Which edges a border button sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeSet {
    All,
    Outside,
    Inside,
    Top,
    Bottom,
    Left,
    Right,
    /// Take every edge line off.
    None,
}

impl EdgeSet {
    pub const ALL: [EdgeSet; 8] =
        [EdgeSet::Bottom, EdgeSet::Top, EdgeSet::Left, EdgeSet::Right, EdgeSet::Outside, EdgeSet::Inside, EdgeSet::All, EdgeSet::None];

    pub fn name(self) -> &'static str {
        match self {
            EdgeSet::All => "All borders",
            EdgeSet::Outside => "Outside borders",
            EdgeSet::Inside => "Inside borders",
            EdgeSet::Top => "Top border",
            EdgeSet::Bottom => "Bottom border",
            EdgeSet::Left => "Left border",
            EdgeSet::Right => "Right border",
            EdgeSet::None => "No borders",
        }
    }
}

/// A cell's number format, fill and edges: what the cell format painter carries.
#[derive(Debug, Clone, PartialEq)]
pub struct CellLook {
    pub format: Option<String>,
    pub fill: Option<Rgb>,
    pub borders: CellBorders,
}

impl Session {
    /// Change every selected cell with `f(row index, col index, cell)` in one step.
    fn change_cells(&mut self, table: TableId, rows: &[RowId], cols: &[ColId], f: &dyn Fn(usize, usize, &mut Cell)) -> bool {
        if self.is_read_only() {
            return false;
        }
        let Some(t) = self.doc.tables.get(&table) else { return false };
        let mut cmds = vec![];
        for (ri, &row) in rows.iter().enumerate() {
            for (ci, &col) in cols.iter().enumerate() {
                let old = t.cell(row, col).cloned();
                let mut cell = old.clone().unwrap_or_else(|| Cell::new(CellInput::Blank));
                f(ri, ci, &mut cell);
                let new = (!cell.is_empty()).then_some(cell);
                if new != old {
                    cmds.push(Command::SetCell { table, row, col, cell: new });
                }
            }
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }

    /// A number-format button on the selected cells, from what each one shows now.
    pub fn number_step(&mut self, table: TableId, rows: &[RowId], cols: &[ColId], s: NumStep) -> bool {
        let Some(t) = self.doc.tables.get(&table) else { return false };
        let col_formats: Vec<Option<String>> =
            cols.iter().map(|c| t.columns.iter().find(|x| x.id == *c).and_then(|x| x.format.clone())).collect();
        self.change_cells(table, rows, cols, &|_, ci, cell| {
            let now = cell.format.clone().or_else(|| col_formats[ci].clone());
            let code = step(now.as_deref(), s);
            if ledger_numfmt::validate(&code).is_ok() {
                cell.format = Some(code);
            }
        })
    }

    pub fn set_cell_fill(&mut self, table: TableId, rows: &[RowId], cols: &[ColId], fill: Option<Rgb>) -> bool {
        self.change_cells(table, rows, cols, &|_, _, cell| cell.fill = fill)
    }

    /// Put `edge` on the edges `set` names, over the selection as one block.
    /// Inside lines go on both cells that share them.
    pub fn set_cell_borders(&mut self, table: TableId, rows: &[RowId], cols: &[ColId], set: EdgeSet, edge: Edge) -> bool {
        let (nr, nc) = (rows.len(), cols.len());
        self.change_cells(table, rows, cols, &|r, c, cell| {
            let b = &mut cell.borders;
            let (top, bottom, left, right) = (r == 0, r + 1 == nr, c == 0, c + 1 == nc);
            let e = Some(edge);
            match set {
                EdgeSet::None => *b = CellBorders::default(),
                EdgeSet::All => *b = CellBorders { top: e, bottom: e, left: e, right: e },
                EdgeSet::Top if top => b.top = e,
                EdgeSet::Bottom if bottom => b.bottom = e,
                EdgeSet::Left if left => b.left = e,
                EdgeSet::Right if right => b.right = e,
                EdgeSet::Outside => {
                    if top {
                        b.top = e;
                    }
                    if bottom {
                        b.bottom = e;
                    }
                    if left {
                        b.left = e;
                    }
                    if right {
                        b.right = e;
                    }
                }
                EdgeSet::Inside => {
                    if !top {
                        b.top = e;
                    }
                    if !bottom {
                        b.bottom = e;
                    }
                    if !left {
                        b.left = e;
                    }
                    if !right {
                        b.right = e;
                    }
                }
                _ => {}
            }
        })
    }

    /// The look of one cell, for the cell format painter.
    pub fn cell_look(&self, table: TableId, row: RowId, col: ColId) -> Option<CellLook> {
        let t = self.doc.tables.get(&table)?;
        let cell = t.cell(row, col);
        Some(CellLook {
            format: cell.and_then(|c| c.format.clone()),
            fill: cell.and_then(|c| c.fill),
            borders: cell.map(|c| c.borders).unwrap_or_default(),
        })
    }

    /// Give every selected cell `look`.
    pub fn paste_cell_look(&mut self, table: TableId, rows: &[RowId], cols: &[ColId], look: &CellLook) -> bool {
        let look = look.clone();
        self.change_cells(table, rows, cols, &move |_, _, cell| {
            cell.format = look.format.clone();
            cell.fill = look.fill;
            cell.borders = look.borders;
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_steps_keep_literals_and_sections() {
        assert_eq!(change_decimals("#,##0", true), "#,##0.0");
        assert_eq!(change_decimals("#,##0.0", false), "#,##0");
        assert_eq!(change_decimals("0.00%", true), "0.000%");
        assert_eq!(change_decimals(COMMA, false), "#,##0.0_);(#,##0.0);\"-\"_)");
        assert_eq!(change_decimals("General", true), "#,##0.0");
        assert_eq!(change_decimals("\"Tk 0.\"#,##0", true), "\"Tk 0.\"#,##0.0", "a quoted point is a literal");
        assert_eq!(toggle_lakh("#,##0.00"), "#,##,##0.00");
        assert_eq!(toggle_lakh("#,##,##0.00"), "#,##0.00");
        assert_eq!(toggle_dash("#,##0.00"), "#,##0.00;-#,##0.00;\"-\"");
        assert_eq!(toggle_dash("#,##0.00;-#,##0.00;\"-\""), "#,##0.00;-#,##0.00");
        for s in [NumStep::Currency, NumStep::Percent, NumStep::Comma, NumStep::MoreDecimals, NumStep::Lakh, NumStep::DashZero] {
            assert!(ledger_numfmt::validate(&step(Some("#,##0"), s)).is_ok(), "{s:?}");
        }
        assert_eq!(ledger_numfmt::format_number(-1234.5, CURRENCY), "(৳ 1,234.50)");
        assert_eq!(ledger_numfmt::format_number(0.0, CURRENCY).trim(), "-");
    }
}
