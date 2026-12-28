//! Runs of styled text, live fields, references and footnotes.

use std::collections::HashMap;

use ledger_calc::{Calc, show};
use ledger_model::{BlockId, CharStyleName, Document, Link, Run, Script, TextStyle};

use crate::escape::{escape, escape_url};
use crate::num;
use crate::preamble::{LEADING, font_command};

/// What the text of a document needs to know about the rest of it.
pub(crate) struct Ctx<'a> {
    pub doc: &'a Document,
    pub calc: &'a Calc,
    /// Caption labels, "Table 2".
    pub labels: HashMap<BlockId, String>,
    /// Column widths Typst gave each table block.
    pub tables: HashMap<BlockId, crate::tables::Measured>,
    /// The path of each block's figure inside the folder, by block and side.
    pub figures: HashMap<(BlockId, u8), String>,
}

/// The LaTeX label of a block.
pub(crate) fn label(b: BlockId) -> String {
    format!("b{}", b.0)
}

impl Ctx<'_> {
    fn styled(&self, text: &str, s: &TextStyle) -> String {
        if text.is_empty() {
            return String::new();
        }
        let mut t = escape(text);
        // The line commands of `ulem` go innermost, so long text still breaks.
        if let Some(c) = s.highlight {
            t = format!("\\lhl{{{}}}{{{t}}}", c.hex());
        }
        if s.strike {
            t = format!("\\sout{{{t}}}");
        }
        if s.underline {
            t = format!("\\uline{{{t}}}");
        }
        match s.script {
            Some(Script::Super) => t = format!("\\textsuperscript{{{t}}}"),
            Some(Script::Sub) => t = format!("\\textsubscript{{{t}}}"),
            None => {}
        }
        if let Some(c) = s.color {
            t = format!("\\textcolor[HTML]{{{}}}{{{t}}}", c.hex());
        }
        if let Some(h) = s.half_pt {
            let pt = f32::from(h) / 2.0;
            t = format!("{{\\fontsize{{{}pt}}{{{}pt}}\\selectfont {t}}}", num(pt), num(pt * LEADING));
        }
        if let Some(f) = s.font {
            t = format!("{{{} {t}}}", font_command(f));
        }
        if s.italic {
            t = format!("\\textit{{{t}}}");
        }
        if s.bold {
            t = format!("\\textbf{{{t}}}");
        }
        match s.char_style {
            Some(c @ (CharStyleName::Strong | CharStyleName::Emphasis)) => t = format!("\\ls{}{{{t}}}", c.name()),
            None => {}
        }
        match s.link.and_then(|l| self.doc.links.get(&l)) {
            Some(Link::Web(url)) => t = format!("\\href{{{}}}{{\\ledgerlink{{{t}}}}}", escape_url(url)),
            Some(Link::File(path)) => t = format!("\\href{{run:{}}}{{\\ledgerlink{{{t}}}}}", escape_url(path)),
            Some(Link::Heading(b)) if self.has_anchor(*b) => t = format!("\\hyperref[{}]{{\\ledgerlink{{{t}}}}}", label(*b)),
            _ => {}
        }
        t
    }

    /// Whether the block gets a `\label`: headings and captions do.
    fn has_anchor(&self, b: BlockId) -> bool {
        ledger_model::captions::ref_text(self.doc, &self.labels, b).is_some()
    }

    /// What a cross-reference shows: "Table~\ref{b5}" or a heading's text.
    fn reference(&self, b: BlockId, page: bool) -> String {
        let l = label(b);
        let Some(text) = ledger_model::captions::ref_text(self.doc, &self.labels, b) else {
            return escape(ledger_model::captions::MISSING_REF);
        };
        if page {
            return format!("\\pageref{{{l}}}");
        }
        match self.labels.get(&b).and_then(|t| t.split_once(' ')) {
            Some((word, _)) => format!("{word}~\\ref{{{l}}}"),
            None => format!("\\hyperref[{l}]{{{}}}", escape(&text)),
        }
    }

    pub fn runs(&self, runs: &[Run]) -> String {
        let mut out = String::new();
        for r in runs {
            match r {
                Run::Text { text, style } => out.push_str(&self.styled(text, style)),
                Run::Field { table, row, col } => out.push_str(&escape(&show::field_text(self.doc, self.calc, *table, *row, *col))),
                Run::Ref { block, page } => out.push_str(&self.reference(*block, *page)),
                Run::Note { text } => {
                    out.push_str(&format!("\\footnote{{{}}}", escape(text)));
                }
            }
        }
        out
    }

    /// The words only, for the contents list and bookmarks.
    pub fn plain(&self, runs: &[Run]) -> String {
        runs.iter()
            .map(|r| match r {
                Run::Text { text, .. } => escape(&text.replace(['\n', '\u{2028}'], " ")),
                Run::Field { table, row, col } => escape(&show::field_text(self.doc, self.calc, *table, *row, *col)),
                _ => String::new(),
            })
            .collect()
    }
}
