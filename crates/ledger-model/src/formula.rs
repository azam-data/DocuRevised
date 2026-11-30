//! Formula references by stable id.
//!
//! The user types and sees `A1` references: `B4`, `B2:B5`, `Rates!B4`. A cell
//! stores them by id, so they stay on the same data when rows and columns move
//! or a table is renamed: `[r12c4]` in the formula's own table, `[t3!r12c4]` in
//! another, `[r12c4:r15c4]` for a range (its two corners). A reference that
//! names no cell is stored as `#REF!`. Text in quotes is never touched.
//! `$` markers are dropped: an id reference is always absolute.

use crate::{ColId, Document, RowId, Table, TableId};

/// One stored reference: a cell, or a range given by two corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ref {
    /// `None` = the formula's own table.
    pub table: Option<TableId>,
    pub start: (RowId, ColId),
    /// The far corner of a range.
    pub end: Option<(RowId, ColId)>,
}

pub const REF_ERROR: &str = "#REF!";

/// Convert what the user typed in a cell of `own` (`=SUM(B2:B5)*Rates!C3`) to
/// the stored form. Table names match without regard to case. A range that
/// runs past the table's edge is cut at the edge; a cell outside the table,
/// or an unknown table, becomes `#REF!`. Stored references pass unchanged.
pub fn from_a1(doc: &Document, own: TableId, text: &str) -> String {
    let s: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c == '"' || c == '[' {
            let end = skip_literal(&s, i);
            out.extend(&s[i..end]);
            i = end;
        } else if c.is_ascii_digit() || (c == '.' && s.get(i + 1).is_some_and(char::is_ascii_digit)) {
            // A number such as 1E5 or 2.5: never a cell name.
            let end = run(&s, i, |c| c.is_ascii_alphanumeric() || c == '.');
            out.extend(&s[i..end]);
            i = end;
        } else if c == '\'' {
            let (name, after) = quoted_name(&s, i);
            match (s.get(after), parse_ref(&s, after + 1)) {
                (Some('!'), Some((end, a, b))) => {
                    out.push_str(&resolve(doc, own, Some(&name), a, b));
                    i = end;
                }
                _ => {
                    out.extend(&s[i..after.min(s.len())]);
                    i = after;
                }
            }
        } else if is_word(c) {
            let word_end = run(&s, i, is_word);
            if s.get(word_end) == Some(&'!') {
                let name: String = s[i..word_end].iter().collect();
                if let Some((end, a, b)) = parse_ref(&s, word_end + 1) {
                    out.push_str(&resolve(doc, own, Some(&name), a, b));
                    i = end;
                    continue;
                }
            } else if let Some((end, a, b)) = parse_ref(&s, i) {
                out.push_str(&resolve(doc, own, None, a, b));
                i = end;
                continue;
            }
            out.extend(&s[i..word_end]);
            i = word_end;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The stored formula of a cell in `own` as the user sees it: `=SUM(B2:B5)*Rates!C3`.
/// A reference to a deleted row, column or table shows as `#REF!`.
pub fn to_a1(doc: &Document, own: TableId, stored: &str) -> String {
    map_refs(stored, |r| {
        let tid = r.table.unwrap_or(own);
        let Some(t) = doc.tables.get(&tid) else {
            return REF_ERROR.into();
        };
        let Some(range) = range_a1(t, r) else {
            return REF_ERROR.into();
        };
        if tid == own { range } else { format!("{}!{range}", sheet_name(&t.name)) }
    })
}

/// `B4` or `B2:B5` for a reference into `t`, or `None` if a corner is gone.
pub fn range_a1(t: &Table, r: &Ref) -> Option<String> {
    let rows: Vec<RowId> = t.rows.clone();
    let cols: Vec<ColId> = t.columns.iter().map(|c| c.id).collect();
    range_at(&rows, &cols, r)
}

/// `B4` or `B2:B5` for a reference, given a table's rows and columns in
/// display order, or `None` if a corner is gone. A range's corners can change
/// sides when rows or columns move; the text always runs top left to bottom right.
pub fn range_at(rows: &[RowId], cols: &[ColId], r: &Ref) -> Option<String> {
    let at = |(row, col): (RowId, ColId)| {
        Some((rows.iter().position(|x| *x == row)?, cols.iter().position(|x| *x == col)?))
    };
    let a = at(r.start)?;
    match r.end {
        Some(e) => {
            let b = at(e)?;
            let (r0, r1) = (a.0.min(b.0), a.0.max(b.0));
            let (c0, c1) = (a.1.min(b.1), a.1.max(b.1));
            Some(format!("{}:{}", cell_name(r0, c0), cell_name(r1, c1)))
        }
        None => Some(cell_name(a.0, a.1)),
    }
}

/// Rewrite every stored reference with `f`; everything else is copied.
pub fn map_refs(stored: &str, mut f: impl FnMut(&Ref) -> String) -> String {
    let s: Vec<char> = stored.chars().collect();
    let mut out = String::with_capacity(stored.len());
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            '"' => {
                let end = skip_literal(&s, i);
                out.extend(&s[i..end]);
                i = end;
            }
            '[' => {
                let end = skip_literal(&s, i);
                let body: String = s[i + 1..end.saturating_sub(1).max(i + 1)].iter().collect();
                match parse_stored(&body) {
                    Some(r) if s.get(end - 1) == Some(&']') => out.push_str(&f(&r)),
                    _ => out.extend(&s[i..end]),
                }
                i = end;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The stored text of one reference, `[t3!r12c4:r15c4]`.
pub fn stored_ref(r: &Ref) -> String {
    let mut out = String::from("[");
    if let Some(t) = r.table {
        out.push_str(&format!("t{}!", t.0));
    }
    out.push_str(&format!("r{}c{}", r.start.0.0, r.start.1.0));
    if let Some((row, col)) = r.end {
        out.push_str(&format!(":r{}c{}", row.0, col.0));
    }
    out.push(']');
    out
}

/// Convert every formula in `doc` from `A1` text to the stored form (files
/// written before format 2, and the sample document).
pub fn convert_document_a1(doc: &mut Document) {
    let mut changes = vec![];
    for t in doc.tables.values() {
        for (&key, cell) in &t.cells {
            if let crate::CellInput::Formula(f) = &cell.input {
                let new = from_a1(doc, t.id, f);
                if &new != f {
                    changes.push((t.id, key, new));
                }
            }
        }
    }
    for (tid, key, new) in changes {
        if let Some(cell) = doc.tables.get_mut(&tid).and_then(|t| t.cells.get_mut(&key)) {
            cell.input = crate::CellInput::Formula(new);
        }
    }
}

/// Spreadsheet name of the cell at display position (row, col), 0-based: `B3`.
pub fn cell_name(row: usize, col: usize) -> String {
    format!("{}{}", col_letters(col), row + 1)
}

/// `A` for column 0, `Z` for 25, `AA` for 26.
pub fn col_letters(col: usize) -> String {
    let mut letters = String::new();
    let mut c = col + 1;
    while c > 0 {
        letters.insert(0, (b'A' + ((c - 1) % 26) as u8) as char);
        c = (c - 1) / 26;
    }
    letters
}

/// A table name as written before `!`: quoted when it could be read as a cell
/// name or holds anything but letters, digits and `_`.
pub fn sheet_name(name: &str) -> String {
    let plain = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let chars: Vec<char> = name.chars().collect();
    // Excel also reads R1C1 style names (`R2C3`, `R`, `C5`) as references, and then
    // cannot load a formula that uses them unquoted.
    let r1c1 = {
        let u = name.to_ascii_uppercase();
        let rest = u.strip_prefix('R').map(|r| r.trim_start_matches(|c: char| c.is_ascii_digit())).unwrap_or(&u);
        let rest = rest.strip_prefix('C').map(|r| r.trim_start_matches(|c: char| c.is_ascii_digit())).unwrap_or(rest);
        rest.is_empty()
    };
    let cellish = r1c1 || parse_ref(&chars, 0).is_some_and(|(end, _, _)| end == chars.len());
    if plain && !cellish { name.to_string() } else { format!("'{}'", name.replace('\'', "''")) }
}

// ---- Scanning -------------------------------------------------------------

/// A 1-based (row, column) position from `A1` text.
type Pos = (usize, usize);

const MAX_ROW: usize = 1_048_576;
const MAX_COL: usize = 16_384;

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$') || (!c.is_ascii() && c.is_alphanumeric())
}

fn run(s: &[char], from: usize, f: impl Fn(char) -> bool) -> usize {
    let mut i = from;
    while i < s.len() && f(s[i]) {
        i += 1;
    }
    i
}

/// End of a `"text"` literal (doubled quotes inside) or of a `[...]` token.
fn skip_literal(s: &[char], from: usize) -> usize {
    if s[from] == '[' {
        return s[from..].iter().position(|&c| c == ']').map_or(s.len(), |p| from + p + 1);
    }
    let mut i = from + 1;
    while i < s.len() {
        if s[i] == '"' {
            if s.get(i + 1) == Some(&'"') {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    s.len()
}

/// A `'quoted name'` starting at `from`: the name and the index after the closing quote.
fn quoted_name(s: &[char], from: usize) -> (String, usize) {
    let mut name = String::new();
    let mut i = from + 1;
    while i < s.len() {
        if s[i] == '\'' {
            if s.get(i + 1) == Some(&'\'') {
                name.push('\'');
                i += 2;
                continue;
            }
            return (name, i + 1);
        }
        name.push(s[i]);
        i += 1;
    }
    (name, s.len())
}

/// One cell name (`$B$12`) at `from`: its position and where it ends.
fn parse_cell(s: &[char], from: usize) -> Option<(usize, Pos)> {
    let mut i = from;
    if s.get(i) == Some(&'$') {
        i += 1;
    }
    let letters = run(s, i, |c| c.is_ascii_alphabetic());
    if letters == i || letters - i > 3 {
        return None;
    }
    let col = s[i..letters].iter().fold(0usize, |acc, c| acc * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1));
    i = letters;
    if s.get(i) == Some(&'$') {
        i += 1;
    }
    let digits = run(s, i, |c| c.is_ascii_digit());
    if digits == i {
        return None;
    }
    let row: usize = s[i..digits].iter().collect::<String>().parse().ok()?;
    // A cell name ends here: not part of a longer word, and not a function call.
    if s.get(digits).is_some_and(|&c| is_word(c) || c == '(' || c == '!') {
        return None;
    }
    ((1..=MAX_ROW).contains(&row) && col <= MAX_COL).then_some((digits, (row, col)))
}

/// A cell or a range (`B2:B5`) at `from`.
fn parse_ref(s: &[char], from: usize) -> Option<(usize, Pos, Option<Pos>)> {
    let (end, a) = parse_cell(s, from)?;
    if s.get(end) == Some(&':')
        && let Some((end2, b)) = parse_cell(s, end + 1)
    {
        return Some((end2, a, Some(b)));
    }
    Some((end, a, None))
}

/// The stored form of an `A1` reference typed in table `own`.
fn resolve(doc: &Document, own: TableId, sheet: Option<&str>, a: Pos, b: Option<Pos>) -> String {
    let table = match sheet {
        None => doc.tables.get(&own),
        Some(name) => doc.tables.values().find(|t| t.name.eq_ignore_ascii_case(name)),
    };
    let Some(t) = table else {
        return REF_ERROR.into();
    };
    let (nrows, ncols) = (t.rows.len(), t.columns.len());
    let id = |(r, c): Pos| (t.rows[r - 1], t.columns[c - 1].id);
    let (start, end) = match b {
        None if a.0 <= nrows && a.1 <= ncols => (a, None),
        None => return REF_ERROR.into(),
        Some(b) => {
            let top_left = (a.0.min(b.0), a.1.min(b.1));
            if top_left.0 > nrows || top_left.1 > ncols {
                return REF_ERROR.into();
            }
            (top_left, Some((a.0.max(b.0).min(nrows), a.1.max(b.1).min(ncols))))
        }
    };
    let r = Ref { table: (t.id != own).then_some(t.id), start: id(start), end: end.map(id) };
    stored_ref(&r)
}

/// `t3!r12c4:r15c4` (without brackets) to a reference.
fn parse_stored(body: &str) -> Option<Ref> {
    let (table, rest) = match body.split_once('!') {
        Some((t, rest)) => (Some(TableId(t.strip_prefix('t')?.parse().ok()?)), rest),
        None => (None, body),
    };
    let corner = |s: &str| -> Option<(RowId, ColId)> {
        let (r, c) = s.strip_prefix('r')?.split_once('c')?;
        Some((RowId(r.parse().ok()?), ColId(c.parse().ok()?)))
    };
    let (start, end) = match rest.split_once(':') {
        Some((a, b)) => (corner(a)?, Some(corner(b)?)),
        None => (corner(rest)?, None),
    };
    Some(Ref { table, start, end })
}
