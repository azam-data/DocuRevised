//! Headers, footers, watermark and sections (P9-S6). A header or footer has a
//! left, centre and right part with the fields `{title}`, `{date}`, `{page}`
//! and `{pages}`, and may show a logo. A section break sets new page rules in
//! `main.typ` (set rules in an included block file would end with that file).

use std::fmt::Write as _;

use ledger_model::{BlockKind, Document, HeaderFooter, PageNumbers, PageSetup};

use crate::text::str_lit;

/// What headers and footers show besides their own text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fields {
    pub title: String,
    /// The report date as shown, "31 December 2026"; empty when not set.
    pub date: String,
    /// Picture files the document holds (a logo must be one of them).
    pub media: Vec<String>,
}

impl Fields {
    pub fn of(doc: &Document) -> Self {
        Self {
            title: doc.meta.title.clone(),
            date: doc.meta.report_date.as_deref().map(ledger_model::dates::long).unwrap_or_default(),
            media: doc.media.keys().cloned().collect(),
        }
    }
}

/// One part of a header or footer as markup (inside `context`).
fn slot(s: &str, f: &Fields, numbers: PageNumbers, total: Option<usize>) -> String {
    let pat = str_lit(numbers.pattern());
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        let next = ["{title}", "{date}", "{page}", "{pages}"].iter().filter_map(|t| rest.find(t).map(|i| (i, *t))).min();
        let Some((i, token)) = next else {
            let _ = write!(out, "#{}", str_lit(rest));
            break;
        };
        if i > 0 {
            let _ = write!(out, "#{}", str_lit(&rest[..i]));
        }
        match token {
            "{title}" => {
                let _ = write!(out, "#{}", str_lit(&f.title));
            }
            "{date}" => {
                let _ = write!(out, "#{}", str_lit(&f.date));
            }
            "{page}" => {
                let _ = write!(out, "#counter(page).display({pat})");
            }
            _ => match total {
                Some(crate::UNKNOWN_TOTAL) => out.push('…'),
                Some(t) => {
                    let _ = write!(out, "#numbering({pat}, {t})");
                }
                // All pages of the document, as Word's NUMPAGES: the page of the end mark.
                None => {
                    let _ = write!(out, "#{{ let q = query(<ledger-end>); if q.len() > 0 {{ numbering({pat}, q.first().location().page()) }} }}");
                }
            },
        }
        rest = &rest[i + token.len()..];
    }
    out
}

/// `, header: ..., footer: ...` with three parts each (the rich form).
pub(crate) fn rich(r: &HeaderFooter, f: &Fields, total: Option<usize>) -> String {
    let row = |l: String, c: String, rt: String| {
        format!("text(size: 9pt, fill: luma(90))[#grid(columns: (1fr, auto, 1fr), align(left + horizon)[{l}], align(center + horizon)[{c}], align(right + horizon)[{rt}])]")
    };
    let mut s = String::new();
    let logo = r
        .logo
        .as_ref()
        .filter(|m| f.media.contains(m))
        .map(|m| format!("#box(image({}, height: 7mm)) ", str_lit(&crate::media_path(m))))
        .unwrap_or_default();
    let hl = format!("{logo}{}", slot(&r.header, f, r.numbers, total));
    if !(hl.is_empty() && r.header_center.is_empty() && r.header_right.is_empty()) {
        let h = row(hl, slot(&r.header_center, f, r.numbers, total), slot(&r.header_right, f, r.numbers, total));
        if r.first_page_different {
            let _ = write!(s, ", header: context if counter(page).get().first() > 1 {{ {h} }}");
        } else {
            let _ = write!(s, ", header: context {h}");
        }
    }
    let right = if r.footer_right.is_empty() && r.page_numbers { "Page {page} of {pages}" } else { &r.footer_right };
    if !(r.footer.is_empty() && r.footer_center.is_empty() && right.is_empty()) {
        let foot = row(slot(&r.footer, f, r.numbers, total), slot(&r.footer_center, f, r.numbers, total), slot(right, f, r.numbers, total));
        let _ = write!(s, ", footer: context {foot}");
    }
    s
}

/// The mark after the last block: `{pages}` counts the pages up to it.
pub(crate) const END_MARK: &str = "\n#metadata(none) <ledger-end>\n";

/// `, background: ...` for a watermark.
pub(crate) fn watermark(page: &PageSetup) -> String {
    let w = page.watermark.trim();
    if w.is_empty() {
        return String::new();
    }
    format!(", background: rotate(-35deg, text(size: 64pt, weight: \"bold\", fill: luma(228))[#{}])", str_lit(w))
}

/// What `main.typ` says after a section break's block: the new page rules,
/// and the page number to restart at.
pub(crate) fn section_rules(kind: &BlockKind, f: &Fields, total: Option<usize>) -> Option<String> {
    let s = section_of(kind)?;
    Some(s.text(f, total))
}

/// A section break's page setup and restart.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub page: PageSetup,
    pub restart_at: Option<u32>,
}

impl Section {
    pub(crate) fn text(&self, f: &Fields, total: Option<usize>) -> String {
        let mut s = crate::page_rules(&self.page, f, total, true);
        if let Some(n) = self.restart_at {
            let _ = writeln!(s, "#counter(page).update({n})");
        }
        s
    }
}

pub(crate) fn section_of(kind: &BlockKind) -> Option<Section> {
    match kind {
        BlockKind::SectionBreak { page, restart_at } => Some(Section { page: (**page).clone(), restart_at: *restart_at }),
        _ => None,
    }
}
