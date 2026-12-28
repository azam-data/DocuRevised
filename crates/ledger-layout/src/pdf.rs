//! PDF export options (P10-S2): archiving (PDF/A), accessibility (PDF/UA-1) and
//! a page range. The PDF is always tagged; these add checks on top.

use std::num::NonZeroUsize;
use std::time::{SystemTime, UNIX_EPOCH};

use typst::foundations::{Datetime, Smart};
use typst::layout::{PageRange, PageRanges};
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards, Timestamp};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PdfSettings {
    /// PDF/A-2b, or PDF/A-3b when files are attached (A-2 does not allow them).
    pub archive: bool,
    /// PDF/UA-1.
    pub accessible: bool,
    /// Pages to export, such as "1-3, 5" or "4-"; empty means all.
    pub pages: String,
    /// The Markdown text layer (P10-S3, D9): `report.md` attached and
    /// invisible marks on the pages. Off by default.
    pub markdown: bool,
    /// Draw tracked changes (P18-S3): deleted text struck, new text underlined.
    pub changes: bool,
    /// The source attaches files; set by the exporter.
    pub attachments: bool,
}

impl PdfSettings {
    pub(crate) fn options(&self) -> Result<PdfOptions, String> {
        let mut standards = Vec::new();
        if self.archive {
            standards.push(if self.attachments { PdfStandard::A_3b } else { PdfStandard::A_2b });
        }
        if self.accessible {
            standards.push(PdfStandard::Ua_1);
        }
        let pages = parse_pages(&self.pages)?;
        // Typst cannot tag a PDF that leaves pages out.
        if pages.is_some() && self.accessible {
            return Err("PDF/UA needs every page: clear the page range or the PDF/UA tick".into());
        }
        Ok(PdfOptions {
            standards: PdfStandards::new(&standards).map_err(|e| e.message().to_string())?,
            tagged: pages.is_none(),
            page_ranges: pages.map(PageRanges::new),
            // PDF/A wants a creation date.
            timestamp: now().map(Timestamp::new_utc),
            creator: Smart::Custom(Some("Ledger".into())),
            ..PdfOptions::default()
        })
    }
}

/// "1-3, 5, 7-" as page ranges; `None` when the text is blank.
pub fn parse_pages(text: &str) -> Result<Option<Vec<PageRange>>, String> {
    let bad = || format!("Pages must look like 1-3, 5 (got \"{}\")", text.trim());
    let number = |s: &str| s.trim().parse::<usize>().ok().and_then(NonZeroUsize::new);
    let mut out = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let range = match part.split_once('-') {
            None => {
                let n = number(part).ok_or_else(bad)?;
                Some(n)..=Some(n)
            }
            Some((a, b)) => {
                let end = |s: &str| if s.trim().is_empty() { Ok(None) } else { number(s).map(Some).ok_or_else(bad) };
                let (from, to) = (end(a)?, end(b)?);
                if (from.is_none() && to.is_none()) || matches!((from, to), (Some(f), Some(t)) if f > t) {
                    return Err(bad());
                }
                from..=to
            }
        };
        out.push(range);
    }
    Ok((!out.is_empty()).then_some(out))
}

/// The current date and time (UTC).
fn now() -> Option<Datetime> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    // Days since 1970 to year, month, day (Howard Hinnant's civil_from_days).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let t = secs.rem_euclid(86_400);
    Datetime::from_ymd_hms(year as i32, month as u8, day as u8, (t / 3600) as u8, (t / 60 % 60) as u8, (t % 60) as u8)
}
