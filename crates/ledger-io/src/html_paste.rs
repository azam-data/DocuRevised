//! HTML from another program's clipboard (Word, Excel, a browser) as a
//! document: styled text, headings, lists, links and tables (P12-S4). The app
//! copies the whole result into a fragment and pastes that.

use std::collections::{BTreeMap, HashSet};

use ledger_model::lists::MAX_LEVEL;
use ledger_model::{
    Alignment, Block, BlockKind, Borders, Cell, CellInput, Column, Document, HAlign, Link, ListItem, ListKind, ListStart,
    Merge, Paragraph, Rgb, Run, Script, Table, TableId, TableKind, TableStyle, TextStyle,
};
use scraper::node::{Element, Node};
use ego_tree::NodeRef;
use scraper::Html;

/// What a paragraph takes from the elements around it.
#[derive(Clone, Default)]
struct Context {
    style: TextStyle,
    heading: Option<u8>,
    align: Alignment,
    list: Option<ListItem>,
    /// Open `ul` and `ol` elements.
    lists: Vec<ListKind>,
}

struct Reader {
    doc: Document,
    runs: Vec<Run>,
    /// The context of the paragraph being read.
    para: Context,
}

/// Read clipboard HTML. `None` when it holds no text or table.
pub fn read(html: &str) -> Option<Document> {
    // Windows may hand over the CF_HTML header before the markup.
    let html = &html[html.find('<')?..];
    let parsed = Html::parse_document(html);
    let mut r = Reader { doc: Document::new("Clipboard"), runs: vec![], para: Context::default() };
    for n in parsed.tree.root().children() {
        r.node(n, &Context::default());
    }
    r.flush();
    (!r.doc.blocks.is_empty()).then_some(r.doc)
}

/// `name: value` pairs of a `style` attribute, names in lower case.
fn css(e: &Element) -> BTreeMap<String, String> {
    e.attr("style")
        .unwrap_or("")
        .split(';')
        .filter_map(|d| d.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect()
}

fn colour(v: &str) -> Option<Rgb> {
    let v = v.trim().to_ascii_lowercase();
    if let Some(inner) = v.strip_prefix("rgb(").or_else(|| v.strip_prefix("rgba(")) {
        let mut parts = inner.trim_end_matches(')').split(',').map(|p| p.trim().parse::<f32>().ok());
        let (r, g, b) = (parts.next()??, parts.next()??, parts.next()??);
        if parts.next().flatten() == Some(0.0) {
            return None;
        }
        return Some(Rgb(r as u8, g as u8, b as u8));
    }
    match v.as_str() {
        "red" => Some(Rgb(255, 0, 0)),
        "green" => Some(Rgb(0, 128, 0)),
        "blue" => Some(Rgb(0, 0, 255)),
        "yellow" => Some(Rgb(255, 255, 0)),
        _ => v.strip_prefix('#').and_then(Rgb::parse),
    }
}

/// Black and near black are the page's own text colour.
fn text_colour(v: &str) -> Option<Rgb> {
    colour(v).filter(|c| c.0 >= 0x50 || c.1 >= 0x50 || c.2 >= 0x50)
}

/// White and near white are the page itself.
fn fill_colour(v: &str) -> Option<Rgb> {
    colour(v).filter(|c| c.0 < 0xF0 || c.1 < 0xF0 || c.2 < 0xF0)
}

fn bold_of(v: &str) -> Option<bool> {
    match v {
        "bold" | "bolder" => Some(true),
        "normal" | "lighter" => Some(false),
        _ => v.parse::<u16>().ok().map(|w| w >= 600),
    }
}

fn hidden(e: &Element) -> bool {
    let css = css(e);
    css.get("display").is_some_and(|v| v == "none") || css.get("mso-list").is_some_and(|v| v.eq_ignore_ascii_case("ignore"))
}

fn skipped(name: &str) -> bool {
    matches!(name, "head" | "script" | "style" | "title" | "meta" | "noscript" | "template" | "svg" | "img" | "object")
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "ul" | "ol" | "blockquote" | "section" | "article"
            | "header" | "footer" | "nav" | "main" | "aside" | "pre" | "tr" | "figure" | "figcaption" | "dl" | "dt" | "dd"
            | "body" | "html" | "table" | "caption" | "hr"
    )
}

/// All text under `n`, hidden parts left out.
fn all_text(n: NodeRef<Node>, out: &mut String) {
    match n.value() {
        Node::Text(t) => out.push_str(t),
        Node::Element(e) if !hidden(e) && !skipped(e.name()) => {
            if e.name() == "br" {
                out.push('\u{2028}');
            }
            for c in n.children() {
                all_text(c, out);
            }
            if matches!(e.name(), "p" | "div" | "li") {
                out.push('\u{2028}');
            }
        }
        _ => {}
    }
}

/// Spaces, tabs and line ends in the markup are one space; non-breaking
/// spaces stay until the text is trimmed.
fn collapse(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `Item` or `1.`: the marker Word writes before a list paragraph.
fn word_marker(n: NodeRef<Node>) -> Option<String> {
    n.descendants().find_map(|d| match d.value() {
        Node::Element(e) if css(e).get("mso-list").is_some_and(|v| v.eq_ignore_ascii_case("ignore")) => {
            Some(d.descendants().filter_map(|t| t.value().as_text().map(|t| t.to_string())).collect::<String>())
        }
        _ => None,
    })
}

impl Reader {
    fn node(&mut self, n: NodeRef<Node>, cx: &Context) {
        let e = match n.value() {
            Node::Text(t) => return self.text(t, cx),
            Node::Element(e) => e,
            _ => return,
        };
        let name = e.name();
        if hidden(e) || skipped(name) {
            return;
        }
        if name == "br" {
            if !self.runs.is_empty() {
                self.push_run("\u{2028}", self.para.style);
            }
            return;
        }
        if name == "table" {
            self.flush();
            return self.table(n, cx);
        }
        let mut cx = cx.clone();
        self.style(e, &mut cx);
        match name {
            "h1" => cx.heading = Some(1),
            "h2" => cx.heading = Some(2),
            "h3" | "h4" | "h5" | "h6" => cx.heading = Some(3),
            "ul" => cx.lists.push(ListKind::Bullet),
            "ol" => cx.lists.push(ListKind::Number),
            "li" => {
                let kind = cx.lists.last().copied().unwrap_or(ListKind::Bullet);
                let level = (cx.lists.len().saturating_sub(1) as u8).min(MAX_LEVEL);
                cx.list = Some(ListItem { kind, level, start: ListStart::Auto });
            }
            "p" => {
                // Word writes its lists as paragraphs with a marker of their own.
                if let Some(list) = css(e).get("mso-list") {
                    let level = list
                        .split_whitespace()
                        .find_map(|w| w.strip_prefix("level"))
                        .and_then(|l| l.parse::<u8>().ok())
                        .unwrap_or(1);
                    let marker = word_marker(n).unwrap_or_default();
                    let marker = marker.trim();
                    let numbered = marker.ends_with(['.', ')']) && marker.starts_with(|c: char| c.is_alphanumeric());
                    let kind = if numbered { ListKind::Number } else { ListKind::Bullet };
                    cx.list = Some(ListItem { kind, level: (level.max(1) - 1).min(MAX_LEVEL), start: ListStart::Auto });
                }
            }
            _ => {}
        }
        let block = is_block(name);
        if block {
            self.flush();
        }
        if self.runs.is_empty() {
            self.para = cx.clone();
        }
        for c in n.children() {
            self.node(c, &cx);
        }
        if block {
            self.flush();
        }
    }

    /// The formatting element `e` adds.
    fn style(&mut self, e: &Element, cx: &mut Context) {
        let s = &mut cx.style;
        match e.name() {
            "b" | "strong" => s.bold = true,
            "i" | "em" => s.italic = true,
            "u" | "ins" => s.underline = true,
            "s" | "strike" | "del" => s.strike = true,
            "sup" => s.script = Some(Script::Super),
            "sub" => s.script = Some(Script::Sub),
            "a" => {
                let href = e.attr("href").unwrap_or("");
                if let Some(link @ Link::Web(_)) = Link::parse(href) {
                    let id = self.doc.links.keys().next_back().map_or(1, |k| k + 1);
                    self.doc.links.insert(id, link);
                    s.link = Some(id);
                }
            }
            _ => {}
        }
        let css = css(e);
        let get = |k: &str| css.get(k).map(|v| v.to_ascii_lowercase());
        if let Some(b) = get("font-weight").and_then(|v| bold_of(&v)) {
            s.bold = b;
        }
        if let Some(v) = get("font-style") {
            s.italic = v == "italic" || v == "oblique";
        }
        if let Some(v) = get("text-decoration").or_else(|| get("text-decoration-line")) {
            // A link's underline is its own look.
            s.underline |= v.contains("underline") && s.link.is_none();
            s.strike |= v.contains("line-through");
        }
        match get("vertical-align").as_deref() {
            Some("super") => s.script = Some(Script::Super),
            Some("sub") => s.script = Some(Script::Sub),
            _ => {}
        }
        if s.link.is_none()
            && let Some(v) = get("color")
        {
            s.color = text_colour(&v);
        }
        if let Some(v) = get("background-color").or_else(|| get("background"))
            && !is_block(e.name())
            && !matches!(e.name(), "td" | "th")
        {
            s.highlight = fill_colour(&v);
        }
        let align = get("text-align").or_else(|| e.attr("align").map(str::to_ascii_lowercase));
        match align.as_deref() {
            Some("center") => cx.align = Alignment::Center,
            Some("right") => cx.align = Alignment::Right,
            Some("justify") => cx.align = Alignment::Justify,
            Some("left") => cx.align = Alignment::Left,
            _ => {}
        }
    }

    fn text(&mut self, t: &str, cx: &Context) {
        let mut t = collapse(t);
        if self.runs.is_empty() {
            t = t.trim_start_matches(' ').to_string();
            if t.is_empty() {
                return;
            }
            self.para = cx.clone();
        } else if t.starts_with(' ') && matches!(self.runs.last(), Some(Run::Text { text, .. }) if text.ends_with([' ', '\u{2028}'])) {
            t.remove(0);
        }
        self.push_run(&t, cx.style);
    }

    fn push_run(&mut self, t: &str, style: TextStyle) {
        if t.is_empty() {
            return;
        }
        match self.runs.last_mut() {
            Some(Run::Text { text, style: s }) if *s == style => text.push_str(t),
            _ => self.runs.push(Run::Text { text: t.to_string(), style }),
        }
    }

    fn push(&mut self, kind: BlockKind) {
        let id = self.doc.ids.block();
        self.doc.blocks.push(Block { id, kind });
    }

    /// End the paragraph; one with nothing but spaces is dropped.
    fn flush(&mut self) {
        let mut runs = std::mem::take(&mut self.runs);
        while let Some(Run::Text { text, .. }) = runs.last_mut() {
            let n = text.trim_end().len();
            text.truncate(n);
            if !text.is_empty() {
                break;
            }
            runs.pop();
        }
        for r in &mut runs {
            if let Run::Text { text, .. } = r {
                *text = text.replace('\u{a0}', " ");
            }
        }
        if runs.is_empty() {
            return;
        }
        let cx = &self.para;
        let para = Paragraph { runs, align: cx.align, list: cx.list.filter(|_| cx.heading.is_none()), ..Paragraph::default() };
        let kind = match cx.heading {
            Some(level) => BlockKind::Heading { level, para },
            None => BlockKind::Paragraph { para },
        };
        self.push(kind);
    }

    fn table(&mut self, n: NodeRef<Node>, cx: &Context) {
        let cells = cells_of(n);
        // A table of one cell is a box around text, not a table.
        if cells.len() < 2 && cells.first().is_none_or(|r| r.len() < 2) {
            for c in n.children() {
                self.node(c, cx);
            }
            return self.flush();
        }
        if let Some((table, _)) = read_table(n, &mut self.doc, &mut inline_look) {
            self.push(BlockKind::Table { table });
        }
    }
}

fn is_named(x: NodeRef<Node>, names: &[&str]) -> bool {
    x.value().as_element().is_some_and(|e| names.contains(&e.name()))
}

/// The cells of each of the table's own rows.
pub(crate) fn cells_of(n: NodeRef<Node>) -> Vec<Vec<NodeRef<Node>>> {
    let own = |x: NodeRef<Node>| x.ancestors().find(|a| is_named(*a, &["table"])).is_some_and(|a| a.id() == n.id());
    n.descendants()
        .filter(|x| is_named(*x, &["tr"]) && own(*x))
        .map(|r| r.children().filter(|c| is_named(*c, &["td", "th"])).collect())
        .collect()
}

/// How a cell looks.
pub(crate) struct CellLook {
    pub align: Option<HAlign>,
    pub fill: Option<Rgb>,
    pub bold: bool,
}

/// Where a cell of the markup ended up in the table.
pub(crate) struct Placed<'a> {
    pub node: NodeRef<'a, Node>,
    pub row: usize,
    pub col: usize,
    pub span: usize,
}

/// A cell's look from its own attributes: all a clipboard gives.
fn inline_look(c: NodeRef<Node>) -> CellLook {
    let Some(e) = c.value().as_element() else { return CellLook { align: None, fill: None, bold: false } };
    let own = css(e);
    let align = own.get("text-align").map(String::as_str).or_else(|| e.attr("align")).and_then(|v| {
        match v.to_ascii_lowercase().as_str() {
            "center" => Some(HAlign::Center),
            "right" => Some(HAlign::Right),
            "left" => Some(HAlign::Left),
            _ => None,
        }
    });
    let fill = own
        .get("background-color")
        .or_else(|| own.get("background"))
        .map(String::as_str)
        .or_else(|| e.attr("bgcolor"))
        .and_then(fill_colour);
    let bold = own.get("font-weight").and_then(|v| bold_of(v)) == Some(true)
        || c.descendants().any(|d| {
            d.value().as_element().is_some_and(|e| {
                matches!(e.name(), "b" | "strong") || css(e).get("font-weight").and_then(|v| bold_of(v)) == Some(true)
            })
        });
    CellLook { align, fill, bold }
}

/// Add an HTML table to `doc` as a presentation table; gives its id and where
/// each cell went.
pub(crate) fn read_table<'a>(
    n: NodeRef<'a, Node>,
    doc: &mut Document,
    look: &mut dyn FnMut(NodeRef<'a, Node>) -> CellLook,
) -> Option<(TableId, Vec<Placed<'a>>)> {
    let cells = cells_of(n);
        struct Raw {
            row: usize,
            col: usize,
            span: usize,
            text: String,
            align: Option<HAlign>,
            fill: Option<Rgb>,
            bold: bool,
            header: bool,
        }
        let mut taken: HashSet<(usize, usize)> = HashSet::new();
        let mut found: Vec<Raw> = vec![];
    let mut placed: Vec<Placed> = vec![];
        for (r, row) in cells.iter().enumerate() {
            let in_head = row.first().and_then(|c| c.parent()?.parent()).is_some_and(|p| is_named(p, &["thead"]));
            let mut col = 0;
            for c in row {
                let Some(e) = c.value().as_element() else { continue };
                while taken.contains(&(r, col)) {
                    col += 1;
                }
                let number = |a: &str| e.attr(a).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 60);
                let (span, down) = (number("colspan"), number("rowspan"));
                for i in 1..down {
                    taken.extend((col..col + span).map(|x| (r + i, x)));
                }
                let mut text = String::new();
                for child in c.children() {
                    all_text(child, &mut text);
                }
                let text = text
                    .split('\u{2028}')
                    .map(|l| collapse(l).replace('\u{a0}', " ").trim().to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
                    .trim()
                    .to_string();
                let CellLook { align, fill, bold } = look(*c);
                placed.push(Placed { node: *c, row: r, col, span });
                found.push(Raw { row: r, col, span, text, align, fill, bold, header: in_head || e.name() == "th" });
                col += span;
            }
        }
        let ncols = found.iter().map(|c| c.col + c.span).max()?;
        let nrows = cells.len();

        // Header rows: marked as such, else a bold first row, else words above numbers.
        let row_is = |r: usize, f: &dyn Fn(&Raw) -> bool| {
            let mut cells = found.iter().filter(|c| c.row == r && !c.text.is_empty()).peekable();
            cells.peek().is_some() && cells.all(f)
        };
        let mut header_rows = (0..nrows).take_while(|r| row_is(*r, &|c| c.header)).count();
        if header_rows == 0 && nrows > 1 {
            let words = row_is(0, &|c| ledger_numfmt::read_shown(&c.text).is_none());
            let numbers = found.iter().any(|c| c.row > 0 && ledger_numfmt::read_shown(&c.text).is_some());
            if row_is(0, &|c| c.bold) || (words && numbers) {
                header_rows = 1;
            }
        }
        header_rows = header_rows.min(nrows);

        let id = doc.ids.table();
        let row_ids: Vec<_> = (0..nrows).map(|_| doc.ids.row()).collect();
        let mut columns: Vec<Column> = (0..ncols).map(|_| Column::new(doc.ids.col())).collect();
        for (i, column) in columns.iter_mut().enumerate() {
            let body: Vec<&Raw> =
                found.iter().filter(|c| c.row >= header_rows && c.col == i && c.span == 1 && !c.text.is_empty()).collect();
            let numbers = !body.is_empty() && body.iter().all(|c| ledger_numfmt::read_shown(&c.text).is_some());
            let first = body.first().and_then(|c| c.align);
            column.align = if first.is_some() && body.iter().all(|c| c.align == first) { first } else { numbers.then_some(HAlign::Right) };
        }
        let mut merges = vec![];
        let mut out = BTreeMap::new();
        for c in &found {
            if c.span > 1 && c.row < header_rows {
                merges.push(Merge { row: row_ids[c.row], col: columns[c.col].id, span: c.span as u32 });
            }
            let mut cell = Cell::new(if c.text.is_empty() { CellInput::Blank } else { CellInput::Text(c.text.clone()) });
            cell.fill = c.fill.filter(|_| c.row >= header_rows);
            if !cell.is_empty() {
                out.insert((row_ids[c.row], columns[c.col].id), cell);
            }
        }
        let total_row = nrows > header_rows + 1 && row_is(nrows - 1, &|c| c.bold);
        let name = (1..).map(|n| format!("Table{n}")).find(|n| doc.table_by_name(n).is_none())?;
        let table = Table {
            id,
            name,
            kind: TableKind::Presentation,
            rows: row_ids,
            columns,
            header_rows: header_rows as u32,
            style: TableStyle { borders: Borders::Grid, total_row, ..TableStyle::default() },
            merges,
            cells: out,
        };
    doc.tables.insert(id, table);
    Some((id, placed))
}
