//! What Ledger puts on the clipboard (P8-S3): its own format (JSON of a
//! [`Fragment`]), plain text and HTML for other programs. No egui. Text and
//! tables are written as they show on the page (fields and formulas with their
//! values, under the cell's number format).
//!
//! Pasting back: if the system clipboard still holds the plain text Ledger put
//! there, the own format is used (styles, tables and charts survive). Else the
//! HTML from Word, Excel or a browser, if it has any formatting (P12-S4); else
//! the plain text.

use std::fmt::Write as _;

use ledger_calc::{Calc, show};
use ledger_model::{Alignment, DocPos, DocRange, Document, Fragment, Paragraph, Piece, Run, Table};

use crate::session::Session;

/// One copy in every format.
#[derive(Debug, Clone, PartialEq)]
pub struct Copied {
    pub plain: String,
    pub html: String,
    /// Ledger's own format.
    pub ledger: String,
}

/// Ledger's own copy, kept by the app next to the system clipboard.
#[derive(Debug, Clone, Default)]
pub struct Clipboard {
    last: Option<(String, Fragment)>,
}

impl Clipboard {
    /// Remember what was copied.
    pub fn remember(&mut self, copied: &Copied, frag: Fragment) {
        self.last = Some((copied.plain.clone(), frag));
    }

    /// The fragment to paste when the system clipboard holds `system_text`.
    pub fn fragment_for(&self, system_text: &str) -> Option<&Fragment> {
        self.last.as_ref().filter(|(plain, _)| plain == system_text).map(|(_, f)| f)
    }
}

/// Copy the selection: the fragment and its three formats.
pub fn copy(session: &Session, range: DocRange) -> Option<(Fragment, Copied)> {
    let frag = session.copy_range(range)?;
    let copied = Copied {
        plain: plain_text(&session.doc, session.calc(), &frag),
        html: html(&session.doc, session.calc(), &frag),
        ledger: frag.to_json(),
    };
    Some((frag, copied))
}

/// The system clipboard's HTML, if it holds any.
pub fn system_html() -> Option<String> {
    arboard::Clipboard::new().ok()?.get().html().ok()
}

/// Letters and digits only: what two forms of the same copy agree on.
fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The HTML as a fragment, when it is worth more than the plain text: it has a
/// table, heading, list or formatting, and its words are the ones being pasted.
fn rich_fragment(html: &str, system_text: &str) -> Option<Fragment> {
    let doc = ledger_io::html_paste::read(html)?;
    let (first, last) = (doc.blocks.first()?, doc.blocks.last()?);
    let all = DocRange::new(DocPos::new(first.id, 0), DocPos::new(last.id, usize::MAX));
    let frag = ledger_model::copy_range(&doc, all)?;
    let formatted = frag.pieces.iter().any(|p| match p {
        Piece::Text { heading, para } => {
            heading.is_some()
                || para.list.is_some()
                || para.align != Alignment::Left
                || para.runs.iter().any(|r| matches!(r, Run::Text { style, .. } if *style != Default::default()))
        }
        _ => true,
    });
    // Word's list markers are in the plain text but not in the paragraphs, so
    // look for each piece's start rather than comparing the whole.
    let wanted = letters(system_text);
    let same = frag.pieces.iter().all(|p| {
        let words = match p {
            Piece::Text { para, .. } => para.runs.iter().filter_map(|r| if let Run::Text { text, .. } = r { Some(text.as_str()) } else { None }).collect(),
            _ => String::new(),
        };
        wanted.contains(&letters(&words).chars().take(30).collect::<String>())
    });
    (formatted && same && !wanted.is_empty()).then_some(frag)
}

/// Paste at `at`: Ledger's own copy if `system_text` is still it, else the
/// formatted `html`, else the text.
pub fn paste(session: &mut Session, board: &Clipboard, at: DocPos, system_text: &str, html: Option<&str>) -> Option<DocPos> {
    if let Some(frag) = board.fragment_for(system_text) {
        return session.paste(at, &frag.clone());
    }
    match html.and_then(|h| rich_fragment(h, system_text)) {
        Some(frag) => session.paste_rich(at, &frag),
        None => session.paste_text(at, system_text),
    }
}

fn ref_shown(doc: &Document, block: ledger_model::BlockId) -> String {
    let labels = ledger_model::captions::caption_labels(doc);
    ledger_model::captions::ref_text(doc, &labels, block).unwrap_or_else(|| ledger_model::captions::MISSING_REF.into())
}

fn paragraph_text(doc: &Document, calc: &Calc, p: &Paragraph) -> String {
    p.runs
        .iter()
        .map(|r| match r {
            Run::Text { text, .. } => text.clone(),
            Run::Field { table, row, col } => show::field_text(doc, calc, *table, *row, *col),
            Run::Ref { block, .. } => ref_shown(doc, *block),
            Run::Note { .. } => String::new(),
        })
        .collect()
}

fn cell_text(calc: &Calc, t: &Table, r: usize, c: usize) -> String {
    let (row, col) = (t.rows[r], t.columns[c].id);
    show::cell_shown(calc, t, row, col)
}

/// The fragment as plain text: a line per paragraph, a table row per line with tabs between cells.
pub fn plain_text(doc: &Document, calc: &Calc, frag: &Fragment) -> String {
    let mut lines: Vec<String> = Vec::new();
    for piece in &frag.pieces {
        match piece {
            Piece::Text { para, .. } => lines.push(paragraph_text(doc, calc, para)),
            Piece::Table { table } => {
                for r in 0..table.rows.len() {
                    let cells: Vec<String> = (0..table.columns.len()).map(|c| cell_text(calc, table, r, c)).collect();
                    lines.push(cells.join("\t"));
                }
            }
            Piece::Chart { chart } => lines.push(format!("[Chart: {}]", chart.title)),
            Piece::Columns { left, right } => {
                lines.push(format!("[Charts: {} | {}]", side_title(left), side_title(right)));
            }
            Piece::PageBreak | Piece::SectionBreak { .. } => lines.push(String::new()),
            Piece::Image { image, .. } => lines.push(format!("[Picture: {}]", image.alt)),
            Piece::Contents { contents } => lines.push(format!("[{}]", contents.title())),
            Piece::Shape { shape } => lines.push(shape.text.clone()),
        }
    }
    lines.join("\n")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn align_css(a: Alignment) -> &'static str {
    match a {
        Alignment::Left => "left",
        Alignment::Center => "center",
        Alignment::Right => "right",
        Alignment::Justify => "justify",
    }
}

fn paragraph_html(doc: &Document, calc: &Calc, p: &Paragraph) -> String {
    let mut out = String::new();
    for r in &p.runs {
        let (text, style) = match r {
            Run::Text { text, style } => (escape(text), *style),
            Run::Field { table, row, col } => (escape(&show::field_text(doc, calc, *table, *row, *col)), Default::default()),
            Run::Ref { block, .. } => (escape(&ref_shown(doc, *block)), Default::default()),
            Run::Note { .. } => continue,
        };
        let (b, i, u) = (style.bold, style.italic, style.underline);
        let start = out.len();
        let _ = write!(
            out,
            "{}{}{}{text}{}{}{}",
            if b { "<b>" } else { "" },
            if i { "<i>" } else { "" },
            if u { "<u>" } else { "" },
            if u { "</u>" } else { "" },
            if i { "</i>" } else { "" },
            if b { "</b>" } else { "" },
        );
        // A web or file link (P9-S11) keeps its address.
        if let Some(url) = ledger_model::links::target(doc, style.link).and_then(|l| l.url()) {
            out.insert_str(start, &format!("<a href=\"{}\">", escape(&url).replace('"', "&quot;")));
            out.push_str("</a>");
        }
    }
    out
}

/// The fragment as HTML (headings, paragraphs with alignment, bold, italic and underline, tables).
pub fn html(doc: &Document, calc: &Calc, frag: &Fragment) -> String {
    let mut out = String::new();
    for piece in &frag.pieces {
        match piece {
            Piece::Text { heading, para } => {
                let tag = match heading {
                    Some(l) => format!("h{}", (*l).clamp(1, 6)),
                    None => "p".into(),
                };
                let _ = writeln!(out, "<{tag} style=\"text-align:{}\">{}</{tag}>", align_css(para.align), paragraph_html(doc, calc, para));
            }
            Piece::Table { table } => {
                out.push_str("<table border=\"1\" cellspacing=\"0\">\n");
                for r in 0..table.rows.len() {
                    let tag = if (r as u32) < table.header_rows { "th" } else { "td" };
                    out.push_str("<tr>");
                    for c in 0..table.columns.len() {
                        let _ = write!(out, "<{tag}>{}</{tag}>", escape(&cell_text(calc, table, r, c)));
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</table>\n");
            }
            Piece::Chart { chart } => {
                let _ = writeln!(out, "<p>[Chart: {}]</p>", escape(&chart.title));
            }
            Piece::Columns { left, right } => {
                let _ = writeln!(out, "<p>[Charts: {} | {}]</p>", escape(&side_title(left)), escape(&side_title(right)));
            }
            Piece::PageBreak | Piece::SectionBreak { .. } => out.push_str("<hr>\n"),
            Piece::Image { image, .. } => {
                let _ = writeln!(out, "<p>[Picture: {}]</p>", escape(&image.alt));
            }
            Piece::Contents { contents } => {
                let _ = writeln!(out, "<p>[{}]</p>", contents.title());
            }
            Piece::Shape { shape } => {
                let _ = writeln!(out, "<p>{}</p>", escape(&shape.text));
            }
        }
    }
    out
}

/// A copied two-column side as text: the chart's title or the picture's description.
fn side_title(s: &Option<ledger_model::SidePiece>) -> String {
    match s {
        Some(ledger_model::SidePiece::Chart { chart }) => chart.title.clone(),
        Some(ledger_model::SidePiece::Image { image, .. }) => format!("Picture {}", image.alt).trim().to_string(),
        None => String::new(),
    }
}
