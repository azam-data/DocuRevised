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

/// The same day a month later (P9-S7); a month end stays a month end, so
/// 2026-11-30 becomes 2026-12-31 and 2026-01-31 becomes 2026-02-28.
pub fn next_month(iso_date: &str) -> Option<String> {
    let (y, m, d) = parse(iso_date)?;
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let day = if d == days_in(y, m) { days_in(ny, nm) } else { d.min(days_in(ny, nm)) };
    Some(iso(ny, nm, day))
}

/// The UTC time `secs` after 1970 as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn timestamp(secs: u64) -> String {
    let (mut days, rest) = (secs / 86_400, secs % 86_400);
    let (mut y, mut m) = (1970, 1);
    while days >= u64::from(days_in(y, m)) {
        days -= u64::from(days_in(y, m));
        (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    }
    format!("{}T{:02}:{:02}:{:02}Z", iso(y, m, days as u32 + 1), rest / 3600, rest / 60 % 60, rest % 60)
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

    #[test]
    fn next_month_keeps_month_ends() {
        assert_eq!(super::next_month("2026-11-30").as_deref(), Some("2026-12-31"));
        assert_eq!(super::next_month("2026-12-31").as_deref(), Some("2027-01-31"));
        assert_eq!(super::next_month("2027-01-31").as_deref(), Some("2027-02-28"));
        assert_eq!(super::next_month("2026-03-15").as_deref(), Some("2026-04-15"));
        assert_eq!(super::next_month("soon"), None);
    }

    #[test]
    fn timestamps() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(timestamp(1_798_416_000 + 3_723), "2026-12-28T01:02:03Z");
    }
}
