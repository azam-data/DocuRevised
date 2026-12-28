//! The document as GitHub-flavoured Markdown (P13-S4, D9, pulled into Phase 10
//! for the PDF's Markdown layer). Tables hold the values as shown, never
//! formulas. Pictures and charts are listed as [`Asset`]s for the caller to
//! write next to the `.md` file.

use std::collections::HashMap;

use ledger_calc::{Calc, show};
use ledger_model::{
    BlockId, BlockKind, CaptionKind, ChartId, ColumnItem, ContentsKind, Document, ImageSpec, Link, ListKind, Paragraph, Run, Script,
    Table, TextStyle,
};

use crate::extract::shown_rows;

#[derive(Debug, Clone, PartialEq)]
pub enum AssetSource {
    /// A chart, to be drawn as PNG.
    Chart(ChartId),
    /// A picture file of the document, copied as it is.
    Media(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    /// File name inside the assets folder.
    pub name: String,
    pub source: AssetSource,
}

pub struct Markdown {
    pub text: String,
    pub assets: Vec<Asset>,
}

/// Characters Markdown would read as markup, escaped.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '~') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A line that would start a heading, list, quote or rule gets a backslash.
fn escape_line_start(line: &str) -> String {
    let t = line.trim_start();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if t.starts_with(['#', '+', '-', '=']) {
        format!("\\{t}")
    } else if digits > 0 && t[digits..].starts_with(['.', ')']) {
        format!("{}\\{}", &t[..digits], &t[digits..])
    } else {
        t.to_string()
    }
}

/// An anchor as GitHub makes it from heading text.
fn slug(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' | '-' => Some('-'),
            c if c.is_alphanumeric() || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

struct Writer<'a> {
    doc: &'a Document,
    calc: &'a Calc,
    folder: &'a str,
    labels: HashMap<BlockId, String>,
    /// Link target of every heading and caption.
    anchors: HashMap<BlockId, String>,
    notes: Vec<String>,
    assets: Vec<Asset>,
}

impl Writer<'_> {
    fn styled(&self, text: &str, s: &TextStyle) -> String {
        // Markers may not touch spaces, so those stay outside.
        let inner = text.trim_matches([' ', '\n']);
        if inner.is_empty() {
            return escape(text);
        }
        let start = text.len() - text.trim_start_matches([' ', '\n']).len();
        let (lead, tail) = (&text[..start], &text[start + inner.len()..]);
        let mut t = escape(inner);
        if let Some(script) = s.script {
            let tag = if script == Script::Super { "sup" } else { "sub" };
            t = format!("<{tag}>{t}</{tag}>");
        }
        if s.underline {
            t = format!("<u>{t}</u>");
        }
        if s.strike {
            t = format!("~~{t}~~");
        }
        let bold = s.bold || s.char_style == Some(ledger_model::CharStyleName::Strong);
        let italic = s.italic || s.char_style == Some(ledger_model::CharStyleName::Emphasis);
        if italic {
            t = format!("*{t}*");
        }
        if bold {
            t = format!("**{t}**");
        }
        match s.link.and_then(|l| self.doc.links.get(&l)) {
            Some(Link::Web(url)) => t = format!("[{t}](<{url}>)"),
            Some(Link::File(path)) => t = format!("[{t}](<{}>)", path.replace('\\', "/")),
            Some(Link::Heading(b)) => {
                if let Some(a) = self.anchors.get(b) {
                    t = format!("[{t}](#{a})");
                }
            }
            None => {}
        }
        format!("{}{t}{}", escape(lead), escape(tail))
    }

    fn runs(&mut self, runs: &[Run]) -> String {
        let mut out = String::new();
        for r in runs {
            match r {
                Run::Text { text, style } => out.push_str(&self.styled(text, style)),
                Run::Field { table, row, col } => out.push_str(&escape(&show::field_text(self.doc, self.calc, *table, *row, *col))),
                Run::Note { text } => {
                    self.notes.push(text.clone());
                    out.push_str(&format!("[^{}]", self.notes.len()));
                }
                // Markdown has no pages: a page reference shows the label too.
                Run::Ref { block, .. } => {
                    let text = ledger_model::captions::ref_text(self.doc, &self.labels, *block)
                        .unwrap_or_else(|| ledger_model::captions::MISSING_REF.into());
                    match self.anchors.get(block) {
                        Some(a) => out.push_str(&format!("[{}](#{a})", escape(&text))),
                        None => out.push_str(&escape(&text)),
                    }
                }
            }
        }
        // A soft break (Shift+Enter) is a Markdown hard break.
        out.replace('\u{2028}', "\\\n")
    }

    fn paragraph(&mut self, id: BlockId, p: &Paragraph, after_table: bool) -> String {
        let body = self.runs(&p.runs);
        if body.trim().is_empty() && p.caption.is_none() {
            return String::new();
        }
        if let (Some(_), Some(label)) = (p.caption, self.labels.get(&id)) {
            return format!("<a id=\"{}\"></a>\n*{label}: {}*", self.anchors[&id], body.replace('*', ""));
        }
        let body = body.split('\n').map(escape_line_start).collect::<Vec<_>>().join("\n");
        match p.style.as_deref() {
            Some("Title") => format!("# {body}"),
            Some("Quote") => format!("> {}", body.replace('\n', "\n> ")),
            Some("Note") if after_table => format!("*{}*", body.replace('*', "")),
            _ => body,
        }
    }

    /// A pipe table. Header rows fold into one ("Outflow / Week 1"), columns
    /// are padded so the raw file reads as aligned text.
    fn table(&self, t: &Table) -> String {
        let rows = shown_rows(self.calc, t);
        let n = t.columns.len();
        let head_rows = (t.header_rows as usize).min(rows.len());
        let mut head = vec![Vec::<String>::new(); n];
        for row in &rows[..head_rows] {
            let mut c = 0;
            while c < n {
                let (text, _, span) = &row[c];
                let span = (*span).max(1).min(n - c);
                for h in &mut head[c..c + span] {
                    if !text.is_empty() && h.last() != Some(text) {
                        h.push(text.clone());
                    }
                }
                c += span;
            }
        }
        let cell = |s: &str| escape(s).replace(['\n', '\u{2028}'], " ");
        let mut lines: Vec<Vec<String>> = vec![head.iter().map(|h| cell(&h.join(" / "))).collect()];
        let mut right = vec![false; n];
        for (r, row) in rows.iter().enumerate().skip(head_rows) {
            let total = t.style.total_row && r + 1 == rows.len() && rows.len() > 1;
            lines.push(
                row.iter()
                    .enumerate()
                    .map(|(c, (s, align, _))| {
                        if *align == ledger_model::HAlign::Right {
                            right[c] = true;
                        }
                        let s = cell(s);
                        if total && !s.is_empty() { format!("**{s}**") } else { s }
                    })
                    .collect(),
            );
        }
        let width: Vec<usize> = (0..n).map(|c| lines.iter().map(|l| l[c].chars().count()).max().unwrap_or(0).max(4)).collect();
        let row_text = |l: &[String]| {
            let cells: Vec<String> = l
                .iter()
                .enumerate()
                .map(|(c, s)| {
                    let pad = " ".repeat(width[c] - s.chars().count());
                    if right[c] { format!("{pad}{s}") } else { format!("{s}{pad}") }
                })
                .collect();
            format!("| {} |", cells.join(" | "))
        };
        let rule: Vec<String> = (0..n).map(|c| if right[c] { format!("{}:", "-".repeat(width[c] - 1)) } else { "-".repeat(width[c]) }).collect();
        let mut out = Vec::new();
        if let Some(unit) = t.style.caption_in(self.calc.doc_unit()) {
            out.push(format!("*{}*\n", escape(&unit).replace("\\*", "")));
        }
        out.push(row_text(&lines[0]));
        out.push(format!("| {} |", rule.join(" | ")));
        out.extend(lines[1..].iter().map(|l| row_text(l)));
        out.join("\n")
    }

    fn chart(&mut self, id: ChartId) -> String {
        let Some(c) = self.doc.charts.get(&id) else { return String::new() };
        let name = format!("chart-{}.png", id.0);
        let alt = if c.title.trim().is_empty() { "Chart" } else { c.title.trim() };
        let out = format!("![{}]({}/{name})", escape(alt), self.folder);
        self.assets.push(Asset { name, source: AssetSource::Chart(id) });
        out
    }

    fn picture(&mut self, i: &ImageSpec) -> String {
        if !self.doc.media.contains_key(&i.media) {
            return "*\\[Picture missing\\]*".to_string();
        }
        let alt = if i.alt.trim().is_empty() { "Picture" } else { i.alt.trim() };
        let asset = Asset { name: i.media.clone(), source: AssetSource::Media(i.media.clone()) };
        if !self.assets.contains(&asset) {
            self.assets.push(asset);
        }
        format!("![{}]({}/{})", escape(alt), self.folder, i.media)
    }

    fn contents(&mut self, kind: ContentsKind) -> String {
        let mut out = format!("**{}**\n", escape(kind.title()));
        for e in ledger_model::contents::entries(self.doc, kind) {
            let indent = "  ".repeat(e.level.saturating_sub(1) as usize);
            match self.anchors.get(&e.block) {
                Some(a) => out.push_str(&format!("\n{indent}- [{}](#{a})", escape(&e.text))),
                None => out.push_str(&format!("\n{indent}- {}", escape(&e.text))),
            }
        }
        out
    }
}

/// The anchor of every heading (from its text, as GitHub does it) and caption
/// (from its label).
fn anchors(doc: &Document, calc: &Calc, labels: &HashMap<BlockId, String>) -> HashMap<BlockId, String> {
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut out = HashMap::new();
    for b in &doc.blocks {
        match &b.kind {
            BlockKind::Heading { para, .. } => {
                let text: String = para
                    .runs
                    .iter()
                    .map(|r| match r {
                        Run::Text { text, .. } => text.clone(),
                        Run::Field { table, row, col } => show::field_text(doc, calc, *table, *row, *col),
                        _ => String::new(),
                    })
                    .collect();
                let base = slug(&text);
                let n = used.entry(base.clone()).or_default();
                out.insert(b.id, if *n == 0 { base } else { format!("{base}-{n}") });
                *n += 1;
            }
            _ => {
                if let Some(l) = labels.get(&b.id) {
                    out.insert(b.id, slug(l));
                }
            }
        }
    }
    out
}

/// The document as Markdown; pictures and charts are linked as `folder/name`.
pub fn markdown(doc: &Document, calc: &Calc, folder: &str) -> Markdown {
    let labels = ledger_model::captions::caption_labels(doc);
    let anchors = anchors(doc, calc, &labels);
    let markers = ledger_model::lists::markers(doc);
    let mut w = Writer { doc, calc, folder, labels, anchors, notes: Vec::new(), assets: Vec::new() };
    let mut out = String::new();
    let mut after_table = false;
    let mut in_list = false;
    for block in &doc.blocks {
        let mut is_item = false;
        let part = match &block.kind {
            BlockKind::Paragraph { para } => match (&para.list, markers.get(&block.id)) {
                (Some(item), Some(m)) => {
                    is_item = true;
                    // Markdown numbers only with digits; other styles read the same.
                    let marker = match item.kind {
                        ListKind::Bullet => "-".to_string(),
                        ListKind::Number => format!("{}.", m.number),
                    };
                    let indent = "   ".repeat(item.level as usize);
                    let body = w.runs(&para.runs).replace('\n', &format!("\n{indent}   "));
                    format!("{indent}{marker} {body}")
                }
                _ => w.paragraph(block.id, para, after_table),
            },
            BlockKind::Heading { level, para } => {
                format!("{} {}", "#".repeat((*level).clamp(1, 6) as usize), w.runs(&para.runs).replace("\\\n", " "))
            }
            BlockKind::Table { table } if calc.prints_table(*table) => doc
                .tables
                .get(table)
                .filter(|t| !t.rows.is_empty() && !t.columns.is_empty())
                .map(|t| w.table(t))
                .unwrap_or_default(),
            BlockKind::Table { .. } => String::new(),
            BlockKind::Chart { chart } => w.chart(*chart),
            BlockKind::Image { image } => w.picture(image),
            BlockKind::Columns { left, right } => {
                let mut sides = Vec::new();
                for side in [left, right].into_iter().flatten() {
                    sides.push(match side {
                        ColumnItem::Chart(id) => w.chart(*id),
                        ColumnItem::Image(i) => w.picture(i),
                    });
                }
                sides.join("\n\n")
            }
            BlockKind::Shape { shape } => escape_line_start(&escape(shape.text.trim())),
            BlockKind::Contents { contents } => w.contents(*contents),
            // Markdown has no pages.
            BlockKind::PageBreak | BlockKind::SectionBreak { .. } => String::new(),
        };
        if part.is_empty() {
            continue;
        }
        // Items of a list sit on consecutive lines.
        if !out.is_empty() {
            out.push_str(if is_item && in_list { "\n" } else { "\n\n" });
        }
        out.push_str(&part);
        in_list = is_item;
        after_table = matches!(block.kind, BlockKind::Table { .. }) || (after_table && matches!(&block.kind, BlockKind::Paragraph { para } if para.caption == Some(CaptionKind::Table)));
    }
    for (i, note) in w.notes.iter().enumerate() {
        out.push_str(&format!("\n\n[^{}]: {}", i + 1, escape(note).replace('\n', " ")));
    }
    out.push('\n');
    Markdown { text: out, assets: w.assets }
}
