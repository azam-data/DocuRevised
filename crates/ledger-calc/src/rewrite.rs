//! Calls the adapter rewrites before the engine sees them (P11-S3): AGGREGATE,
//! which IronCalc lacks, and CONVERT into Celsius, which it gets wrong.

/// The engine function behind each AGGREGATE `function_num`, from 1.
const AGGREGATES: [&str; 19] = [
    "AVERAGE", "COUNT", "COUNTA", "MAX", "MIN", "PRODUCT", "STDEV.S", "STDEV.P", "SUM", "VAR.S", "VAR.P", "MEDIAN",
    "MODE.SNGL", "LARGE", "SMALL", "PERCENTILE.INC", "QUARTILE.INC", "PERCENTILE.EXC", "QUARTILE.EXC",
];

/// `formula` with those calls rewritten; `None` when an AGGREGATE cannot be
/// (its two numbers must be typed as numbers).
pub fn rewrite(formula: &str) -> Option<String> {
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
            if (name == "AGGREGATE" || name == "CONVERT")
                && chars.get(i) == Some(&'(')
                && let Some((args, end)) = arguments(&chars, i)
            {
                let args: Vec<String> = args.iter().map(|a| rewrite(a)).collect::<Option<_>>()?;
                if name == "AGGREGATE" {
                    out.push_str(&aggregate(&args)?);
                } else {
                    out.push_str(&convert(&args));
                }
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

#[cfg(test)]
mod tests {
    use super::rewrite;

    #[test]
    fn aggregate_and_celsius() {
        let r = |f: &str| rewrite(f).unwrap();
        assert_eq!(r("=AGGREGATE(9,6,[r1c1:r2c1])"), "=SUM(TOCOL([r1c1:r2c1],3))");
        assert_eq!(r("=1+aggregate(9,0,A1,B1)"), "=1+SUBTOTAL(9,A1,B1)");
        assert_eq!(r("=AGGREGATE(14,6,A1:A9,3)"), "=LARGE(TOCOL(A1:A9,3),3)");
        assert_eq!(r("=CONVERT(68,\"F\",\"C\")"), "=ROUND(CONVERT(68,\"F\",\"K\")-273.15,12)");
        assert_eq!(r("=\"CONVERT(1,\"&A1"), "=\"CONVERT(1,\"&A1");
        assert_eq!(rewrite("=AGGREGATE(A1,6,B1)"), None);
    }
}
