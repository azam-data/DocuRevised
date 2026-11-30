//! Formula text for an .xlsx file. Excel throws a formula away ("Removed Records:
//! Formula from /xl/worksheets/sheetN.xml") when it cannot read it, and then asks to
//! repair the whole workbook. So a formula is parsed here first, with IronCalc's
//! parser, and written back the way IronCalc's own xlsx export writes it: quoted sheet
//! names, upper-case functions, `_xlfn.` prefixes for newer functions.

use std::collections::HashMap;

use ironcalc_base::expressions::parser::stringify::to_excel_string;
use ironcalc_base::expressions::parser::{Node, new_parser_english};
use ironcalc_base::expressions::types::CellReferenceRC;

/// The formula `a1` (`=SUM(B2:B5)*Rates!C3`, as the user sees it) of the cell at
/// `row`, `col` (0-based) of sheet `own`, as Excel stores it, without the `=`.
/// `sheets` are all sheet names of the workbook. `None` when Excel could not read
/// it: a syntax error, an unknown function or name, a reference to a missing sheet.
pub fn excel_formula(a1: &str, sheets: &[String], own: &str, row: usize, col: usize) -> Option<String> {
    let body = a1.trim().strip_prefix('=').unwrap_or(a1.trim()).trim();
    if body.is_empty() {
        return None;
    }
    // IronCalc stops at the end of the first complete expression and drops the rest
    // (`=1,21,654*2` reads as `1`). Inside parentheses the rest is a syntax error, and
    // balanced parentheses keep the wrapper's `)` the last thing read.
    // Like Excel when a formula is typed, missing `)` at the end are added: IronCalc
    // reads `=sum(B2:B3` as `=SUM(B2:B3)`, Excel's file reader rejects it.
    let missing = unclosed(body)?;
    let body = format!("{body}{}", ")".repeat(missing));
    let body = body.as_str();
    let mut parser = new_parser_english(sheets.to_vec(), vec![], HashMap::new());
    let context = CellReferenceRC { sheet: own.to_string(), row: row as i32 + 1, column: col as i32 + 1 };
    let node = parser.parse(&format!("({body})"), &context);
    if !readable(&node) {
        return None;
    }
    let text = to_excel_string(&node, &context);
    let text = text.strip_prefix('=').unwrap_or(&text).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// How many `(` outside quoted text and quoted sheet names are left open at the end,
/// or `None` when a `)` closes nothing or a quote is left open.
fn unclosed(f: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    for c in f.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    quote.is_none().then_some(depth)
}

/// True when every part of the formula is something Excel reads without a defined
/// name, a table or a lambda (none of which the workbook has).
fn readable(node: &Node) -> bool {
    use Node::*;
    match node {
        BooleanKind(_) | NumberKind(_) | StringKind(_) | ReferenceKind { .. } | RangeKind { .. } | ArrayKind(_)
        | ErrorKind(_) | EmptyArgKind => true,
        OpRangeKind { left, right }
        | OpConcatenateKind { left, right }
        | OpSumKind { left, right, .. }
        | OpProductKind { left, right, .. }
        | OpPowerKind { left, right }
        | CompareKind { left, right, .. } => readable(left) && readable(right),
        UnaryKind { right, .. } => readable(right),
        ImplicitIntersection { child, .. } => readable(child),
        FunctionKind { args, .. } => args.iter().all(readable),
        WrongReferenceKind { .. }
        | WrongRangeKind { .. }
        | LambdaDefKind { .. }
        | LambdaCallKind { .. }
        | NamedFunctionKind { .. }
        | DefinedNameKind(_)
        | TableNameKind(_)
        | NamedVariableKind { .. }
        | SpillRangeOperator { .. }
        | ParseErrorKind { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::excel_formula;

    fn x(f: &str) -> Option<String> {
        let sheets = vec!["Rates".to_string(), "Sheet1_2".to_string(), "R2C3".to_string(), "Branch data".to_string()];
        excel_formula(f, &sheets, "Rates", 5, 1)
    }

    #[test]
    fn excel_text() {
        assert_eq!(x("=SUM(B2:B5)").as_deref(), Some("SUM(B2:B5)"));
        assert_eq!(x("=sum(b2:b5)").as_deref(), Some("SUM(B2:B5)"));
        assert_eq!(x("=B2*2%").as_deref(), Some("B2*2%"));
        assert_eq!(x("=Sheet1_2!B3+'Branch data'!C4").as_deref(), Some("Sheet1_2!B3+'Branch data'!C4"));
        assert_eq!(x("='R2C3'!A1").as_deref(), Some("'R2C3'!A1"));
        assert_eq!(x("=CONCAT(\"a\",B2)").as_deref(), Some("_xlfn.CONCAT(\"a\",B2)"));
        assert_eq!(x("=1/0").as_deref(), Some("1/0"));
        assert_eq!(x("=#REF!+1").as_deref(), Some("#REF!+1"));
        // Missing `)` at the end are added, as Excel does when the formula is typed.
        assert_eq!(x("=sum(B2:B3").as_deref(), Some("SUM(B2:B3)"));
        assert_eq!(x("=ROUND(SUM(B2:B3),2").as_deref(), Some("ROUND(SUM(B2:B3),2)"));
    }

    #[test]
    fn unreadable() {
        for f in ["=", "= ", "=B2+", "=SUM(B2+", "=FOO(1)", "=Missing!A1", "=myname*2", "=1,000", "=1,21,654*2", "=B2)", "=B2,B3", "=1 2", "=SUM(B2:B3),", "=\"a"] {
            assert_eq!(x(f), None, "{f}");
        }
    }
}
