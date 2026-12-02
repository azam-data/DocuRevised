//! Report dates (P9-S6): stored as `YYYY-MM-DD`, shown as "31 December 2026".

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// Year, month and day of an ISO date, if it is a real date.
pub fn parse(iso: &str) -> Option<(i32, u32, u32)> {
    let mut it = iso.trim().split('-');
    let (y, m, d) = (it.next()?.parse::<i32>().ok()?, it.next()?.parse::<u32>().ok()?, it.next()?.parse::<u32>().ok()?);
    (it.next().is_none() && (1..=12).contains(&m) && d >= 1 && d <= days_in(y, m)).then_some((y, m, d))
}

pub fn days_in(y: i32, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// "31 December 2026"; the text as it is when it is not a date.
pub fn long(iso: &str) -> String {
    match parse(iso) {
        Some((y, m, d)) => format!("{d} {} {y}", MONTHS[m as usize - 1]),
        None => iso.to_string(),
    }
}

pub fn iso(y: i32, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(long("2026-12-31"), "31 December 2026");
        assert_eq!(parse("2028-02-29"), Some((2028, 2, 29)));
        assert_eq!(parse("2026-02-29"), None);
        assert_eq!(parse("31/12/2026"), None);
    }
}
