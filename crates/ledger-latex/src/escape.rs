//! User text as LaTeX source: nothing typed is read as a command, and the
//! pairs TeX would join (`--`, `''`) stay as typed.

/// `s` as LaTeX text.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev = '\0';
    for c in s.chars() {
        // XeTeX's `tex-text` mapping joins these; an empty group keeps them apart.
        if matches!((prev, c), ('-', '-') | ('\'', '\'') | (',', ',') | ('<', '<') | ('>', '>') | ('!', '`') | ('?', '`')) {
            out.push_str("{}");
        }
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '$' => out.push_str("\\$"),
            '&' => out.push_str("\\&"),
            '#' => out.push_str("\\#"),
            '%' => out.push_str("\\%"),
            '_' => out.push_str("\\_"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '`' => out.push_str("\\textasciigrave{}"),
            '"' => out.push_str("\\textquotedbl{}"),
            // After `\item` or `\\` a bare bracket is an optional argument.
            '[' => out.push_str("{[}"),
            ']' => out.push_str("{]}"),
            '*' => out.push_str("{*}"),
            '\u{a0}' => out.push('~'),
            '\n' | '\u{2028}' => out.push_str("\\newline{}"),
            '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
        prev = c;
    }
    out
}

/// A web or file address inside `\href{...}`.
pub fn escape_url(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '%' => "\\%".to_string(),
            '#' => "\\#".to_string(),
            '{' => "%7B".to_string(),
            '}' => "%7D".to_string(),
            '\\' => "/".to_string(),
            ' ' => "%20".replace('%', "\\%"),
            c if c.is_control() => String::new(),
            c => c.to_string(),
        })
        .collect()
}
