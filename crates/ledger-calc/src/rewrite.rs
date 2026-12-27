//! Calls the adapter rewrites before the engine sees them (P11-S3): AGGREGATE,
//! which IronCalc lacks, CONVERT into Celsius, which it gets wrong, and OFFSET
//! and INDIRECT, which must not read past a table's edge (P11-S4).

use ledger_model::TableId;
use ledger_model::formula::{Ref, map_refs};

use crate::sheets::Sheets;

/// Where the formula is: its table, and every sheet.
pub(crate) struct Context<'a> {
    pub own: TableId,
    pub sheets: &'a Sheets,
    /// What the user sees as the formula of a cell; `None` when it holds none.
    pub shown: &'a dyn Fn(&Ref) -> Option<String>,
}

/// The engine function behind each AGGREGATE `function_num`, from 1.
const AGGREGATES: [&str; 19] = [
    "AVERAGE", "COUNT", "COUNTA", "MAX", "MIN", "PRODUCT", "STDEV.S", "STDEV.P", "SUM", "VAR.S", "VAR.P", "MEDIAN",
    "MODE.SNGL", "LARGE", "SMALL", "PERCENTILE.INC", "QUARTILE.INC", "PERCENTILE.EXC", "QUARTILE.EXC",
];

/// `formula` with those calls rewritten; `None` when an AGGREGATE cannot be
/// (its two numbers must be typed as numbers).
pub(crate) fn rewrite(formula: &str, ctx: &Context) -> Option<String> {
    let chars: Vec<char> = formula.chars().collect();
    let mut out = String::with_capacity(formula.len());
    let (mut i, mut quote) = (0, None);
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let name = word.to_ascii_uppercase();
            let name = name.trim_start_matches("_XLFN.");
            if matches!(name, "AGGREGATE" | "CONVERT" | "SUBTOTAL" | "OFFSET" | "INDIRECT" | "FORMULATEXT")
                && chars.get(i) == Some(&'(')
                && let Some((args, end)) = arguments(&chars, i)
            {
                let args: Vec<String> = args.iter().map(|a| rewrite(a, ctx)).collect::<Option<_>>()?;
                out.push_str(&match name {
                    "AGGREGATE" => aggregate(&args)?,
                    "CONVERT" => convert(&args),
                    "SUBTOTAL" => subtotal(&args),
                    "OFFSET" => offset(args, ctx),
                    "FORMULATEXT" => formula_text(&args, ctx),
                    _ => indirect(&args, ctx),
                });
                i = end;
                continue;
            }
            out.push_str(&word);
            continue;
        }
        out.push(c);
        i += 1;
    }
    Some(out)
}

/// The arguments of the call whose `(` is at `open`, and the index after its `)`.
fn arguments(chars: &[char], open: usize) -> Option<(Vec<String>, usize)> {
    let mut args = vec![String::new()];
    let (mut depth, mut quote) = (0, None);
    for (i, &c) in chars.iter().enumerate().skip(open) {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else {
            match c {
                '"' | '\'' => quote = Some(c),
                '(' | '{' | '[' => {
                    depth += 1;
                    if depth == 1 {
                        continue;
                    }
                }
                ')' | '}' | ']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((args, i + 1));
                    }
                }
                ',' if depth == 1 => {
                    args.push(String::new());
                    continue;
                }
                _ => {}
            }
        }
        args.last_mut()?.push(c);
    }
    None
}

/// The engine leaves filtered rows out of SUBTOTAL only for 101 to 111, and
/// Ledger hides rows only by filtering, so 1 to 11 mean the same (P11-S8).
fn subtotal(args: &[String]) -> String {
    let mut args = args.to_vec();
    if let Some(n) = args.first().and_then(|a| a.trim().parse::<u8>().ok()).filter(|n| (1..=11).contains(n)) {
        args[0] = (n + 100).to_string();
    }
    format!("SUBTOTAL({})", args.join(","))
}

/// AGGREGATE(function, options, ref…) as a call the engine has. Options 2, 3,
/// 6 and 7 skip errors (and blanks); 0 and 1 use SUBTOTAL where it can, which
/// skips other subtotals. Ledger has no hidden rows yet.
fn aggregate(args: &[String]) -> Option<String> {
    let number = |a: &String| a.trim().parse::<usize>().ok();
    let (function, options) = (number(args.first()?)?, number(args.get(1)?)?);
    let name = AGGREGATES.get(function.checked_sub(1)?)?;
    if options > 7 || args.len() < 3 {
        return None;
    }
    let skip_errors = matches!(options, 2 | 3 | 6 | 7);
    let wrap = |a: &String| if skip_errors { format!("TOCOL({a},3)") } else { a.clone() };
    // LARGE, SMALL, PERCENTILE and QUARTILE take one array and then `k`.
    if function >= 14 {
        let [array, k] = &args[2..] else { return Some("#VALUE!".into()) };
        return Some(format!("{name}({},{k})", wrap(array)));
    }
    let refs: Vec<String> = args[2..].iter().map(wrap).collect();
    Some(match options {
        0 | 1 if function <= 11 => format!("SUBTOTAL({function},{})", refs.join(",")),
        _ => format!("{name}({})", refs.join(",")),
    })
}

/// IronCalc subtracts 273.5 instead of 273.15 when the unit converted to is
/// Celsius (68 F gives 19.65), so that goes through Kelvin. A unit that is not
/// typed in the formula is left to the engine.
fn convert(args: &[String]) -> String {
    match args {
        [x, from, to] if matches!(to.trim(), "\"C\"" | "\"cel\"") => format!("ROUND(CONVERT({x},{from},\"K\")-273.15,12)"),
        _ => format!("CONVERT({})", args.join(",")),
    }
}

/// FORMULATEXT of a cell as the text the user sees there: the engine has the
/// formula as rewritten here and wrapped for rounding.
fn formula_text(args: &[String], ctx: &Context) -> String {
    let mut only = None;
    if let [cell] = args
        && map_refs(cell, |r| {
            only = Some(*r);
            String::new()
        })
        .trim()
        .is_empty()
        && let Some(r) = only.filter(|r| r.end.is_none())
    {
        return match (ctx.shown)(&r) {
            Some(text) => format!("\"{}\"", text.replace('"', "\"\"")),
            None => "NA()".into(),
        };
    }
    format!("FORMULATEXT({})", args.join(","))
}

/// More rows than a sheet has: the engine answers `#REF!`.
const TOO_FAR: &str = "2000000";

/// OFFSET that starts past the table's edge is `#REF!`, as a typed reference is;
/// the engine's sheet goes on, and would give a blank. The table is the one the
/// first argument refers to; when that is not one table, the call is left as it is.
fn offset(mut args: Vec<String>, ctx: &Context) -> String {
    let mut tables = vec![];
    if let Some(from) = args.first() {
        map_refs(from, |r| {
            tables.push(r.table.unwrap_or(ctx.own));
            String::new()
        });
        tables.dedup();
        let named = from.to_ascii_uppercase().contains("INDIRECT");
        if let ([table], false) = (&tables[..], named)
            && let Some(layout) = ctx.sheets.get(table)
        {
            let from = from.clone();
            for (i, size, place) in [(1, layout.rows.len(), "ROW"), (2, layout.cols.len(), "COLUMN")] {
                if let Some(n) = args.get_mut(i).filter(|n| !n.trim().is_empty()) {
                    *n = format!("IF(({n})+MIN({place}({from}))>={},{TOO_FAR},{n})", size + 1);
                }
            }
        }
    }
    format!("OFFSET({})", args.join(","))
}

/// INDIRECT whose text names a cell past its table's edge is `#REF!` too. The
/// text is known only when the engine calculates, so the check is in the formula:
/// the table's name in the text gives the last row and column.
fn indirect(args: &[String], ctx: &Context) -> String {
    let (Some(text), Some(own)) = (args.first(), ctx.sheets.get(&ctx.own)) else {
        return format!("INDIRECT({})", args.join(","));
    };
    let style: String = args[1..].iter().map(|a| format!(",{a}")).collect();
    let last = |size: fn(&crate::sheets::Layout) -> usize| {
        let cases: Vec<String> =
            ctx.sheets.values().map(|l| format!("\"{}\",{}", l.name.to_ascii_uppercase(), size(l))).collect();
        format!("SWITCH(_n,{})", cases.join(","))
    };
    let name = format!(
        "IF(ISNUMBER(FIND(\"!\",_t)),UPPER(SUBSTITUTE(LEFT(_t,FIND(\"!\",_t)-1),\"'\",\"\")),\"{}\")",
        own.name.to_ascii_uppercase()
    );
    let past = format!(
        "OR(MIN(ROW(INDIRECT(_t{style})))>{},MIN(COLUMN(INDIRECT(_t{style})))>{})",
        last(|l| l.rows.len()),
        last(|l| l.cols.len())
    );
    format!("INDIRECT(LET(_t,{text},_n,{name},IF({past},\"#REF!\",_t)){style})")
}

#[cfg(test)]
mod tests {
    use super::{Context, rewrite};
    use ledger_model::TableId;

    #[test]
    fn aggregate_and_celsius() {
        let ctx = Context { own: TableId(1), sheets: &Default::default(), shown: &|_| None };
        let r = |f: &str| rewrite(f, &ctx).unwrap();
        assert_eq!(r("=AGGREGATE(9,6,[r1c1:r2c1])"), "=SUM(TOCOL([r1c1:r2c1],3))");
        assert_eq!(r("=1+aggregate(9,0,A1,B1)"), "=1+SUBTOTAL(9,A1,B1)");
        assert_eq!(r("=AGGREGATE(14,6,A1:A9,3)"), "=LARGE(TOCOL(A1:A9,3),3)");
        assert_eq!(r("=CONVERT(68,\"F\",\"C\")"), "=ROUND(CONVERT(68,\"F\",\"K\")-273.15,12)");
        assert_eq!(r("=\"CONVERT(1,\"&A1"), "=\"CONVERT(1,\"&A1");
        assert_eq!(rewrite("=AGGREGATE(A1,6,B1)", &ctx), None);
    }
}
