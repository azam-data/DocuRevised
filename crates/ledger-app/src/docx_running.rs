//! Running header and footer of the Word export, as in the PDF (P4-S3, P9-S6):
//! a left, centre and right part each, with the fields `{title}` and `{date}`
//! written as text and `{page}`, `{pages}` as Word fields (PAGE, NUMPAGES), so
//! Word fills them in. Section breaks become Word sections with their own
//! page size, margins and page number restart.

use docx_rs::{
    Docx, FieldCharType, Footer, Header, InstrNUMPAGES, InstrPAGE, InstrText, PageMargin, PageNumType,
    PageOrientationType, PageSize, Paragraph, Run, SectionProperty, Tab, TabValueType,
};
use ledger_model::{Document, HeaderFooter, PageSetup};

/// 9 pt, as in the PDF.
const HALF_PT: usize = 18;
const GREY: &str = "5A5A5A";
const TWIPS_PER_MM: f32 = 56.692_9;

fn twips(mm: f32) -> u32 {
    (mm * TWIPS_PER_MM).round().max(0.0) as u32
}

fn run(text: &str) -> Run {
    Run::new().add_text(text).size(HALF_PT).color(GREY)
}

/// A field run: begin, instruction, separate, a placeholder Word replaces, end.
fn field(instr: InstrText) -> Run {
    Run::new()
        .size(HALF_PT)
        .color(GREY)
        .add_field_char(FieldCharType::Begin, true)
        .add_instr_text(instr)
        .add_field_char(FieldCharType::Separate, false)
        .add_text("1")
        .add_field_char(FieldCharType::End, false)
}

/// One part's runs, its fields filled in or made Word fields.
fn slot(mut p: Paragraph, s: &str, title: &str, date: &str) -> Paragraph {
    let mut rest = s;
    while !rest.is_empty() {
        let next = ["{title}", "{date}", "{page}", "{pages}"].iter().filter_map(|t| rest.find(t).map(|i| (i, *t))).min();
        let Some((i, token)) = next else {
            p = p.add_run(run(rest));
            break;
        };
        if i > 0 {
            p = p.add_run(run(&rest[..i]));
        }
        p = match token {
            "{title}" => p.add_run(run(title)),
            "{date}" => p.add_run(run(date)),
            "{page}" => p.add_run(field(InstrText::PAGE(InstrPAGE::new()))),
            _ => p.add_run(field(InstrText::NUMPAGES(InstrNUMPAGES::new()))),
        };
        rest = &rest[i + token.len()..];
    }
    p
}

/// A header or footer line: a logo, left part, centre part at a centre tab, right part at a right tab.
fn line(logo: Option<Run>, parts: [&str; 3], text_w: i32, title: &str, date: &str) -> Paragraph {
    let w = text_w.max(0) as usize;
    let mut p = Paragraph::new()
        .add_tab(Tab::new().val(TabValueType::Center).pos(w / 2))
        .add_tab(Tab::new().val(TabValueType::Right).pos(w));
    if let Some(logo) = logo {
        p = p.add_run(logo).add_run(run(" "));
    }
    p = slot(p, parts[0], title, date);
    if !parts[1].is_empty() || !parts[2].is_empty() {
        p = slot(p.add_run(run("").add_tab()), parts[1], title, date);
    }
    if !parts[2].is_empty() {
        p = slot(p.add_run(run("").add_tab()), parts[2], title, date);
    }
    p
}

fn parts_of(r: &HeaderFooter) -> ([&str; 3], [&str; 3]) {
    let right = if r.footer_right.is_empty() && r.page_numbers { "Page {page} of {pages}" } else { r.footer_right.as_str() };
    (
        [r.header.trim(), r.header_center.as_str(), r.header_right.as_str()],
        [r.footer.trim(), r.footer_center.as_str(), right],
    )
}

/// `d` with the document's running header and footer. `text_w` is the text width in
/// twips, where the right part is aligned. Nothing is added when none is set.
pub fn add_running(mut d: Docx, doc: &Document, text_w: i32) -> Docx {
    let r = &doc.page.running;
    let title = doc.meta.title.as_str();
    let date = doc.meta.report_date.as_deref().map(ledger_model::dates::long).unwrap_or_default();
    let (h, f) = parts_of(r);
    let logo = crate::docx_images::logo(doc);
    // A watermark is put into the header afterwards, so it needs one.
    let has_header = h.iter().any(|s| !s.is_empty()) || logo.is_some() || !doc.page.watermark.trim().is_empty();
    let has_footer = f.iter().any(|s| !s.is_empty());
    if has_header {
        d = d.header(Header::new().add_paragraph(line(logo, h, text_w, title, &date)));
    }
    let footer = || Footer::new().add_paragraph(line(None, f, text_w, title, &date));
    if has_footer {
        d = d.footer(footer());
    }
    if has_header && r.first_page_different {
        // The first page gets its own (empty) header; it needs its own footer too,
        // or Word shows none there.
        d = d.first_header(Header::new().add_paragraph(Paragraph::new()));
        if has_footer {
            d = d.first_footer(footer());
        }
    }
    d
}

/// The Word section properties of a page setup (P9-S6): size, orientation,
/// margins and a page number restart. Headers and footers carry on from the
/// document's.
pub fn section(page: &PageSetup, restart_at: Option<u32>) -> SectionProperty {
    let (w, h) = page.page_size_mm();
    let m = page.margins;
    let mut size = PageSize::new().size(twips(w), twips(h));
    if page.landscape {
        size = size.orient(PageOrientationType::Landscape);
    }
    let margin = PageMargin::new()
        .top(twips(m.top_mm) as i32)
        .bottom(twips(m.bottom_mm) as i32)
        .left(twips(m.left_mm) as i32)
        .right(twips(m.right_mm) as i32);
    let mut s = SectionProperty::new().page_size(size).page_margin(margin);
    if let Some(n) = restart_at {
        s = s.page_num_type(PageNumType::new().start(n));
    }
    s
}
