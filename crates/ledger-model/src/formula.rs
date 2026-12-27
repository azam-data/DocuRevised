//! Formula references by stable id.
//!
//! The user types and sees `A1` references: `B4`, `B2:B5`, `Rates!B4`. A cell
//! stores them by id, so they stay on the same data when rows and columns move
//! or a table is renamed: `[r12c4]` in the formula's own table, `[t3!r12c4]` in
//! another, `[r12c4:r15c4]` for a range (its two corners). A reference that
//! names no cell is stored as `#REF!`. Text in quotes is never touched.
//! `$` markers are kept (`[$r12c$4]`): they say which part stays put when a
//! formula is filled or copied ([`shift`]). Whole columns (`B:D`) are stored
//! by column alone, `[c4:c6]`, and mean the body rows: no header or total row.

use crate::{ColId, Document, RowId, Table, TableId};

/// One stored reference: a cell, or a range given by two corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ref {
    /// `None` = the formula's own table.
    pub table: Option<TableId>,
    pub start: (RowId, ColId),
    /// The far corner of a range.
    pub end: Option<(RowId, ColId)>,
    /// The `$` markers: [`ABS_ROW`] and [`ABS_COL`] for the start corner, and
    /// the same shifted by two bits for the end corner.
    pub abs: u8,
}

pub const ABS_ROW: u8 = 1;
pub const ABS_COL: u8 = 2;

/// The row id of a whole-column reference: no row has it (ids start at 1).
pub const ALL_ROWS: RowId = RowId(0);

impl Ref {
    /// Whether this is a whole-column reference (`B:B`).
    pub fn is_columns(&self) -> bool {
        self.start.0 == ALL_ROWS
    }

    /// The display positions this covers in `t` (first and last row, first and
    /// last column), or `None` if a corner is gone or a column has no body row.
    pub fn span_in(&self, t: &Table) -> Option<((usize, usize), (usize, usize))> {
        let end = self.end.unwrap_or(self.start);
        let (a, b) = (t.col_index(self.start.1)?, t.col_index(end.1)?);
        let cols = (a.min(b), a.max(b));
        let rows = if self.is_columns() {
            let body = body_rows(t);
            (body.start, body.end.checked_sub(1).filter(|e| *e >= body.start)?)
        } else {
            let (a, b) = (t.row_index(self.start.0)?, t.row_index(end.0)?);
            (a.min(b), a.max(b))
        };
        Some((rows, cols))
    }
}

/// The rows of `t` that a whole column means: all but the header and total rows.
pub fn body_rows(t: &Table) -> std::ops::Range<usize> {
    let total = usize::from(t.style.total_row && t.rows.len() > t.header_rows as usize);
    let start = (t.header_rows as usize).min(t.rows.len());
    start..t.rows.len().saturating_sub(total).max(start)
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
                (Some('!'), Some((end, found))) => {
                    match resolve(doc, own, Some(&name), found) {
                        Some(x) => out.push_str(&x),
                        // Kept as typed.
                        None => out.extend(&s[i..end]),
                    }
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
                if let Some((end, found)) = parse_ref(&s, word_end + 1) {
                    match resolve(doc, own, Some(&name), found) {
                        Some(x) => out.push_str(&x),
                        // Kept as typed.
                        None => out.extend(&s[i..end]),
                    }
                    i = end;
                    continue;
                }
            } else if let Some((end, found)) = parse_ref(&s, i) {
                match resolve(doc, own, None, found) {
                    Some(x) => out.push_str(&x),
                    // Kept as typed.
                    None => out.extend(&s[i..end]),
                }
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

/// `B4`, `B2:B5` or `B:C` for a reference into `t`, or `None` if a corner is gone.
pub fn range_a1(t: &Table, r: &Ref) -> Option<String> {
    let rows: Vec<RowId> = t.rows.clone();
    let cols: Vec<ColId> = t.columns.iter().map(|c| c.id).collect();
    range_at(&rows, &cols, body_rows(t), r)
}

/// The text of a reference for the engine or the screen, given a table's rows
/// and columns in display order, or `None` if a corner is gone. A range's
/// corners can change sides when rows or columns move; the text always runs
/// top left to bottom right. A whole column is written `B:C`; see [`cells_at`]
/// for the cells it means.
pub fn range_at(rows: &[RowId], cols: &[ColId], body: std::ops::Range<usize>, r: &Ref) -> Option<String> {
    if r.is_columns() {
        let (first, last) = columns_at(cols, r)?;
        // A column with no body row has nothing to show but keeps its name.
        let _ = (rows, body);
        return Some(format!("{}:{}", col_text(first.0, first.1), col_text(last.0, last.1)));
    }
    let at = |(row, col): (RowId, ColId)| {
        Some((rows.iter().position(|x| *x == row)?, cols.iter().position(|x| *x == col)?))
    };
    let (ar, ac) = (r.abs & ABS_ROW != 0, r.abs & ABS_COL != 0);
    let a = at(r.start)?;
    match r.end {
        Some(e) => {
            let b = at(e)?;
            let (br, bc) = (r.abs & (ABS_ROW << 2) != 0, r.abs & (ABS_COL << 2) != 0);
            // Each `$` follows its own row or column when the corners swap.
            let (r0, r1) = if a.0 <= b.0 { ((a.0, ar), (b.0, br)) } else { ((b.0, br), (a.0, ar)) };
            let (c0, c1) = if a.1 <= b.1 { ((a.1, ac), (b.1, bc)) } else { ((b.1, bc), (a.1, ac)) };
            Some(format!("{}:{}", marked_name(r0, c0), marked_name(r1, c1)))
        }
        None => Some(marked_name((a.0, ar), (a.1, ac))),
    }
}

/// As [`range_at`], with a whole column written as the body cells it means
/// (`B2:B9`), for the engine and for Excel. A table with no header or total row
/// keeps `B:B`, which counts as Excel does. `None` when it has no body cell.
pub fn cells_at(rows: &[RowId], cols: &[ColId], body: std::ops::Range<usize>, r: &Ref) -> Option<String> {
    if !r.is_columns() || body == (0..rows.len()) {
        return range_at(rows, cols, body, r);
    }
    let (first, last) = columns_at(cols, r)?;
    let end = body.end.checked_sub(1).filter(|e| *e >= body.start)?;
    Some(format!("{}:{}", marked_name((body.start, true), first), marked_name((end, true), last)))
}

/// The first and last columns of a whole-column reference, with their `$`.
fn columns_at(cols: &[ColId], r: &Ref) -> Option<((usize, bool), (usize, bool))> {
    let end = r.end.unwrap_or(r.start);
    let a = (cols.iter().position(|x| *x == r.start.1)?, r.abs & ABS_COL != 0);
    let b = (cols.iter().position(|x| *x == end.1)?, r.abs & (ABS_COL << 2) != 0);
    Some(if a.0 <= b.0 { (a, b) } else { (b, a) })
}

fn col_text(col: usize, fixed: bool) -> String {
    format!("{}{}", if fixed { "$" } else { "" }, col_letters(col))
}

fn marked_name((row, fixed_row): (usize, bool), (col, fixed_col): (usize, bool)) -> String {
    format!("{}{}{}", col_text(col, fixed_col), if fixed_row { "$" } else { "" }, row + 1)
}

/// [`to_a1`] with whole columns written as their body cells, for Excel, whose
/// own whole column would take in the header and total rows.
pub fn to_a1_cells(doc: &Document, own: TableId, stored: &str) -> String {
    map_refs(stored, |r| {
        let tid = r.table.unwrap_or(own);
        let text = doc.tables.get(&tid).and_then(|t| {
            let cols: Vec<ColId> = t.columns.iter().map(|c| c.id).collect();
            Some((t, cells_at(&t.rows, &cols, body_rows(t), r)?))
        });
        match text {
            Some((_, range)) if tid == own => range,
            Some((t, range)) => format!("{}!{range}", sheet_name(&t.name)),
            None => REF_ERROR.into(),
        }
    })
}

/// The stored formula of a cell of `own`, moved `rows` down and `cols` right,
/// as when it is filled or copied there: every reference moves as far, except
/// the parts marked `$`. A reference pushed off its table becomes `#REF!`.
pub fn shift(doc: &Document, own: TableId, stored: &str, rows: isize, cols: isize) -> String {
    map_refs(stored, |r| {
        let Some(t) = doc.tables.get(&r.table.unwrap_or(own)) else { return REF_ERROR.into() };
        let corner = |(row, col): (RowId, ColId), abs: u8| -> Option<(RowId, ColId)> {
            let row = if row == ALL_ROWS || abs & ABS_ROW != 0 {
                row
            } else {
                *t.rows.get(t.row_index(row)?.checked_add_signed(rows)?)?
            };
            let col = if abs & ABS_COL != 0 { col } else { t.columns.get(t.col_index(col)?.checked_add_signed(cols)?)?.id };
            Some((row, col))
        };
        let start = corner(r.start, r.abs);
        let end = r.end.map(|e| corner(e, r.abs >> 2));
        match (start, end) {
            (Some(start), None) => stored_ref(&Ref { start, end: None, ..*r }),
            (Some(start), Some(Some(end))) => stored_ref(&Ref { start, end: Some(end), ..*r }),
            _ => REF_ERROR.into(),
        }
    })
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
    let corner = |(row, col): (RowId, ColId), abs: u8| {
        let mark = |bit| if abs & bit != 0 { "$" } else { "" };
        let row = if row == ALL_ROWS { String::new() } else { format!("{}r{}", mark(ABS_ROW), row.0) };
        format!("{row}{}c{}", mark(ABS_COL), col.0)
    };
    out.push_str(&corner(r.start, r.abs));
    if let Some(end) = r.end {
        out.push(':');
        out.push_str(&corner(end, r.abs >> 2));
    }
    out.push(']');
    out
}

/// Whether `name` can name a range: letters, digits, `_` and `.`, starting with
/// a letter or `_`, and nothing a formula already reads another way (a cell, a
/// column pair, `TRUE`, `FALSE`, a table).
pub fn valid_range_name(doc: &Document, name: &str) -> bool {
    let chars: Vec<char> = name.chars().collect();
    chars.first().is_some_and(|c| c.is_ascii_alphabetic() || *c == '_')
        && chars.len() <= 100
        && chars.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
        // Quoting is what `sheet_name` does to anything read as a cell or R1C1.
        && !sheet_name(&name.replace('.', "_")).starts_with('\'')
        && !["TRUE", "FALSE"].iter().any(|w| name.eq_ignore_ascii_case(w))
        && doc.table_by_name(name).is_none()
}

/// The stored formula with each named range replaced by the reference it
/// stands for. Names are matched without regard to case; a function call, a
/// sheet name and quoted text are left alone.
pub fn expand_names<'a>(doc: &Document, stored: &'a str) -> std::borrow::Cow<'a, str> {
    if doc.names.is_empty() {
        return stored.into();
    }
    let s: Vec<char> = stored.chars().collect();
    let mut out = String::with_capacity(stored.len());
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c == '"' || c == '[' {
            let end = skip_literal(&s, i);
            out.extend(&s[i..end]);
            i = end;
        } else if c == '\'' {
            let (_, after) = quoted_name(&s, i);
            out.extend(&s[i..after.min(s.len())]);
            i = after;
        } else if is_word(c) {
            let end = run(&s, i, is_word);
            let word: String = s[i..end].iter().collect();
            let call = s.get(end).is_some_and(|c| *c == '(' || *c == '!') || (i > 0 && s[i - 1] == '!');
            match doc.names.iter().find(|(n, _)| !call && n.eq_ignore_ascii_case(&word)) {
                Some((_, target)) => out.push_str(target),
                None => out.push_str(&word),
            }
            i = end;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out.into()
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
    let cellish = r1c1 || parse_ref(&chars, 0).is_some_and(|(end, _)| end == chars.len());
    if plain && !cellish { name.to_string() } else { format!("'{}'", name.replace('\'', "''")) }
}

// ---- Scanning -------------------------------------------------------------

/// A 1-based (row, column) position from `A1` text.
type Pos = (usize, usize);

/// A reference found in `A1` text.
enum Found {
    /// A cell and, for a range, the far corner; with each corner's `$` bits.
    Cells((Pos, u8), Option<(Pos, u8)>),
    /// Whole columns, first and last, with their `$` marks.
    Columns((usize, bool), (usize, bool)),
}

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

/// One cell name (`$B$12`) at `from`: where it ends, its position and `$` bits.
fn parse_cell(s: &[char], from: usize) -> Option<(usize, Pos, u8)> {
    let (mut i, col, fixed_col) = parse_column(s, from)?;
    let fixed_row = s.get(i) == Some(&'$');
    if fixed_row {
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
    let abs = if fixed_row { ABS_ROW } else { 0 } | if fixed_col { ABS_COL } else { 0 };
    (1..=MAX_ROW).contains(&row).then_some((digits, (row, col), abs))
}

/// Column letters (`$B`) at `from`: where they end, the column and its `$`.
fn parse_column(s: &[char], from: usize) -> Option<(usize, usize, bool)> {
    let fixed = s.get(from) == Some(&'$');
    let i = from + usize::from(fixed);
    let letters = run(s, i, |c| c.is_ascii_alphabetic());
    if letters == i || letters - i > 3 {
        return None;
    }
    let col = s[i..letters].iter().fold(0usize, |acc, c| acc * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1));
    (col <= MAX_COL).then_some((letters, col, fixed))
}

/// A cell, a range (`B2:B5`) or whole columns (`B:C`) at `from`.
fn parse_ref(s: &[char], from: usize) -> Option<(usize, Found)> {
    if let Some((end, a, abs)) = parse_cell(s, from) {
        if s.get(end) == Some(&':')
            && let Some((end2, b, abs2)) = parse_cell(s, end + 1)
        {
            return Some((end2, Found::Cells((a, abs), Some((b, abs2)))));
        }
        return Some((end, Found::Cells((a, abs), None)));
    }
    let (colon, a, fa) = parse_column(s, from)?;
    if s.get(colon) != Some(&':') {
        return None;
    }
    let (end, b, fb) = parse_column(s, colon + 1)?;
    if s.get(end).is_some_and(|&c| is_word(c) || c == '(' || c == '!') {
        return None;
    }
    Some((end, Found::Columns((a, fa), (b, fb))))
}

/// The stored form of an `A1` reference typed in table `own`.
fn resolve(doc: &Document, own: TableId, sheet: Option<&str>, found: Found) -> Option<String> {
    let table = match sheet {
        None => doc.tables.get(&own),
        Some(name) => doc.tables.values().find(|t| t.name.eq_ignore_ascii_case(name)),
    };
    let Some(t) = table else {
        return Some(REF_ERROR.into());
    };
    let (nrows, ncols) = (t.rows.len(), t.columns.len());
    let other = (t.id != own).then_some(t.id);
    let r = match found {
        Found::Cells((a, abs), None) => {
            if a.0 > nrows || a.1 > ncols {
                return Some(REF_ERROR.into());
            }
            Ref { table: other, start: (t.rows[a.0 - 1], t.columns[a.1 - 1].id), end: None, abs }
        }
        Found::Cells((a, fa), Some((b, fb))) => {
            // Top left and bottom right, each `$` staying with its row or column.
            let (r0, r1) = if a.0 <= b.0 { ((a.0, fa), (b.0, fb)) } else { ((b.0, fb), (a.0, fa)) };
            let (c0, c1) = if a.1 <= b.1 { ((a.1, fa), (b.1, fb)) } else { ((b.1, fb), (a.1, fa)) };
            if r0.0 > nrows || c0.0 > ncols {
                return Some(REF_ERROR.into());
            }
            let start = (t.rows[r0.0 - 1], t.columns[c0.0 - 1].id);
            let end = (t.rows[r1.0.min(nrows) - 1], t.columns[c1.0.min(ncols) - 1].id);
            let abs = (r0.1 & ABS_ROW) | (c0.1 & ABS_COL) | ((r1.1 & ABS_ROW) << 2) | ((c1.1 & ABS_COL) << 2);
            Ref { table: other, start, end: Some(end), abs }
        }
        Found::Columns(a, b) => {
            let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
            // Columns past the table's edge are not this table's: leave them.
            if b.0 > ncols {
                return None;
            }
            let start = (ALL_ROWS, t.columns[a.0 - 1].id);
            let end = (ALL_ROWS, t.columns[b.0 - 1].id);
            let abs = if a.1 { ABS_COL } else { 0 } | if b.1 { ABS_COL << 2 } else { 0 };
            Ref { table: other, start, end: Some(end), abs }
        }
    };
    Some(stored_ref(&r))
}

/// `t3!r12c4:r15c4` (without brackets) to a reference.
fn parse_stored(body: &str) -> Option<Ref> {
    let (table, rest) = match body.split_once('!') {
        Some((t, rest)) => (Some(TableId(t.strip_prefix('t')?.parse().ok()?)), rest),
        None => (None, body),
    };
    // A corner and its `$` bits: `$r12c$4`, or `c4` for a whole column.
    let corner = |s: &str| -> Option<((RowId, ColId), u8)> {
        let (r, c) = s.split_once('c')?;
        let c_fixed = r.ends_with('$');
        let r = r.strip_suffix('$').unwrap_or(r);
        let (r_fixed, r) = match r.strip_prefix('$') {
            Some(rest) => (true, rest),
            None => (false, r),
        };
        let row = if r.is_empty() { ALL_ROWS } else { RowId(r.strip_prefix('r')?.parse().ok()?) };
        let abs = if r_fixed { ABS_ROW } else { 0 } | if c_fixed { ABS_COL } else { 0 };
        Some(((row, ColId(c.parse().ok()?)), abs))
    };
    let (start, end, abs) = match rest.split_once(':') {
        Some((a, b)) => {
            let ((a, fa), (b, fb)) = (corner(a)?, corner(b)?);
            (a, Some(b), fa | (fb << 2))
        }
        None => {
            let (a, fa) = corner(rest)?;
            (a, None, fa)
        }
    };
    Some(Ref { table, start, end, abs })
}
