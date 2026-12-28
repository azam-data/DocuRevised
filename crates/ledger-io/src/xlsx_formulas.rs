//! Excel formulas for imported sheets (P12-S2): sheet references become table
//! references, and addresses move with the part of the sheet that was taken.
//! A formula that needs a cell which was not imported is refused, so that its
//! value is kept instead.

use ledger_model::CellInput;

use crate::xlsx_import::SheetData;

/// The part of a sheet that became a table.
#[derive(Debug, Clone)]
pub struct Area {
    pub table: String,
    /// First row and column of the table, as 0-based sheet positions.
    pub row0: usize,
    pub col0: usize,
    pub rows: usize,
    pub cols: usize,
}

pub struct Context<'a> {
    pub sheets: &'a [SheetData],
    /// One for each sheet; `None` = not imported.
    pub areas: &'a [Option<Area>],
    pub names: &'a [(String, String)],
}

/// One end of a reference: 0-based sheet position and `$` markers.
#[derive(Clone, Copy)]
struct Corner {
    row: Option<usize>,
    col: usize,
    abs_row: bool,
    abs_col: bool,
}

fn corner(s: &[char], mut i: usize) -> Option<(usize, Corner)> {
    let abs_col = s.get(i) == Some(&'$');
    i += usize::from(abs_col);
    let letters: String = s[i..].iter().take_while(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    i += letters.len();
    let col = letters.chars().fold(0usize, |n, c| n * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1)) - 1;
    let abs_row = s.get(i) == Some(&'$');
    i += usize::from(abs_row);
    let digits: String = s[i..].iter().take_while(|c| c.is_ascii_digit()).collect();
    i += digits.len();
    let row = match digits.parse::<usize>() {
        Ok(n) => Some(n.checked_sub(1)?),
        Err(_) if abs_row => return None,
        Err(_) => None,
    };
    Some((i, Corner { row, col, abs_row, abs_col }))
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '$')
}

/// A reference starting at `i`: its end and corners. Function names, numbers
/// and names of more letters are not references.
fn reference(s: &[char], i: usize) -> Option<(usize, Corner, Option<Corner>)> {
    let (mut end, a) = corner(s, i)?;
    let mut b = None;
    if s.get(end) == Some(&':')
        && let Some((e, c)) = corner(s, end + 1)
        && a.row.is_some() == c.row.is_some()
    {
        (end, b) = (e, Some(c));
    }
    // `A:C` needs both ends; a lone word without a row is a name.
    if a.row.is_none() && b.is_none() {
        return None;
    }
    if s.get(end).is_some_and(|c| is_word(*c) || *c == '(' || *c == '!') {
        return None;
    }
    Some((end, a, b))
}

fn letters(mut col: usize) -> String {
    let mut out = vec![];
    loop {
        out.push((b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    out.iter().rev().collect()
}

impl Context<'_> {
    /// Rewrite a formula of sheet `own`. The error says why it cannot be kept.
    pub fn translate(&self, own: usize, formula: &str) -> Result<String, &'static str> {
        Ok(format!("={}", self.rewrite(own, formula, 0)?))
    }

    fn sheet(&self, name: &str) -> Result<usize, &'static str> {
        self.sheets.iter().position(|s| s.name.eq_ignore_ascii_case(name)).ok_or("it reads a sheet with no data")
    }

    fn rewrite(&self, own: usize, text: &str, depth: u8) -> Result<String, &'static str> {
        let s: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < s.len() {
            let c = s[i];
            if c == '"' {
                let end = s[i + 1..].iter().position(|c| *c == '"').map_or(s.len(), |p| i + p + 2);
                out.extend(&s[i..end]);
                i = end;
            } else if c == '[' {
                return Err("it uses another workbook or a structured reference");
            } else if c == '\'' {
                let mut name = String::new();
                let mut j = i + 1;
                while j < s.len() {
                    if s[j] == '\'' {
                        if s.get(j + 1) != Some(&'\'') {
                            break;
                        }
                        j += 1;
                    }
                    name.push(s[j]);
                    j += 1;
                }
                if s.get(j + 1) != Some(&'!') {
                    return Err("it could not be read");
                }
                i = self.put(&s, j + 2, own, self.sheet(&name)?, &mut out)?;
            } else if is_word(c) {
                let end = i + s[i..].iter().take_while(|c| is_word(**c)).count();
                let word: String = s[i..end].iter().collect();
                if s.get(end) == Some(&'!') {
                    i = self.put(&s, end + 1, own, self.sheet(&word)?, &mut out)?;
                } else if let Some((e, a, b)) = (!c.is_ascii_digit()).then(|| reference(&s, i)).flatten() {
                    self.local(own, own, a, b, &mut out)?;
                    i = e;
                } else if let Some((_, to)) =
                    self.names.iter().find(|(n, _)| n.eq_ignore_ascii_case(&word)).filter(|_| s.get(end) != Some(&'('))
                {
                    if depth > 3 {
                        return Err("a name in it refers to itself");
                    }
                    out.push_str(&self.rewrite(own, to, depth + 1)?);
                    i = end;
                } else {
                    out.push_str(&word);
                    i = end;
                }
            } else {
                out.push(c);
                i += 1;
            }
        }
        Ok(out)
    }

    /// The reference after `Sheet!`.
    fn put(&self, s: &[char], at: usize, own: usize, sheet: usize, out: &mut String) -> Result<usize, &'static str> {
        let (end, a, b) = reference(s, at).ok_or("it could not be read")?;
        self.local(own, sheet, a, b, out)?;
        Ok(end)
    }

    fn local(&self, own: usize, sheet: usize, a: Corner, b: Option<Corner>, out: &mut String) -> Result<(), &'static str> {
        const LEFT_OUT: &str = "it reads cells that were not imported";
        let area = self.areas[sheet].as_ref().ok_or(LEFT_OUT)?;
        let data = &self.sheets[sheet];
        let z = b.unwrap_or(a);
        let cols = (a.col.min(z.col), a.col.max(z.col));
        let rows = match (a.row, z.row) {
            (Some(x), Some(y)) => (x.min(y), x.max(y)),
            _ => (0, usize::MAX),
        };
        // Every filled cell it covers must be in the table.
        let (row_end, col_end) = (area.row0 + area.rows, area.col0 + area.cols);
        for (r, line) in data.rows.iter().enumerate() {
            let at_row = data.origin.0 + r;
            if at_row < rows.0 || at_row > rows.1 || (at_row >= area.row0 && at_row < row_end && cols.0 >= area.col0 && cols.1 < col_end) {
                continue;
            }
            for (c, input) in line.iter().enumerate() {
                let at_col = data.origin.1 + c;
                let outside = at_row < area.row0 || at_row >= row_end || at_col < area.col0 || at_col >= col_end;
                if outside && at_col >= cols.0 && at_col <= cols.1 && *input != CellInput::Blank {
                    return Err(LEFT_OUT);
                }
            }
        }
        let (c0, c1) = (cols.0.max(area.col0), cols.1.min(col_end - 1));
        let (r0, r1) = (rows.0.max(area.row0), rows.1.min(row_end - 1));
        if c0 > c1 || r0 > r1 {
            return Err(LEFT_OUT);
        }
        if own != sheet {
            out.push_str(&area.table);
            out.push('!');
        }
        let whole = a.row.is_none();
        let mut one = |col: usize, row: usize, k: Corner| {
            if k.abs_col {
                out.push('$');
            }
            out.push_str(&letters(col - area.col0));
            if !whole {
                if k.abs_row {
                    out.push('$');
                }
                out.push_str(&(row - area.row0 + 1).to_string());
            }
        };
        one(c0, r0, a);
        if b.is_some() {
            out.push(':');
            let (abs_row, abs_col) = (z.abs_row, z.abs_col);
            if whole {
                out.push_str(if abs_col { "$" } else { "" });
                out.push_str(&letters(c1 - area.col0));
            } else {
                out.push_str(if abs_col { "$" } else { "" });
                out.push_str(&letters(c1 - area.col0));
                out.push_str(if abs_row { "$" } else { "" });
                out.push_str(&(r1 - area.row0 + 1).to_string());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(name: &str, rows: usize, cols: usize) -> SheetData {
        SheetData { name: name.into(), rows: vec![vec![CellInput::Number(1.0); cols]; rows], ..SheetData::default() }
    }

    #[test]
    fn references_follow_the_tables() {
        let sheets = [sheet("Data", 5, 3), sheet("Loan book", 3, 2)];
        let area = |t: &str, row0, rows, cols| Some(Area { table: t.into(), row0, col0: 0, rows, cols });
        let areas = [area("Data", 0, 5, 3), area("Loan_book", 1, 2, 2)];
        let names = [("Rate".to_string(), "Data!$C$1".to_string())];
        let cx = Context { sheets: &sheets, areas: &areas, names: &names };
        let t = |own, f| cx.translate(own, f);
        assert_eq!(t(0, "SUM(B1:B5)*Rate").unwrap(), "=SUM(B1:B5)*$C$1");
        assert_eq!(t(1, "A2+Data!B2&\"A9\"").unwrap(), "=A1+Data!B2&\"A9\"");
        assert_eq!(t(0, "SUM('Loan book'!$A$2:B3)").unwrap(), "=SUM(Loan_book!$A$1:B2)");
        assert_eq!(t(0, "LOG10(A1)+SUM(A:B)").unwrap(), "=LOG10(A1)+SUM(A:B)");
        // Row 1 of "Loan book" was left out.
        assert!(t(0, "'Loan book'!A1").is_err());
        assert!(t(0, "[1]Data!A1").is_err());
    }
}
