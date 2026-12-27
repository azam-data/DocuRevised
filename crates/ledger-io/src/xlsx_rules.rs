//! Conditional formatting (P11-S7) as Excel's own rules, so it keeps working
//! when a number changes in Excel.

use ledger_model::{Document, Table, TableId, Test, formula};
use rust_xlsxwriter::{
    ConditionalFormatCell, ConditionalFormatCellRule, ConditionalFormatValue, Format, Formula, Worksheet, XlsxError,
};

/// A limit as Excel takes it: the number, or the cell it refers to.
fn limit(doc: &Document, t: &Table, sheets: &[String], text: &str) -> Option<ConditionalFormatValue> {
    if let Ok(n) = text.parse::<f64>() {
        return Some(n.into());
    }
    let a1 = formula::to_a1(doc, TableId(t.id.0), &format!("={text}"));
    let excel = ledger_calc::excel::excel_formula(&a1, sheets, &t.name, 0, 0)?;
    Some(Formula::new(excel).into())
}

pub(crate) fn write(ws: &mut Worksheet, doc: &Document, t: &Table, sheets: &[String]) -> Result<(), XlsxError> {
    // Excel lets the first rule win; here the later one does.
    for rule in doc.rules.iter().rev() {
        let mut range = None;
        formula::map_refs(&rule.range, |r| {
            range = Some(*r);
            String::new()
        });
        let Some(((r0, r1), (c0, c1))) = range.filter(|r| r.table == Some(t.id)).and_then(|r| r.span_in(t)) else {
            continue;
        };
        let at = |x: &str| limit(doc, t, sheets, x);
        let test = match &rule.test {
            Test::Negative => Some(ConditionalFormatCellRule::LessThan(0.0.into())),
            Test::Above(a) => at(a).map(ConditionalFormatCellRule::GreaterThan),
            Test::Below(a) => at(a).map(ConditionalFormatCellRule::LessThan),
            Test::Between(a, b) => at(a).zip(at(b)).map(|(a, b)| ConditionalFormatCellRule::Between(a, b)),
        };
        let Some(test) = test else { continue };
        let mut format = Format::new();
        if let Some(c) = rule.text {
            format = format.set_font_color((u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2));
        }
        if let Some(c) = rule.fill {
            format = format.set_background_color((u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2));
        }
        let cf = ConditionalFormatCell::new().set_rule(test).set_format(format);
        ws.add_conditional_format(r0 as u32, c0 as u16, r1 as u32, c1 as u16, &cf)?;
    }
    Ok(())
}
