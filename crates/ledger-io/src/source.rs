//! The cells of a linked file (P12-S3): a sheet of a workbook or a CSV file,
//! laid out from cell A1 so a range such as `B3:F40` means what it says.

use std::path::Path;

use ledger_model::CellInput;

use calamine::{Xlsx, open_workbook};

use crate::xlsx_import::read_book;

/// Rows from A1; blank cells are `CellInput::Blank`.
pub type Grid = Vec<Vec<CellInput>>;

/// Read `path`. `sheet` names a workbook sheet (the first when `None`);
/// `range` keeps only those cells, blanking the rest.
pub fn load(path: &Path, sheet: Option<&str>, range: Option<&str>) -> Result<Grid, String> {
    // `range` may name a named range or an Excel table instead of cells.
    let named = range.filter(|r| parse_range(r).is_none()).map(|name| find_name(path, name)).transpose()?;
    let (sheet, range) = match &named {
        Some((sheet, cells)) => (Some(sheet.as_str()), Some(cells.as_str())),
        None => (sheet, range),
    };
    let text = |ext: &str| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
    let mut grid = if text("csv") || text("tsv") || text("txt") {
        let bytes = std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        csv(&decode(&bytes))
    } else {
        let book = read_book(path)?;
        let found = match sheet {
            Some(name) => book.sheets.into_iter().find(|s| s.name.eq_ignore_ascii_case(name)),
            None => book.sheets.into_iter().next(),
        };
        let s = found.ok_or_else(|| match sheet {
            Some(name) => format!("The workbook has no sheet \"{name}\" with cells."),
            None => "The workbook has no cells.".into(),
        })?;
        let mut grid: Grid = vec![vec![]; s.origin.0];
        for row in s.rows {
            let mut line = vec![CellInput::Blank; s.origin.1];
            line.extend(row);
            grid.push(line);
        }
        grid
    };
    if let Some(range) = range {
        let ((r0, c0), (r1, c1)) = parse_range(range).ok_or_else(|| format!("\"{range}\" is not a range such as A3:F40."))?;
        for (r, row) in grid.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                if r < r0 || r > r1 || c < c0 || c > c1 {
                    *cell = CellInput::Blank;
                }
            }
        }
    }
    Ok(grid)
}

/// The sheet and cells of a named range or Excel table.
fn find_name(path: &Path, name: &str) -> Result<(String, String), String> {
    let missing = || format!("\"{name}\" is not a range such as A3:F40, a named range or an Excel table of the file.");
    let book = read_book(path)?;
    if let Some((_, to)) = book.names.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        let (sheet, cells) = to.rsplit_once('!').ok_or_else(missing)?;
        return Ok((sheet.trim_matches('\'').replace("''", "'"), cells.replace('$', "")));
    }
    let mut wb: Xlsx<_> = open_workbook(path).map_err(|_| missing())?;
    wb.load_tables().map_err(|_| missing())?;
    let found = wb.table_names().into_iter().find(|t| t.eq_ignore_ascii_case(name)).cloned().ok_or_else(missing)?;
    let table = wb.table_by_name(&found).map_err(|_| missing())?;
    let (data, sheet) = (table.data(), table.sheet_name().to_string());
    let (Some(start), Some(end)) = (data.start(), data.end()) else { return Err(missing()) };
    // The table's data starts under its heading row.
    let first = start.0.saturating_sub(1);
    let letters = |mut c: u32| {
        let mut out = String::new();
        loop {
            out.insert(0, (b'A' + (c % 26) as u8) as char);
            if c < 26 {
                break out;
            }
            c = c / 26 - 1;
        }
    };
    Ok((sheet, format!("{}{}:{}{}", letters(start.1), first + 1, letters(end.1), end.0 + 1)))
}

/// `A3:F40` as ((row, column), (row, column)), 0-based.
pub fn parse_range(range: &str) -> Option<((usize, usize), (usize, usize))> {
    let cell = |s: &str| {
        let s = s.trim().replace('$', "");
        let letters = s.chars().take_while(|c| c.is_ascii_alphabetic()).count();
        if letters == 0 || letters > 3 {
            return None;
        }
        let col = s[..letters].chars().fold(0usize, |n, c| n * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1));
        let row: usize = s[letters..].parse().ok()?;
        Some((row.checked_sub(1)?, col - 1))
    };
    let (a, b) = range.split_once(':')?;
    let (a, b) = (cell(a)?, cell(b)?);
    Some(((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))))
}

/// UTF-8 (with or without a mark), else one byte per character, as older
/// bank systems write.
fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect())
}

/// Comma, semicolon or tab separated text; the separator is the one the first
/// lines use most. Quoted fields may hold separators, line breaks and `""`.
fn csv(text: &str) -> Grid {
    let head: String = text.lines().take(5).collect();
    let sep = [',', ';', '\t'].into_iter().max_by_key(|s| head.matches(*s).count()).unwrap_or(',');
    let (mut rows, mut row, mut field) = (Grid::new(), vec![], String::new());
    let (mut quoted, mut was_quoted) = (false, false);
    let mut chars = text.chars().peekable();
    loop {
        let c = chars.next();
        match c {
            Some('"') if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            Some('"') if quoted => quoted = false,
            Some('"') if field.is_empty() => (quoted, was_quoted) = (true, true),
            Some(c) if quoted => field.push(c),
            Some('\r') => {}
            Some('\n') | None => {
                if c.is_none() && row.is_empty() && field.is_empty() && !was_quoted {
                    break;
                }
                row.push(value(&std::mem::take(&mut field)));
                rows.push(std::mem::take(&mut row));
                was_quoted = false;
                if c.is_none() {
                    break;
                }
            }
            Some(c) if c == sep => {
                row.push(value(&std::mem::take(&mut field)));
                was_quoted = false;
            }
            Some(c) => field.push(c),
        }
    }
    rows
}

fn value(s: &str) -> CellInput {
    let t = s.trim();
    if t.is_empty() {
        CellInput::Blank
    } else if let Some((n, _)) = ledger_numfmt::read_shown(t) {
        CellInput::Number(n)
    } else if let Ok(d) = chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        CellInput::Date(d)
    } else {
        CellInput::Text(t.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_and_ranges() {
        let g = csv("Code;Name;Balance\n001;\"North; head\";\"1,234.50\"\n2;x;(5)\n");
        assert_eq!(g[1][0], CellInput::Text("001".into()));
        assert_eq!(g[1][1], CellInput::Text("North; head".into()));
        assert_eq!(g[1][2], CellInput::Number(1234.5));
        assert_eq!(g[2][2], CellInput::Number(-5.0));
        assert_eq!(parse_range("$B$2:A10"), Some(((1, 0), (9, 1))));
        assert_eq!(parse_range("B2"), None);
    }
}
