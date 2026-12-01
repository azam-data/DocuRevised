//! Formulas that IronCalc would read only in part. IronCalc stops at the end of the
//! first complete expression and drops the rest without a word: `=1,21,654*2` reads
//! as `=1`, `=1)+2` as `=1`. Ledger shows such a formula as an error instead.

use std::collections::HashMap;

use ironcalc_base::expressions::parser::{Node, new_parser_english};
use ironcalc_base::expressions::types::CellReferenceRC;

/// The note shown for a formula that would be read only in part.
pub const CUT_MESSAGE: &str =
    "only the first part of this formula can be read and the rest would be ignored; check for a stray comma, bracket or space";

/// True when IronCalc would read only the start of `body` (engine formula text,
/// with or without `=`). `sheets` are the workbook's sheet names, so references
/// to them parse. Missing `)` at the end are not a cut: IronCalc closes them, as
/// Excel does when a formula is typed.
pub fn is_cut(body: &str, sheets: &[String]) -> bool {
    let body = body.trim();
    let body = body.strip_prefix('=').unwrap_or(body).trim();
    if body.is_empty() {
        return false;
    }
    let missing = match unclosed(body) {
        Unclosed::Open(n) => n,
        // A `)` that closes nothing ends the expression; what follows is dropped.
        Unclosed::Stray => return true,
        // An open quote is IronCalc's own syntax error.
        Unclosed::Quote => return false,
    };
    let full = format!("{body}{}", ")".repeat(missing));
    let mut parser = new_parser_english(sheets.to_vec(), vec![], HashMap::new());
    let context = CellReferenceRC { sheet: sheets.first().cloned().unwrap_or_default(), row: 1, column: 1 };
    let plain = parser.parse(&full, &context);
    if matches!(plain, Node::ParseErrorKind { .. }) {
        return false;
    }
    // Inside parentheses the expression must end at the wrapper's `)`, so text after
    // the first complete part becomes a syntax error.
    matches!(parser.parse(&format!("({full})"), &context), Node::ParseErrorKind { .. })
}

enum Unclosed {
    Open(usize),
    Stray,
    Quote,
}

/// How many `(` outside quoted text and quoted sheet names are left open at the end.
fn unclosed(f: &str) -> Unclosed {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    for c in f.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return Unclosed::Stray,
            },
            _ => {}
        }
    }
    if quote.is_some() { Unclosed::Quote } else { Unclosed::Open(depth) }
}

#[cfg(test)]
mod tests {
    use super::is_cut;

    fn cut(f: &str) -> bool {
        is_cut(f, &["t_1".to_string(), "t_2".to_string()])
    }

    #[test]
    fn whole_formulas_are_not_cut() {
        for f in ["=1+2", "=SUM(B2:B5)*2", "=sum(B2:B3", "=SUM('t_2'!B2:B3)", "=IF(A1>0,\"a, b\",\"c)\")", "=-A1%", "=", "=\"x"] {
            assert!(!cut(f), "{f}");
        }
    }

    #[test]
    fn text_after_the_first_part_is_a_cut() {
        for f in ["=1,21,654*2", "=1)+2", "=SUM(B2:B3) 5", "=A1 B", "=2*3)"] {
            assert!(cut(f), "{f}");
        }
    }
}
