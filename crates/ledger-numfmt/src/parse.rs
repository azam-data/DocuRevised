//! Parse a format code into sections of tokens.

use crate::FormatError;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Lit(String),
    /// The number placeholder run (`#,##0.00`), shown once.
    Num,
    /// `General`.
    General,
    /// `@`: the cell's text.
    At,
    /// A date part: yyyy yy mmmm mmm mm m dddd ddd dd d.
    Date(String),
}

#[derive(Debug, Clone, Default)]
pub struct NumSpec {
    pub int: String,
    pub frac: String,
    pub point: bool,
    /// 0 no grouping, 3 thousands, 2 lakh/crore.
    pub group: u8,
    /// Trailing commas: each divides by 1000.
    pub scale: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Section {
    pub toks: Vec<Tok>,
    pub num: NumSpec,
    pub percent: u32,
    pub is_date: bool,
    pub general: bool,
}

pub fn parse_code(code: &str) -> Result<Vec<Section>, FormatError> {
    let code = if code.trim().is_empty() { "General" } else { code };
    let mut parts: Vec<String> = vec![String::new()];
    let mut chars = code.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                parts.last_mut().unwrap().push(c);
            }
            '\\' | '_' if !quoted => {
                let p = parts.last_mut().unwrap();
                p.push(c);
                if let Some(n) = chars.next() {
                    p.push(n);
                }
            }
            ';' if !quoted => parts.push(String::new()),
            _ => parts.last_mut().unwrap().push(c),
        }
    }
    if quoted {
        return Err(FormatError("Unclosed quote".into()));
    }
    if parts.len() > 4 {
        return Err(FormatError("At most four sections".into()));
    }
    parts.iter().map(|p| parse_section(p)).collect()
}

fn parse_section(s: &str) -> Result<Section, FormatError> {
    let mut sec = Section::default();
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut lit = String::new();
    let mut num_seen = false;
    let mut num_done = false;
    let mut int_raw = String::new();
    let mut in_frac = false;
    macro_rules! flush {
        () => {
            if !lit.is_empty() {
                sec.toks.push(Tok::Lit(std::mem::take(&mut lit)));
            }
        };
    }
    while i < c.len() {
        let ch = c[i];
        match ch {
            '"' => {
                i += 1;
                while i < c.len() && c[i] != '"' {
                    lit.push(c[i]);
                    i += 1;
                }
            }
            '\\' => {
                i += 1;
                if let Some(x) = c.get(i) {
                    lit.push(*x);
                }
            }
            '_' => {
                i += 1;
                lit.push(' ');
            }
            '*' => i += 1,
            '[' => {
                while i < c.len() && c[i] != ']' {
                    i += 1;
                }
            }
            ',' if !num_seen => lit.push(ch),
            '.' if !num_seen && !matches!(c.get(i + 1), Some('0' | '#' | '?')) => lit.push(ch),
            '0' | '#' | '?' | '.' | ',' if !num_done => {
                if !num_seen {
                    flush!();
                    sec.toks.push(Tok::Num);
                    num_seen = true;
                }
                match ch {
                    '.' => {
                        if in_frac {
                            return Err(FormatError("Two decimal points".into()));
                        }
                        in_frac = true;
                        sec.num.point = true;
                    }
                    ',' if in_frac => sec.num.scale += 1,
                    ',' => int_raw.push(','),
                    _ if in_frac => sec.num.frac.push(ch),
                    _ => int_raw.push(ch),
                }
                // The run ends at the first other character.
                if !matches!(c.get(i + 1), Some('0' | '#' | '?' | '.' | ',')) {
                    num_done = true;
                }
            }
            '0' | '#' | '?' | '.' | ',' => lit.push(ch),
            '%' => {
                sec.percent += 1;
                lit.push('%');
            }
            '@' => {
                flush!();
                sec.toks.push(Tok::At);
            }
            'y' | 'm' | 'd' | 'Y' | 'M' | 'D' => {
                flush!();
                let l = ch.to_ascii_lowercase();
                let mut n = 1;
                while c.get(i + n).is_some_and(|x| x.to_ascii_lowercase() == l) {
                    n += 1;
                }
                let name = l.to_string().repeat(n);
                let ok = match l {
                    'y' => n == 2 || n == 4,
                    'm' => n <= 4,
                    _ => n <= 4,
                };
                if !ok {
                    return Err(FormatError(format!("Unknown date part '{name}'")));
                }
                sec.toks.push(Tok::Date(name));
                sec.is_date = true;
                i += n;
                continue;
            }
            'G' | 'g' if s[c[..i].iter().map(|x| x.len_utf8()).sum::<usize>()..].to_ascii_lowercase().starts_with("general") => {
                flush!();
                sec.toks.push(Tok::General);
                sec.general = true;
                i += 7;
                continue;
            }
            '(' | ')' | '-' | '+' | '$' | ':' | '/' | ' ' | '\'' | '€' | '£' | '¥' | '৳' | '₹' => lit.push(ch),
            other => return Err(FormatError(format!("Unexpected '{other}'"))),
        }
        i += 1;
    }
    flush!();
    // Trailing commas right after the last integer digit (no decimal point) also scale.
    if !in_frac {
        while int_raw.ends_with(',') {
            int_raw.pop();
            sec.num.scale += 1;
        }
    }
    if sec.is_date && num_seen {
        return Err(FormatError("A format cannot mix dates and numbers".into()));
    }
    // Grouping: from the comma pattern. `#,##,##0` groups by 2 after the first 3.
    if int_raw.contains(',') {
        let groups: Vec<&str> = int_raw.split(',').collect();
        let n = groups.len();
        sec.num.group = if n >= 3 && groups[n - 2].len() == 2 { 2 } else { 3 };
    }
    sec.num.int = int_raw.replace(',', "");
    Ok(sec)
}
