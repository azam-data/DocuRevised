//! Page setup per section: paper, orientation and margins (`geometry`),
//! headers and footers (`fancyhdr`), page number style and the watermark.

use std::fmt::Write as _;

use ledger_model::{Document, PageNumbers, PageSetup, Paper};

use crate::escape::escape;
use crate::num;

/// The label at the end of the document; `{pages}` is its page.
pub(crate) const END_LABEL: &str = "ledger-end";

fn margins(p: &PageSetup) -> String {
    let m = p.margins;
    // Typst puts the header and footer 30% into the margin.
    format!(
        "top={}mm, right={}mm, bottom={}mm, left={}mm, headheight=8mm, headsep={}mm, footskip={}mm",
        num(m.top_mm),
        num(m.right_mm),
        num(m.bottom_mm),
        num(m.left_mm),
        num((m.top_mm * 0.3).max(2.0)),
        num((m.bottom_mm * 0.6).max(5.0)),
    )
}

/// The first page's setup, in the preamble.
pub(crate) fn geometry(p: &PageSetup) -> String {
    let paper = match p.paper {
        Paper::A4 => "a4paper",
        Paper::Letter => "letterpaper",
    };
    let turn = if p.landscape { ", landscape" } else { "" };
    format!("\\usepackage[{paper}{turn}, {}]{{geometry}}\n", margins(p))
}

/// The page setup after a section break; `before` is the section it ends.
pub(crate) fn new_section(p: &PageSetup, before: &PageSetup) -> String {
    let mut out = String::from("\\clearpage\n");
    let mut layout = String::new();
    if p.page_size_mm() != before.page_size_mm() {
        let (w, h) = p.page_size_mm();
        let _ = writeln!(out, "\\setlength{{\\paperwidth}}{{{}mm}}\\setlength{{\\paperheight}}{{{}mm}}", num(w), num(h));
        out.push_str("\\setlength{\\pdfpagewidth}{\\paperwidth}\\setlength{\\pdfpageheight}{\\paperheight}\n");
        layout = format!("layoutwidth={}mm, layoutheight={}mm, ", num(w), num(h));
    }
    let _ = writeln!(out, "\\newgeometry{{{layout}{}}}", margins(p));
    out.push_str("\\setlength{\\headwidth}{\\textwidth}\n");
    out
}

fn counter_command(n: PageNumbers) -> &'static str {
    match n {
        PageNumbers::Arabic => "\\arabic",
        PageNumbers::LowerRoman => "\\roman",
        PageNumbers::UpperRoman => "\\Roman",
    }
}

/// One part of a header or footer, with its fields.
fn slot(s: &str, doc: &Document) -> String {
    let date = doc.meta.report_date.as_deref().map(ledger_model::dates::long).unwrap_or_default();
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        let next = ["{title}", "{date}", "{page}", "{pages}"].iter().filter_map(|t| rest.find(t).map(|i| (i, *t))).min();
        let Some((i, token)) = next else {
            out.push_str(&escape(rest));
            break;
        };
        out.push_str(&escape(&rest[..i]));
        match token {
            "{title}" => out.push_str(&escape(&doc.meta.title)),
            "{date}" => out.push_str(&escape(&date)),
            "{page}" => out.push_str("\\thepage{}"),
            _ => {
                let _ = write!(out, "\\pageref*{{{END_LABEL}}}");
            }
        }
        rest = &rest[i + token.len()..];
    }
    out
}

/// Page style `ledgerN` (and `ledgerfirst` for a first page without a header),
/// the page number style and the watermark.
pub(crate) fn page_style(p: &PageSetup, doc: &Document, index: usize, first: bool) -> String {
    let r = &p.running;
    let name = format!("ledger{}", (b'a' + (index % 26) as u8) as char);
    let logo = r
        .logo
        .as_ref()
        .filter(|m| doc.media.contains_key(*m) && !m.ends_with(".svg"))
        .map(|m| format!("\\includegraphics[height=7mm]{{media/{m}}} "))
        .unwrap_or_default();
    let head = [format!("{logo}{}", slot(&r.header, doc)), slot(&r.header_center, doc), slot(&r.header_right, doc)];
    let right = if r.footer_right.is_empty() && r.page_numbers { "Page {page} of {pages}" } else { &r.footer_right };
    let foot = [slot(&r.footer, doc), slot(&r.footer_center, doc), slot(right, doc)];
    let style = |name: &str, with_head: bool| {
        let mut s = format!("\\fancypagestyle{{{name}}}{{\\fancyhf{{}}\\renewcommand{{\\headrulewidth}}{{0pt}}");
        for (cmd, parts, on) in [("fancyhead", &head, with_head), ("fancyfoot", &foot, true)] {
            for (side, text) in ["L", "C", "R"].iter().zip(parts) {
                if on && !text.is_empty() {
                    let _ = write!(s, "\n  \\{cmd}[{side}]{{\\rmfamily\\fontsize{{9pt}}{{11pt}}\\selectfont\\color[HTML]{{5A5A5A}}{text}}}");
                }
            }
        }
        s.push_str("}\n");
        s
    };
    let mut out = style(&name, true);
    let _ = writeln!(out, "\\renewcommand{{\\thepage}}{{{}{{page}}}}", counter_command(r.numbers));
    let _ = writeln!(out, "\\pagestyle{{{name}}}");
    if first && r.first_page_different {
        out.push_str(&style("ledgerfirst", false));
        out.push_str("\\thispagestyle{ledgerfirst}\n");
    }
    let _ = writeln!(out, "\\renewcommand{{\\lwatermark}}{{{}}}", escape(p.watermark.trim()));
    out
}
