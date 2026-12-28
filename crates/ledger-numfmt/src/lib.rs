//! Number formats: the displayed text of a cell value, Excel style.
//!
//! A format code has up to four `;`-separated sections: positive, negative,
//! zero, text. One section serves every number (negatives get a `-`). Two
//! sections: the second is for negatives, and zero uses the first. Supported:
//! `0 # ?` digits, `.`, `,` grouping (a `#,##,##0` pattern groups lakh/crore),
//! trailing `,` (divide by 1000), `%`, `"quoted"` and `\x` literals, `_x`
//! (a space), the literals `( ) - + $ : / space`, `[colour]` tags (ignored),
//! `General`, and dates (`yyyy yy mmmm mmm mm m dddd ddd dd d`).
//! Blank cells are not handled here: a blank shows nothing, never "0" or "-".

use chrono::{Datelike, Duration, NaiveDate};

mod digits;
mod parse;

use digits::{Decimal, group};
use parse::{Section, Tok, parse_code};

/// Common formats for the picker: (name, code).
pub const PRESETS: &[(&str, &str)] = &[
    ("General", "General"),
    ("Number, 2 decimals", "0.00"),
    ("Thousands separator", "#,##0"),
    ("Thousands, 2 decimals", "#,##0.00"),
    ("Lakh/crore", "#,##,##0"),
    ("Lakh/crore, 2 decimals", "#,##,##0.00"),
    ("Percent", "0%"),
    ("Percent, 2 decimals", "0.00%"),
    ("Negatives in brackets", "#,##0.00_);(#,##0.00)"),
    ("Zero as dash", "#,##0.00;-#,##0.00;\"-\""),
    ("Brackets and dash", "#,##0.00_);(#,##0.00);\"-\"_)"),
    ("Lakh/crore, brackets, dash", "#,##,##0.00_);(#,##,##0.00);\"-\"_)"),
    ("Date (31-Jan-2026)", "dd-mmm-yyyy"),
    ("Date (2026-01-31)", "yyyy-mm-dd"),
];

/// Why a format code was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError(pub String);

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Check a code without formatting anything.
pub fn validate(code: &str) -> Result<(), FormatError> {
    parse_code(code).map(|_| ())
}

/// True when the code formats dates (it has date letters outside quotes).
pub fn is_date_code(code: &str) -> bool {
    parse_code(code).is_ok_and(|s| s.iter().any(|s| s.is_date))
}

/// Decimal places of the value a fixed-decimal code shows: the fraction digits
/// of the first section, plus 2 per `%`, minus 3 per trailing `,`. `None` for
/// `General`, dates, text-only codes and bad codes (they show up to 15 digits).
pub fn fixed_places(code: &str) -> Option<i32> {
    let sec = parse_code(code).ok()?.into_iter().next()?;
    if sec.general || sec.is_date || !sec.toks.contains(&Tok::Num) {
        return None;
    }
    Some(sec.num.frac.len() as i32 + 2 * sec.percent as i32 - 3 * sec.num.scale as i32)
}

/// The text of a number under a format code. A bad code shows the value as General.
pub fn format_number(v: f64, code: &str) -> String {
    if !v.is_finite() {
        return "#NUM!".into();
    }
    let Ok(sections) = parse_code(code) else {
        return general(v);
    };
    let pick = match (sections.len(), v) {
        (1, _) => 0,
        (_, v) if v < 0.0 => 1,
        (n, v) if v == 0.0 && n >= 3 => 2,
        _ => 0,
    };
    let sec = &sections[pick];
    let auto_minus = v < 0.0 && sections.len() == 1;
    if sec.is_date {
        return match serial_to_date(v) {
            Some(d) => date_text(d, sec),
            None => "#NUM!".into(),
        };
    }
    if sec.general {
        return sec.render_general(v, auto_minus);
    }
    sec.render(v.abs(), auto_minus && v != 0.0)
}

/// The text of a date. Under a code with no date letters it falls back to `dd-mmm-yyyy`.
pub fn format_date(d: NaiveDate, code: &str) -> String {
    match parse_code(code) {
        Ok(s) if s[0].is_date => date_text(d, &s[0]),
        _ => date_text(d, &parse_code("dd-mmm-yyyy").expect("built-in code")[0]),
    }
}

/// The text of a text cell: the 4th section if there is one (`@` is the text).
pub fn format_text(s: &str, code: &str) -> String {
    match parse_code(code) {
        Ok(secs) if secs.len() == 4 => secs[3].render_text(s),
        _ => s.to_string(),
    }
}

/// Excel's General: up to 15 significant digits, no trailing zeros, scientific when long.
pub fn general(v: f64) -> String {
    if !v.is_finite() {
        return "#NUM!".into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let d = Decimal::from_f64(v.abs());
    let sign = if v < 0.0 { "-" } else { "" };
    let exp = d.exp10();
    if (-6..11).contains(&exp) {
        // Fit in 11 characters like Excel: round the fraction as needed.
        let int_len = if exp >= 0 { exp as usize + 1 } else { 1 };
        let frac_max = if exp >= 0 { 10usize.saturating_sub(int_len) } else { (10 - 1) as usize };
        let (i, f) = d.fixed(frac_max.min(15));
        let f = f.trim_end_matches('0');
        return if f.is_empty() { format!("{sign}{i}") } else { format!("{sign}{i}.{f}") };
    }
    let mant = d.round_sig(6);
    let m = mant.mantissa_text();
    let e = mant.exp10();
    format!("{sign}{m}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
}

/// Days since 1899-12-30 (Excel's serial for dates after 1900-02-28).
fn serial_to_date(v: f64) -> Option<NaiveDate> {
    if !(1.0..=2_958_465.0).contains(&v) {
        return None;
    }
    NaiveDate::from_ymd_opt(1899, 12, 30)?.checked_add_signed(Duration::days(v.floor() as i64))
}

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn date_text(d: NaiveDate, sec: &Section) -> String {
    let mut out = String::new();
    for t in &sec.toks {
        match t {
            Tok::Lit(s) => out.push_str(s),
            Tok::Date(k) => out.push_str(&match k.as_str() {
                "yyyy" => format!("{:04}", d.year()),
                "yy" => format!("{:02}", d.year().rem_euclid(100)),
                "mmmm" => MONTHS[d.month0() as usize].to_string(),
                "mmm" => MONTHS[d.month0() as usize][..3].to_string(),
                "mm" => format!("{:02}", d.month()),
                "m" => d.month().to_string(),
                "dddd" => DAYS[d.weekday().num_days_from_monday() as usize].to_string(),
                "ddd" => DAYS[d.weekday().num_days_from_monday() as usize][..3].to_string(),
                "dd" => format!("{:02}", d.day()),
                _ => d.day().to_string(),
            }),
            _ => {}
        }
    }
    out
}

impl Section {
    fn render_general(&self, v: f64, auto_minus: bool) -> String {
        let body = general(v.abs());
        let mut out = String::new();
        if auto_minus {
            out.push('-');
        }
        for t in &self.toks {
            match t {
                Tok::Lit(s) => out.push_str(s),
                Tok::General => out.push_str(&body),
                _ => {}
            }
        }
        out
    }

    fn render_text(&self, s: &str) -> String {
        let mut out = String::new();
        for t in &self.toks {
            match t {
                Tok::Lit(l) => out.push_str(l),
                Tok::At => out.push_str(s),
                _ => {}
            }
        }
        out
    }

    /// `abs` is the absolute value.
    fn render(&self, abs: f64, minus: bool) -> String {
        let n = &self.num;
        let v = abs * 100f64.powi(self.percent as i32) / 1000f64.powi(n.scale as i32);
        let (int, frac) = Decimal::from_f64(v).fixed(n.frac.len());
        // Integer part.
        let mut int = if int.trim_start_matches('0').is_empty() { String::new() } else { int };
        let zeros = n.int.chars().filter(|c| *c == '0').count();
        let qs = n.int.chars().filter(|c| *c == '?').count();
        while int.len() < zeros {
            int.insert(0, '0');
        }
        if qs > 0 {
            while int.len() < zeros + qs {
                int.insert(0, ' ');
            }
        }
        if n.group != 0 {
            int = group(&int, n.group);
        }
        // Fraction: trailing `#` placeholders drop zeros, `?` become spaces.
        let mut fr: Vec<char> = frac.chars().collect();
        for i in (0..fr.len()).rev() {
            match n.frac.as_bytes()[i] {
                b'#' | b'?' if fr[i] == '0' => fr[i] = if n.frac.as_bytes()[i] == b'?' { ' ' } else { '\0' },
                _ => break,
            }
        }
        let fr: String = fr.into_iter().filter(|c| *c != '\0').collect();
        let mut num = int;
        if n.point {
            num.push('.');
            num.push_str(&fr);
        }
        let mut out = String::new();
        if minus {
            out.push('-');
        }
        for t in &self.toks {
            match t {
                Tok::Lit(s) => out.push_str(s),
                Tok::Num => out.push_str(&num),
                _ => {}
            }
        }
        out
    }
}

/// A plain decimal number, optionally with commas between digits (`12,34,567.5`).
pub fn parse_plain_number(t: &str) -> Option<f64> {
    let ok_chars = t.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | ',' | 'e' | 'E'));
    if !ok_chars || !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let b = t.as_bytes();
    let commas_ok = b.iter().enumerate().all(|(i, &c)| {
        c != b',' || (i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit())
    });
    if !commas_ok || t.contains(',') && t.split_once('.').is_some_and(|(_, frac)| frac.contains(',')) {
        return None;
    }
    t.replace(',', "").parse::<f64>().ok().filter(|n| n.is_finite())
}

/// A number as a report prints it, with the format code that shows it the same
/// way: `1,234.50`, `(1,234)`, `12.5%`, `1,23,456` (lakh), a dash for zero.
pub fn read_shown(t: &str) -> Option<(f64, String)> {
    let t = t.trim();
    if matches!(t, "-" | "–" | "—") {
        return Some((0.0, "#,##0;-#,##0;\"-\"".into()));
    }
    let (t, paren) = match t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        Some(inner) => (inner.trim(), true),
        None => (t, false),
    };
    let (t, percent) = match t.strip_suffix('%') {
        Some(inner) => (inner.trim_end(), true),
        None => (t, false),
    };
    if t.contains(['e', 'E']) || (paren && t.starts_with(['-', '+'])) {
        return None;
    }
    // A code like "007" or an account number with a leading zero is text.
    let digits = t.trim_start_matches(['-', '+']);
    if digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0.") {
        return None;
    }
    let mut n = parse_plain_number(t)?;
    let places = t.split_once('.').map_or(0, |(_, f)| f.len());
    let int = digits.split('.').next().unwrap_or("");
    let groups: Vec<&str> = int.split(',').collect();
    let mut code = String::from(if groups.len() == 1 {
        "0"
    } else if groups.len() > 2 && groups[1..groups.len() - 1].iter().all(|g| g.len() == 2) {
        "#,##,##0"
    } else {
        "#,##0"
    });
    if places > 0 {
        code.push('.');
        code.push_str(&"0".repeat(places));
    }
    if percent {
        n /= 100.0;
        code.push('%');
    }
    if paren {
        n = -n;
        code = format!("{code};({code})");
    }
    Some((n, code))
}

#[cfg(test)]
mod read_shown_tests {
    use super::*;

    #[test]
    fn numbers_keep_their_look() {
        for s in ["1,234.50", "(1,234)", "12.5%", "1,23,456", "-42", "0.75"] {
            let (n, code) = read_shown(s).unwrap();
            assert_eq!(format_number(n, &code).trim(), s, "{code}");
        }
        assert_eq!(read_shown("007"), None);
        assert_eq!(read_shown("Loans"), None);
        assert_eq!(read_shown("30-06"), None);
    }
}
