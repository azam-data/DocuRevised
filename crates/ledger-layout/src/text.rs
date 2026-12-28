//! Styled runs and fields as Typst markup. Every piece of user text becomes a
//! string literal (`#"..."`), so characters like `*`, `#`, `$` or `<` are never
//! read as markup.

use std::fmt::Write as _;

use ledger_calc::{Calc, show};
use ledger_model::{Document, Run, TextStyle};

use crate::source::{Piece, Target};

/// `s` as a Typst string literal, quotes included.
pub fn str_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\u{2028}' => out.push_str("\\u{2028}"),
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
/// Records where each literal starts in the returned text and which characters
/// of the paragraph it holds (the source map, P8-S2).
/// The label inside footnote `k` of block `block`, which tells where its words landed.
pub(crate) fn note_label(block: u64, k: usize) -> String {
    format!("n{block}x{k}")
}

pub(crate) fn mapped_runs(
    doc: &Document,
    calc: &Calc,
    refs: &dyn Fn(ledger_model::BlockId) -> String,
    block: u64,
    runs: &[Run],
    marks: bool,
    map: &mut Vec<Piece>,
) -> String {
    let mut out = String::new();
    let mut chars = 0;
    let mut notes = 0;
    // Markdown's marks around bold and italic words (P10-S3), once for runs that follow each other.
    let emphasis = |i: usize| match runs.get(i) {
        Some(Run::Text { style, text }) if marks && !text.trim().is_empty() => {
            let bold = style.bold || style.char_style == Some(ledger_model::CharStyleName::Strong);
            let italic = style.italic || style.char_style == Some(ledger_model::CharStyleName::Emphasis);
            format!("{}{}", if bold { "**" } else { "" }, if italic { "*" } else { "" })
        }
        _ => String::new(),
    };
    for (index, run) in runs.iter().enumerate() {
        match run {
            // Text taken away (P18-S3) is drawn but is no character of the paragraph.
            Run::Text { text, style } if style.markup.is_some_and(|m| m.deleted) => {
                out.push_str(&styled(text, style, None).0);
            }
            Run::Text { text, style } => {
                let mark = emphasis(index);
                // The marks must touch the words: spaces at the run's ends stay outside them.
                let opens = !mark.is_empty() && (index == 0 || emphasis(index - 1) != mark);
                let closes = !mark.is_empty() && emphasis(index + 1) != mark;
                let lead = if opens { text.len() - text.trim_start_matches(' ').len() } else { 0 };
                let trail = if closes { text.len() - text.trim_end_matches(' ').len() } else { 0 };
                let (before, text) = text.split_at(lead);
                let (text, after) = text.split_at(text.len() - trail);
                if !before.is_empty() {
                    out.push_str(&styled(before, style, ledger_model::links::target(doc, style.link)).0);
                    chars += before.chars().count();
                }
                if opens {
                    let _ = write!(out, "#ledger-md-o(\"{mark}\")");
                }
                // `\n` (older files) and U+2028 (Shift+Enter, P9-S1) are soft line breaks.
                for (i, line) in text.split(['\n', '\u{2028}']).enumerate() {
                    if i > 0 {
                        out.push_str("#linebreak()");
                        chars += 1;
                    }
                    if !line.is_empty() {
                        let (piece, lit) = styled(line, style, ledger_model::links::target(doc, style.link));
                        map.push(Piece { at: out.len() + lit, target: Target::Text { start: chars, text: line.to_string() } });
                        out.push_str(&piece);
                        chars += line.chars().count();
                    }
                }
                if closes {
                    let _ = write!(out, "#ledger-md-c(\"{}\")", mark.chars().rev().collect::<String>());
                }
                if !after.is_empty() {
                    out.push_str(&styled(after, style, ledger_model::links::target(doc, style.link)).0);
                    chars += after.chars().count();
                }
            }
            Run::Field { table, row, col } => {
                let value = show::field_text(doc, calc, *table, *row, *col);
                let (piece, lit) = styled(&value, &TextStyle::default(), None);
                map.push(Piece { at: out.len() + lit, target: Target::Field { at: chars } });
                out.push_str(&piece);
                chars += 1;
            }
            // A cross-reference (P9-S4): the target's label or text as a field,
            // or the page the target's block (`<b{id}>`) is on.
            Run::Ref { block, page: false } => {
                let (piece, lit) = styled(&refs(*block), &TextStyle::default(), None);
                map.push(Piece { at: out.len() + lit, target: Target::Field { at: chars } });
                out.push_str(&piece);
                chars += 1;
            }
            // A footnote (P9-S5): Typst numbers it and sets its words at the page foot.
            Run::Note { text } => {
                let lit = str_lit(text);
                let piece = format!("#footnote[#metadata(none)<{}>#{lit}]", note_label(block, notes));
                notes += 1;
                map.push(Piece { at: out.len() + piece.rfind(&lit).unwrap_or(0), target: Target::Field { at: chars } });
                out.push_str(&piece);
                chars += 1;
            }
            Run::Ref { block, page: true } => {
                let lit = str_lit("?");
                let piece = format!("#ledger-pageref(<b{}>, {lit})", block.0);
                map.push(Piece { at: out.len() + piece.rfind(&lit).unwrap_or(0), target: Target::Field { at: chars } });
                out.push_str(&piece);
                chars += 1;
            }
        }
    }
    if out.is_empty() {
        out.push_str("#box()");
    }
    out
}

/// One run: `#"text"`, or `#text(weight: "bold")[#"text"]`, underlined with
/// `#underline[...]`.
/// Also returns where the string literal starts in the markup.
fn styled(s: &str, style: &TextStyle, link: Option<&ledger_model::Link>) -> (String, usize) {
    let lit = str_lit(s);
    let mut args = vec![];
    if style.bold {
        args.push("weight: \"bold\"".to_string());
    }
    if style.italic {
        args.push("style: \"italic\"".to_string());
    }
    // Direct formatting (P9-S10).
    if let Some(f) = style.font {
        args.push(format!("font: \"{}\"", f.name()));
    }
    if let Some(h) = style.half_pt {
        args.push(format!("size: {}pt", f32::from(h) / 2.0));
    }
    if let Some(c) = style.color {
        args.push(format!("fill: rgb(\"#{}\")", c.hex()));
    }
    // The literal sits in a content block (`[#"..."]`), not as an argument: only
    // then do its glyphs keep the literal's span for the source map (P8-S2).
    let mut inner = if args.is_empty() { lit.clone() } else { format!("text({})[#{lit}]", args.join(", ")) };
    // Character styles are Typst's own elements, styled once in main (P9-S1).
    match style.char_style {
        Some(ledger_model::CharStyleName::Strong) => inner = format!("strong[#{inner}]"),
        Some(ledger_model::CharStyleName::Emphasis) => inner = format!("emph[#{inner}]"),
        None => {}
    }
    if style.strike {
        inner = format!("strike[#{inner}]");
    }
    match style.script {
        Some(ledger_model::Script::Super) => inner = format!("super[#{inner}]"),
        Some(ledger_model::Script::Sub) => inner = format!("sub[#{inner}]"),
        None => {}
    }
    if let Some(c) = style.highlight {
        inner = format!("highlight(fill: rgb(\"#{}\"))[#{inner}]", c.hex());
    }
    // A hyperlink (P9-S11): its address comes before the text's literal.
    match link {
        Some(ledger_model::Link::Heading(b)) => inner = format!("ledger-goto(<b{}>)[#{inner}]", b.0),
        Some(l) => inner = format!("ledger-link({})[#{inner}]", str_lit(&l.url().unwrap_or_default())),
        None => {}
    }
    // A tracked change (P18-S3): the author's colour, struck or underlined.
    let mut underline = style.underline;
    if let Some(m) = style.markup {
        let color = ledger_model::review::COLORS[usize::from(m.color) % ledger_model::review::COLORS.len()];
        inner = format!("text(fill: rgb(\"#{color}\"))[#{inner}]");
        if m.deleted {
            inner = format!("strike[#{inner}]");
        } else {
            underline = true;
        }
    }
    let out = if underline { format!("#underline[#{inner}]") } else { format!("#{inner}") };
    // The literal is the last argument, so its last occurrence is the one.
    let at = out.rfind(&lit).unwrap_or(0);
    (out, at)
}
