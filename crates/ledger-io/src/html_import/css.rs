//! A small CSS reader and cascade for HTML templates (P12-S5): rules with
//! selectors, `@media print`, `@page` and `@font-face`; specificity,
//! `!important` and `style` attributes. Selector matching is `scraper`'s.

use std::collections::HashMap;

use scraper::{ElementRef, Selector};

pub type Declarations = Vec<(String, String, bool)>;

struct Rule {
    selector: Selector,
    specificity: (usize, usize, usize),
    declarations: Declarations,
}

#[derive(Default)]
pub struct Sheet {
    rules: Vec<Rule>,
    /// `@page` declarations.
    pub page: HashMap<String, String>,
    /// Family names of `@font-face` rules.
    pub fonts: Vec<String>,
}

/// `name: value [!important]` pairs, with the common shorthands spread out.
pub fn declarations(text: &str) -> Declarations {
    let mut out = vec![];
    for d in split_top(text, ';') {
        let Some((name, value)) = d.split_once(':') else { continue };
        let name = name.trim().to_ascii_lowercase();
        let mut value = value.trim().to_string();
        let mut important = false;
        if let Some(i) = value.rfind('!')
            && value[i + 1..].trim().eq_ignore_ascii_case("important")
        {
            important = true;
            value = value[..i].trim().to_string();
        }
        spread(&name, &value, &mut |n, v| out.push((n.to_string(), v.to_string(), important)));
    }
    out
}

/// Split at `at` outside brackets and quotes.
pub fn split_top(text: &str, at: char) -> Vec<&str> {
    let (mut depth, mut quote, mut from) = (0i32, None, 0);
    let mut out = vec![];
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, c) if depth <= 0 && (c == at || (at == ' ' && c.is_whitespace())) => {
                out.push(&text[from..i]);
                from = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&text[from..]);
    out.retain(|p| !p.trim().is_empty());
    out
}

const BORDER_STYLES: [&str; 8] = ["solid", "dashed", "dotted", "double", "groove", "ridge", "inset", "outset"];

fn spread(name: &str, value: &str, put: &mut dyn FnMut(&str, &str)) {
    let parts = split_top(value, ' ');
    match name {
        "margin" | "padding" => {
            let get = |i: usize| parts.get(i).or_else(|| parts.get(i.saturating_sub(2))).or_else(|| parts.first());
            for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                if let Some(v) = get(i) {
                    put(&format!("{name}-{side}"), v);
                }
            }
        }
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let drawn = parts.iter().any(|p| BORDER_STYLES.contains(&p.to_ascii_lowercase().as_str()));
            let value = if drawn { "solid" } else { "none" };
            if drawn || name == "border" {
                put("border", value);
            }
            for side in ["top", "right", "bottom", "left"] {
                if name == "border" || name.ends_with(side) {
                    put(&format!("border-side-{side}"), value);
                }
            }
        }
        "border-style" => put("border", if value == "none" { "none" } else { "solid" }),
        "background" => {
            if value.contains("gradient(") {
                put("background-image", value);
            }
            if let Some(c) = parts.iter().find(|p| p.starts_with('#') || p.starts_with("rgb") || p.chars().all(char::is_alphabetic)) {
                put("background-color", c);
            }
        }
        "font" => {
            // style weight size[/line-height] family
            let Some(at) = parts.iter().position(|p| p.starts_with(|c: char| c.is_ascii_digit() || c == '.') && p.parse::<u16>().is_err())
            else {
                return;
            };
            for p in &parts[..at] {
                match *p {
                    "italic" | "oblique" => put("font-style", "italic"),
                    "bold" | "bolder" => put("font-weight", "bold"),
                    p if p.parse::<u16>().is_ok() => put("font-weight", p),
                    _ => {}
                }
            }
            let (size, line) = parts[at].split_once('/').map_or((parts[at], None), |(s, l)| (s, Some(l)));
            put("font-size", size);
            if let Some(line) = line {
                put("line-height", line);
            }
            put("font-family", &parts[at + 1..].join(" "));
        }
        "text-decoration" => put("text-decoration-line", value),
        "list-style" => put("list-style-type", parts.first().copied().unwrap_or("")),
        _ => put(name, value),
    }
}

/// How strongly a selector binds: ids, then classes, attributes and
/// pseudo-classes, then element names.
fn specificity(selector: &str) -> (usize, usize, usize) {
    let (mut ids, mut classes, mut elements) = (0, 0, 0);
    let mut chars = selector.chars().peekable();
    let mut start = true;
    while let Some(c) = chars.next() {
        match c {
            '#' => ids += 1,
            '.' => classes += 1,
            '[' => {
                classes += 1;
                for c in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                }
            }
            ':' => {
                if chars.next_if_eq(&':').is_some() {
                    elements += 1;
                } else {
                    classes += 1;
                }
            }
            c if c.is_alphabetic() && start => elements += 1,
            _ => {}
        }
        start = c.is_whitespace() || matches!(c, '>' | '+' | '~' | '(');
    }
    (ids, classes, elements)
}

fn without_comments(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = rest[i + 2..].find("*/").map_or("", |j| &rest[i + 2 + j + 2..]);
    }
    out.push_str(rest);
    out.replace("<!--", "").replace("-->", "")
}

/// The text before the next `{` or `;`, and the block or nothing after it.
fn next_rule(css: &str) -> Option<(&str, Option<&str>, &str)> {
    let i = css.find(['{', ';'])?;
    let head = css[..i].trim();
    if css.as_bytes()[i] == b';' {
        return Some((head, None, &css[i + 1..]));
    }
    let mut depth = 0;
    for (j, c) in css[i..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((head, Some(&css[i + 1..i + j]), &css[i + j + 1..]));
                }
            }
            _ => {}
        }
    }
    Some((head, Some(&css[i + 1..]), ""))
}

impl Sheet {
    /// Add a style sheet; later rules win over earlier ones of the same strength.
    pub fn add(&mut self, css: &str) {
        self.rules_of(&without_comments(css));
    }

    fn rules_of(&mut self, mut css: &str) {
        while let Some((head, block, rest)) = next_rule(css) {
            css = rest;
            let Some(block) = block else { continue };
            let lower = head.to_ascii_lowercase();
            if let Some(query) = lower.strip_prefix("@media") {
                // The document is paper: screen-only and width queries do not apply.
                if query.split(',').any(|q| matches!(q.trim(), "print" | "all")) {
                    self.rules_of(block);
                }
            } else if lower.starts_with("@page") {
                if lower.trim() == "@page" {
                    self.page.extend(declarations(block).into_iter().map(|(n, v, _)| (n, v)));
                }
            } else if lower.starts_with("@font-face") {
                let family = declarations(block).into_iter().find(|d| d.0 == "font-family");
                self.fonts.extend(family.map(|d| d.1.trim_matches(['"', '\'']).to_string()));
            } else if !head.starts_with('@') {
                let declarations = declarations(block);
                for one in split_top(head, ',') {
                    if let Ok(selector) = Selector::parse(one.trim()) {
                        self.rules.push(Rule { selector, specificity: specificity(one.trim()), declarations: declarations.clone() });
                    }
                }
            }
        }
    }

    /// The declared values of `e`: the winner for each property.
    pub fn cascade(&self, e: ElementRef) -> HashMap<String, String> {
        let mut found: Vec<&Rule> = self.rules.iter().filter(|r| r.selector.matches(&e)).collect();
        // A stable sort keeps source order among equals.
        found.sort_by_key(|r| r.specificity);
        let inline = declarations(e.value().attr("style").unwrap_or(""));
        let all: Vec<&(String, String, bool)> = found.iter().flat_map(|r| &r.declarations).chain(&inline).collect();
        let mut out = HashMap::new();
        for important in [false, true] {
            for (n, v, _) in all.iter().filter(|d| d.2 == important) {
                out.insert(n.clone(), v.clone());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stronger_and_later_rule_wins() {
        let mut s = Sheet::default();
        s.add("p.a { color: red } p { color: blue; margin: 1em 2em } /* x */ @media screen { p { color: green } }");
        let html = scraper::Html::parse_document("<p class=a style='margin-left: 0'>x</p>");
        let p = html.select(&Selector::parse("p").unwrap()).next().unwrap();
        let v = s.cascade(p);
        assert_eq!((v["color"].as_str(), v["margin-top"].as_str(), v["margin-left"].as_str()), ("red", "1em", "0"));
    }
}
