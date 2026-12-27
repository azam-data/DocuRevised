//! Formula entry without egui: when a click on a cell should insert a reference
//! into the formula being typed, the reference text itself, what a cell shows
//! with View > Show formulas on, and the note that explains an error value.

use std::ops::Range;

use ledger_calc::Value;
use ledger_model::{CellInput, ColId, Document, RowId, Table, TableId, TableKind, formula};

use crate::number_format::shown;
use crate::session::Session;
use crate::table_edit::edit_text;

/// Characters after which a formula expects an operand, so a click on a cell
/// inserts a reference instead of leaving the cell.
const OPERATORS: &str = "=(,+-*/^&<>:;";

/// Whether a click on a cell, with the caret at char `caret` of `text`, inserts
/// a reference: the text is a formula and the caret follows an operator (spaces
/// skipped). `pointed` is the reference a previous click inserted; a click
/// right after it replaces it.
pub fn wants_ref(text: &str, caret: usize, pointed: Option<&Range<usize>>) -> bool {
    if !text.starts_with('=') {
        return false;
    }
    if pointed.is_some_and(|p| p.end == caret && p.end <= text.chars().count()) {
        return true;
    }
    let before: Vec<char> = text.chars().take(caret).collect();
    before
        .iter()
        .rev()
        .find(|c| !c.is_whitespace())
        .is_some_and(|c| OPERATORS.contains(*c))
}

/// The reference a formula in table `own` uses for cells (`a` to `b`, display
/// positions, inclusive) of `target`: `B4`, `B2:B5`, or `Rates!B4` from another
/// table. `None` for a presentation table, which cannot be referenced.
pub fn ref_text(
    own: TableId,
    target: &Table,
    a: (usize, usize),
    b: (usize, usize),
) -> Option<String> {
    if target.kind != TableKind::Computational {
        return None;
    }
    let (r0, r1) = (a.0.min(b.0), a.0.max(b.0));
    let (c0, c1) = (a.1.min(b.1), a.1.max(b.1));
    let mut s = formula::cell_name(r0, c0);
    if (r0, c0) != (r1, c1) {
        s = format!("{s}:{}", formula::cell_name(r1, c1));
    }
    Some(if target.id == own {
        s
    } else {
        format!("{}!{s}", formula::sheet_name(&target.name))
    })
}

/// Put `reference` into `text` at char `caret`, or in place of the chars in
/// `replace`. Returns the new text and the chars the reference now covers.
pub fn put_ref(
    text: &str,
    caret: usize,
    replace: Option<Range<usize>>,
    reference: &str,
) -> (String, Range<usize>) {
    let chars: Vec<char> = text.chars().collect();
    let span = replace
        .filter(|r| r.start <= r.end && r.end <= chars.len())
        .unwrap_or(caret..caret);
    let span = span.start.min(chars.len())..span.end.min(chars.len());
    let mut out: String = chars[..span.start].iter().collect();
    out.push_str(reference);
    out.extend(&chars[span.end..]);
    let start = span.start;
    (out, start..start + reference.chars().count())
}

/// The cell's name with its table, for the formula bar: `Rates!B4`.
pub fn cell_label(t: &Table, r: usize, c: usize) -> String {
    format!(
        "{}!{}",
        formula::sheet_name(&t.name),
        formula::cell_name(r, c)
    )
}

impl Session {
    /// What a cell shows: its value under its format, or with View > Show
    /// formulas on, a formula as it is typed (`=SUM(B2:B5)`).
    pub fn cell_text(&self, t: &Table, row: RowId, col: ColId, input: &CellInput) -> String {
        match input {
            CellInput::Formula(_) if self.show_formulas => edit_text(&self.doc, t.id, input),
            CellInput::Blank if self.show_formulas => String::new(),
            _ => shown(self.calc(), t, row, col, input),
        }
    }

    /// What to say about a cell under the pointer: its error, or which formula
    /// fills it (D8).
    pub fn cell_note(&self, table: TableId, row: RowId, col: ColId) -> Option<String> {
        self.error_note(table, row, col).or_else(|| {
            let from = self.calc().filled_from(table, row, col)?;
            let t = self.doc.tables.get(&table)?;
            let at = formula::cell_name(t.row_index(from.row)?, t.col_index(from.col)?);
            Some(format!("Filled by the formula in {at}"))
        })
    }

    /// For a cell whose value is an error: the code, the reason and the cell it
    /// started in, e.g. `#DIV/0! from Rates!B2: Divide by 0`.
    pub fn error_note(&self, table: TableId, row: RowId, col: ColId) -> Option<String> {
        let Some(Value::Error(e)) = self.calc().value(table, row, col) else {
            return None;
        };
        let code = e.kind.code();
        let reason = if e.message.is_empty() {
            default_reason(code)
        } else {
            e.message.clone()
        };
        let place = e.origin.and_then(|o| {
            if (o.table, o.row, o.col) == (table, row, col) {
                return Some("in this cell".to_string());
            }
            let t = self.doc.tables.get(&o.table)?;
            let at = formula::cell_name(t.row_index(o.row)?, t.col_index(o.col)?);
            Some(if o.table == table {
                format!("from {at}")
            } else {
                format!("from {}!{at}", formula::sheet_name(&t.name))
            })
        });
        Some(match place {
            Some(p) => format!("{code} {p}: {reason}"),
            None => format!("{code}: {reason}"),
        })
    }
}

fn default_reason(code: &str) -> String {
    match code {
        "#DIV/0!" => "division by zero",
        "#REF!" => "a referenced row, column or table was deleted",
        "#CYCLE!" => "the formula depends on its own result",
        "#VALUE!" => "a value has the wrong type",
        "#NAME?" => "unknown function or name",
        _ => "the formula could not be calculated",
    }
    .into()
}

/// Whether `doc` has a computational table `id` (only those can be referenced).
pub fn can_reference(doc: &Document, id: TableId) -> bool {
    doc.tables
        .get(&id)
        .is_some_and(|t| t.kind == TableKind::Computational)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_go_in_after_operators_only() {
        assert!(wants_ref("=", 1, None));
        assert!(wants_ref("=SUM(", 5, None));
        assert!(wants_ref("=A1 + ", 6, None));
        assert!(!wants_ref("=A1", 3, None));
        assert!(!wants_ref("12", 2, None));
        assert!(
            !wants_ref("=SUM(", 2, None),
            "caret inside the function name"
        );
        assert!(
            wants_ref("=A1", 3, Some(&(1..3))),
            "right after a pointed reference"
        );
    }

    #[test]
    fn a_reference_is_inserted_or_replaces_the_last_one() {
        let (s, span) = put_ref("=SUM()", 5, None, "B2");
        assert_eq!((s.as_str(), span.clone()), ("=SUM(B2)", 5..7));
        let (s, span) = put_ref(&s, 7, Some(span), "B2:B5");
        assert_eq!((s.as_str(), span), ("=SUM(B2:B5)", 5..10));
        assert_eq!(
            put_ref("=1+", 99, None, "A1").0,
            "=1+A1",
            "caret past the end is clamped"
        );
    }
}
