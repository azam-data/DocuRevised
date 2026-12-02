//! Named styles as Typst rules (P9-S1). The rules go in `main.typ` after the
//! page setup, so a style change touches no block file: set and show rules in
//! `main` apply to every included block. Normal is plain `set` rules, headings
//! are `show heading.where(level: n)`, other paragraph styles select the label
//! `<s-name>` that a styled paragraph's block carries, and character styles
//! replace `strong` and `emph`.

use std::fmt::Write as _;

use ledger_model::{Alignment, CharStyle, CharStyleName, NORMAL, ParaStyle, Rgb, StyleSheet, heading_level, style_slug};

use crate::num;

fn color(c: Rgb) -> String {
    format!("rgb(\"#{}\")", c.hex())
}

fn text_args(s: &ParaStyle) -> String {
    format!(
        "font: \"{}\", size: {}pt, weight: \"{}\", style: \"{}\", fill: {}",
        s.font.name(),
        num(s.size_pt),
        if s.bold { "bold" } else { "regular" },
        if s.italic { "italic" } else { "normal" },
        color(s.color)
    )
}

fn char_args(c: &CharStyle) -> String {
    let mut v = vec![];
    if c.bold {
        v.push("weight: \"bold\"".to_string());
    }
    if c.italic {
        v.push("style: \"italic\"".to_string());
    }
    if let Some(col) = c.color {
        v.push(format!("fill: {}", color(col)));
    }
    v.join(", ")
}

fn align_word(a: Alignment) -> Option<&'static str> {
    match a {
        Alignment::Center => Some("center"),
        Alignment::Right => Some("right"),
        Alignment::Left | Alignment::Justify => None,
    }
}

/// The rules for every style, one per line.
pub fn styles_source(sheet: &StyleSheet) -> String {
    let mut out = String::from("// Styles (P9-S1)\n");
    let n = sheet.para(NORMAL);
    let _ = writeln!(out, "#set text({})", text_args(&n));
    let _ = writeln!(out, "#set par(spacing: {}pt, first-line-indent: {}mm)", num(n.space_after_pt), num(n.first_line_mm));
    for name in sheet.names() {
        if name == NORMAL {
            continue;
        }
        let s = sheet.para(&name);
        let sel = match heading_level(&name) {
            Some(l) => format!("heading.where(level: {l})"),
            None => format!("<s-{}>", style_slug(&name)),
        };
        let _ = writeln!(out, "#show {sel}: set text({})", text_args(&s));
        let inset = if s.indent_mm != 0.0 { format!(", inset: (left: {}mm)", num(s.indent_mm)) } else { String::new() };
        let _ = writeln!(
            out,
            "#show {sel}: set block(above: {}pt, below: {}pt, sticky: {}{inset})",
            num(s.space_before_pt),
            num(s.space_after_pt),
            s.keep_with_next
        );
        if s.first_line_mm != 0.0 {
            let _ = writeln!(out, "#show {sel}: set par(first-line-indent: (amount: {}mm, all: true))", num(s.first_line_mm));
        }
        if let Some(a) = s.align.and_then(align_word) {
            let _ = writeln!(out, "#show {sel}: set align({a})");
        }
    }
    for c in CharStyleName::ALL {
        let el = match c {
            CharStyleName::Strong => "strong",
            CharStyleName::Emphasis => "emph",
        };
        let _ = writeln!(out, "#show {el}: it => text({})[#it.body]", char_args(&sheet.char(c)));
    }
    out
}

/// The wrapper a paragraph in a named style gets: `#block[...] <s-title>`.
/// `None` for Normal and for names a heading level stands for.
pub(crate) fn para_label(style: Option<&str>) -> Option<String> {
    let s = style?;
    (s != NORMAL && heading_level(s).is_none()).then(|| format!("<s-{}>", style_slug(s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_gets_its_rules() {
        let src = styles_source(&StyleSheet::default());
        assert!(src.contains("#set text(font: \"Libertinus Serif\", size: 11pt"), "{src}");
        assert!(src.contains("#show heading.where(level: 1): set text(font: \"Libertinus Serif\", size: 16pt, weight: \"bold\""));
        assert!(src.contains("#show <s-title>: set text("));
        assert!(src.contains("#show <s-quote>: set block(above: 0pt, below: 13.2pt, sticky: false, inset: (left: 10mm))"));
        assert!(src.contains("#show strong: it => text(weight: \"bold\")[#it.body]"));
        assert_eq!(para_label(Some("Title")).as_deref(), Some("<s-title>"));
        assert_eq!(para_label(Some("Heading 2")), None);
        assert_eq!(para_label(None), None);
    }
}
