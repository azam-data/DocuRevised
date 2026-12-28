//! Ledger's number formats and display units as Excel format codes (P14-S2).

const LAKH: &str = "#,##,##0";

/// Excel's code for a cell with format `code` showing `value` divided by
/// `factor` (the table's display unit).
///
/// Excel divides by thousand or million with trailing commas; it cannot divide
/// by lakh or crore, so those keep the full figure. It has no lakh grouping
/// either: a positive figure gets it through conditions, a negative one keeps
/// its brackets or sign with Excel's own grouping.
pub(crate) fn excel_code(code: Option<&str>, value: Option<f64>, factor: f64) -> Option<String> {
    let commas = if factor == 1e3 {
        ","
    } else if factor == 1e6 {
        ",,"
    } else {
        ""
    };
    if !commas.is_empty() {
        let code = code.unwrap_or("#,##0.00").replace(LAKH, "#,##0");
        return Some(sections(&code).iter().map(|s| scaled(s, commas)).collect::<Vec<_>>().join(";"));
    }
    let code = code?;
    if !code.contains(LAKH) {
        return Some(code.to_string());
    }
    if value.is_some_and(|v| v < 0.0) {
        return Some(code.replace(LAKH, "#,##0"));
    }
    // The part for positive figures, with what surrounds the digits.
    let positive = sections(code).swap_remove(0);
    let with = |digits: &str| positive.replace(LAKH, digits);
    Some(format!("[>=10000000]{};[>=100000]{};{}", with("##\\,##\\,##\\,##0"), with("##\\,##\\,##0"), with("##,##0")))
}

/// The `;` separated parts of a code, quotes respected.
fn sections(code: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in code.chars() {
        quoted ^= c == '"';
        match out.last_mut() {
            Some(s) if c != ';' || quoted => s.push(c),
            _ => out.push(String::new()),
        }
    }
    out
}

/// `commas` after the last digit of a section (none in a text part such as a dash).
fn scaled(section: &str, commas: &str) -> String {
    let mut quoted = false;
    let mut last = None;
    for (i, c) in section.char_indices() {
        quoted ^= c == '"';
        if !quoted && matches!(c, '0' | '#') {
            last = Some(i + 1);
        }
    }
    let mut out = section.to_string();
    if let Some(i) = last {
        out.insert_str(i, commas);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let code = |c, v, f| excel_code(Some(c), v, f).unwrap();
        assert_eq!(code("#,##0.00", None, 1.0), "#,##0.00");
        assert_eq!(code("#,##0.00;(#,##0.00);\"-\"", None, 1e6), "#,##0.00,,;(#,##0.00,,);\"-\"");
        assert_eq!(code("#,##,##0", Some(5.0), 1e3), "#,##0,");
        assert_eq!(code("#,##,##0.00", Some(5.0), 1.0), "[>=10000000]##\\,##\\,##\\,##0.00;[>=100000]##\\,##\\,##0.00;##,##0.00");
        assert_eq!(code("#,##,##0;(#,##,##0)", Some(-5.0), 1.0), "#,##0;(#,##0)");
        assert_eq!(excel_code(None, Some(1.0), 1.0), None);
    }
}
