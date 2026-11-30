//! Styled runs and fields as Typst markup. Every piece of user text becomes a
//! string literal (`#"..."`), so characters like `*`, `#`, `$` or `<` are never
//! read as markup.

use ledger_calc::{Calc, show};
use ledger_model::{Document, Run, TextStyle};

/// `s` as a Typst string literal, quotes included.
pub fn str_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The body of a paragraph or heading: one markup piece per run, on one line.
/// A line break typed inside a run becomes `#linebreak()`. An empty paragraph
/// still takes one line.
pub fn runs(doc: &Document, calc: &Calc, runs: &[Run]) -> String {
    let mut out = String::new();
    for run in runs {
        match run {
            Run::Text { text, style } => {
                for (i, line) in text.split('\n').enumerate() {
                    if i > 0 {
                        out.push_str("#linebreak()");
                    }
                    if !line.is_empty() {
                        out.push_str(&styled(line, style));
                    }
                }
            }
            Run::Field { table, row, col } => {
                let value = show::field_text(doc, calc, *table, *row, *col);
                out.push_str(&styled(&value, &TextStyle::default()));
            }
        }
    }
    if out.is_empty() {
        out.push_str("#box()");
    }
    out
}

/// One run: `#"text"`, or `#text(weight: "bold", "text")`, underlined with
/// `#underline(...)`.
fn styled(s: &str, style: &TextStyle) -> String {
    let lit = str_lit(s);
    let mut args = vec![];
    if style.bold {
        args.push("weight: \"bold\"".to_string());
    }
    if style.italic {
        args.push("style: \"italic\"".to_string());
    }
    let inner = if args.is_empty() { lit } else { format!("text({}, {lit})", args.join(", ")) };
    if style.underline { format!("#underline({inner})") } else { format!("#{inner}") }
}
