//! HTML/CSS template import (P12-S5, D8): the page, the named styles, the
//! running header and footer, lists, pictures and two-picture rows of an
//! `.html` file become a new document. `css.rs` reads the style sheets and
//! does the cascade, `style.rs` computes each element's style, `table.rs`
//! reads tables and the placeholders that make a template live (P12-S6).

mod css;
mod style;
mod table;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use base64::Engine;
use ego_tree::NodeRef;
use ledger_model::lists::MAX_LEVEL;

use ledger_model::{
    Alignment, Block, BlockKind, ColumnItem, Document, ImageFormat, ImageSpec, Link, ListItem, ListKind, ListStart,
    Margins, Media, NORMAL, Paper, ParaFormat, ParaStyle, Paragraph, Run, TableId, TextStyle, media_name,
};
use scraper::node::{Element, Node};
use scraper::{ElementRef, Html, Selector};

use crate::FileError;
use crate::docx_import::Imported;
use crate::html_paste::cells_of;
use css::Sheet;
use style::{Computed, length};

/// A style sheet or picture larger than this is not read.
const MAX_FILE: u64 = 20 * 1024 * 1024;

/// A piece of text with its own computed style.
struct Span {
    text: String,
    style: Computed,
    link: Option<u32>,
}

/// A paragraph waiting for the style sheet to be known.
struct Draft {
    name: String,
    heading: Option<u8>,
    list: Option<ListItem>,
    block: Computed,
    spans: Vec<Span>,
}

enum Item {
    Text(Draft),
    Block(BlockKind),
    /// `data-ledger-chart`: made once every table is read.
    Chart(table::ChartMark),
}

/// What an element hands down to what is inside it.
#[derive(Clone)]
struct Context {
    computed: Computed,
    /// The style of the block element that holds the text.
    block: Computed,
    name: String,
    heading: Option<u8>,
    list: Option<ListItem>,
    lists: Vec<ListKind>,
    link: Option<u32>,
    pre: bool,
}

struct Reader {
    sheet: Sheet,
    /// The template's folder; nothing outside it is read.
    folder: PathBuf,
    doc: Document,
    items: Vec<Item>,
    draft: Option<Draft>,
    report: BTreeSet<String>,
    /// Computational tables bound by `data-ledger-table`.
    bound: Vec<TableId>,
    /// Elements taken as the running header and footer.
    running: Vec<ego_tree::NodeId>,
}

pub fn import(path: &Path) -> Result<Imported, FileError> {
    if std::fs::metadata(path)?.len() > MAX_FILE {
        return Err(FileError::Corrupt("the HTML file is too large".into()));
    }
    let html = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
    let parsed = Html::parse_document(&html);
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let folder = folder.canonicalize()?;
    let title = select(&parsed, "title")
        .next()
        .map(|t| collapse(&t.text().collect::<String>()).trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| path.file_stem().map_or_else(|| "Imported".into(), |s| s.to_string_lossy().into_owned()));

    let mut r = Reader {
        sheet: Sheet::default(),
        folder,
        doc: Document::new(title),
        items: vec![],
        draft: None,
        report: BTreeSet::new(),
        bound: vec![],
        running: vec![],
    };
    r.style_sheets(&parsed);
    r.page();

    let root = parsed.root_element();
    let html_style = Computed::default().child("html", &r.sheet.cascade(root));
    let body = select(&parsed, "body").next().ok_or_else(|| FileError::Corrupt("the HTML file has no body".into()))?;
    let body_style = html_style.child("body", &r.sheet.cascade(body));
    let cx = Context {
        computed: body_style.clone(),
        block: body_style.clone(),
        name: NORMAL.into(),
        heading: None,
        list: None,
        lists: vec![],
        link: None,
        pre: false,
    };
    r.running_parts(body, &cx);
    for n in body.children() {
        r.node(n, &cx);
    }
    r.flush();
    if !r.sheet.fonts.is_empty() {
        let names = r.sheet.fonts.join(", ");
        r.report.insert(format!("Fonts are not stored ({names}); the nearest built-in font is used"));
    }
    r.finish(&body_style);
    if r.doc.blocks.is_empty() {
        r.push(BlockKind::Paragraph { para: Paragraph::plain("") });
    }
    Ok(Imported { doc: r.doc, report: r.report.into_iter().collect() })
}

fn select<'a>(html: &'a Html, what: &str) -> impl Iterator<Item = ElementRef<'a>> {
    let selector = Selector::parse(what).expect("a fixed selector");
    html.select(&selector).collect::<Vec<_>>().into_iter()
}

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

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "ul" | "ol" | "blockquote" | "section" | "article"
            | "header" | "footer" | "nav" | "main" | "aside" | "pre" | "figure" | "figcaption" | "dl" | "dt" | "dd"
            | "table" | "caption" | "hr" | "address" | "center" | "form"
    )
}

fn skipped(name: &str) -> bool {
    matches!(name, "head" | "script" | "style" | "title" | "meta" | "link" | "noscript" | "template" | "svg" | "object" | "iframe")
}

/// "lead-text" is the style "Lead text"; the built-in names keep theirs.
fn style_name(class: &str) -> String {
    let words = class.replace(['-', '_'], " ");
    let mut chars = words.trim().chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => NORMAL.into(),
    }
}

/// `{{title}}` and the like become Ledger's own header and footer fields.
fn fields(text: &str) -> String {
    let mut out = text.to_string();
    for (from, to) in [("title", "{title}"), ("date", "{date}"), ("report date", "{date}"), ("page", "{page}"), ("pages", "{pages}")] {
        out = out.replace(&format!("{{{{{from}}}}}"), to).replace(&format!("{{{{ {from} }}}}"), to);
    }
    out
}

fn mm(pt: f32) -> f32 {
    pt * 25.4 / 72.0
}

fn whole(v: f32) -> Option<u16> {
    (v >= 0.5).then(|| v.round() as u16)
}

impl Reader {
    fn push(&mut self, kind: BlockKind) {
        let id = self.doc.ids.block();
        self.doc.blocks.push(Block { id, kind });
    }

    /// A file named by the template, if it is inside the template's folder.
    fn file(&mut self, href: &str) -> Option<Vec<u8>> {
        if href.contains("://") || href.starts_with("//") {
            self.report.insert("Files on the web were not downloaded".into());
            return None;
        }
        let href = href.split(['?', '#']).next().unwrap_or("").replace("%20", " ");
        let path = self.folder.join(href).canonicalize().ok().filter(|p| p.starts_with(&self.folder));
        let bytes = path
            .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE))
            .and_then(|p| std::fs::read(p).ok());
        if bytes.is_none() {
            self.report.insert("A file the template names was not found beside it".into());
        }
        bytes
    }

    fn style_sheets(&mut self, html: &Html) {
        for element in select(html, "style, link") {
            let e = element.value();
            if e.attr("media").is_some_and(|m| !m.contains("print") && !m.contains("all")) {
                continue;
            }
            if e.name() == "style" {
                self.sheet.add(&element.text().collect::<String>());
            } else if e.attr("rel").is_some_and(|r| r.eq_ignore_ascii_case("stylesheet"))
                && let Some(bytes) = e.attr("href").and_then(|h| self.file(h))
            {
                self.sheet.add(&String::from_utf8_lossy(&bytes));
            }
        }
    }

    /// Paper, orientation and margins from `@page`.
    fn page(&mut self) {
        let page = &self.sheet.page;
        let setup = &mut self.doc.page;
        if let Some(size) = page.get("size").map(|s| s.to_ascii_lowercase()) {
            let sides: Vec<f32> = size.split_whitespace().filter_map(|v| length(v, 12.0, 0.0)).map(mm).collect();
            if size.contains("letter") {
                setup.paper = Paper::Letter;
            } else if size.contains("a4") {
                setup.paper = Paper::A4;
            } else if let [w, h] = sides[..] {
                setup.paper = if (w.min(h) - 215.9).abs() < 3.0 { Paper::Letter } else { Paper::A4 };
                setup.landscape = w > h;
                if (w.min(h) - setup.paper.size_mm().0).abs() > 3.0 {
                    self.report.insert("The page size became A4".into());
                }
            }
            if size.contains("landscape") {
                setup.landscape = true;
            }
        }
        let margin = |side: &str, was: f32| {
            page.get(&format!("margin-{side}")).and_then(|v| length(v, 12.0, 0.0)).map_or(was, |pt| mm(pt).clamp(0.0, 80.0))
        };
        let m = setup.margins;
        setup.margins = Margins {
            top_mm: margin("top", m.top_mm),
            right_mm: margin("right", m.right_mm),
            bottom_mm: margin("bottom", m.bottom_mm),
            left_mm: margin("left", m.left_mm),
        };
    }

    /// The page's own `<header>` and `<footer>`: those not inside an article or section.
    fn running_parts(&mut self, body: ElementRef, cx: &Context) {
        let outer = |e: &ElementRef| {
            !e.ancestors().filter_map(|a| a.value().as_element()).any(|a| matches!(a.name(), "article" | "section" | "table"))
        };
        for tag in ["header", "footer"] {
            let selector = Selector::parse(tag).expect("a fixed selector");
            let Some(element) = body.select(&selector).find(outer) else { continue };
            self.running.push(element.id());
            let declared = self.sheet.cascade(element);
            let computed = cx.computed.child(tag, &declared);
            let mut parts = [String::new(), String::new(), String::new()];
            let own_text = element.children().any(|c| c.value().as_text().is_some_and(|t| !t.trim().is_empty()));
            let children: Vec<ElementRef> = element.children().filter_map(ElementRef::wrap).collect();
            let text_of = |e: &ElementRef| fields(collapse(&e.text().collect::<Vec<_>>().join(" ")).trim());
            if !own_text && (2..=3).contains(&children.len()) {
                parts[0] = text_of(&children[0]);
                parts[2] = text_of(&children[children.len() - 1]);
                if children.len() == 3 {
                    parts[1] = text_of(&children[1]);
                }
            } else {
                let align = match children.as_slice() {
                    [only] if !own_text => computed.child(only.value().name(), &self.sheet.cascade(*only)).align,
                    _ => computed.align,
                };
                let at = match align {
                    Alignment::Center => 1,
                    Alignment::Right => 2,
                    _ => 0,
                };
                parts[at] = text_of(&element);
            }
            if element.select(&Selector::parse("img").expect("a fixed selector")).next().is_some() {
                self.report.insert("A picture in the header or footer was left out".into());
            }
            let [left, centre, right] = parts;
            let running = &mut self.doc.page.running;
            if tag == "header" {
                (running.header, running.header_center, running.header_right) = (left, centre, right);
            } else {
                (running.footer, running.footer_center, running.footer_right) = (left, centre, right);
            }
        }
    }

    /// Note what D6 does not allow.
    fn not_allowed(&mut self, css: &HashMap<String, String>) {
        let get = |k: &str| css.get(k).map(String::as_str);
        let mut note = |m: &str| {
            self.report.insert(m.to_string());
        };
        if matches!(get("position"), Some("absolute" | "fixed")) {
            note("Positioned content was placed in the text");
        }
        if matches!(get("float"), Some("left" | "right")) {
            note("Floating content was placed on its own lines");
        }
        if css.get("background-image").is_some_and(|v| v != "none") {
            note("Background pictures and gradients were left out");
        }
        if ["box-shadow", "text-shadow"].iter().any(|k| get(k).is_some_and(|v| v != "none")) {
            note("Shadows were left out");
        }
        if get("transform").is_some_and(|v| v != "none") {
            note("Rotated or scaled content was placed as it is");
        }
    }

    fn node(&mut self, n: NodeRef<Node>, cx: &Context) {
        let e: &Element = match n.value() {
            Node::Text(t) => return self.text(t, cx),
            Node::Element(e) => e,
            _ => return,
        };
        let name = e.name();
        if skipped(name) || self.running.contains(&n.id()) {
            return;
        }
        let Some(element) = ElementRef::wrap(n) else { return };
        let declared = self.sheet.cascade(element);
        let display = declared.get("display").map(|d| d.to_ascii_lowercase()).unwrap_or_default();
        if display == "none" || declared.get("visibility").is_some_and(|v| v == "hidden") {
            return;
        }
        self.not_allowed(&declared);
        let computed = cx.computed.child(name, &declared);
        if let Some(of) = e.attr("data-ledger-chart") {
            self.flush();
            self.items.push(Item::Chart(table::ChartMark::read(of, e)));
            return;
        }
        match name {
            "br" => {
                if let Some(d) = &mut self.draft {
                    d.spans.push(Span { text: "\u{2028}".into(), style: computed, link: None });
                }
                return;
            }
            "img" => return self.picture(e, &declared),
            "table" if cells_of(n).len() > 1 || cells_of(n).first().is_some_and(|r| r.len() > 1) => {
                self.flush();
                return self.table(element, computed, cx);
            }
            _ => {}
        }
        let mut inner = cx.clone();
        inner.computed = computed.clone();
        let block = match display.as_str() {
            "inline" | "inline-block" => false,
            "block" | "flex" | "grid" | "list-item" => true,
            _ => is_block(name),
        };
        match name {
            "h1" => (inner.heading, inner.name) = (Some(1), "Heading 1".into()),
            "h2" => (inner.heading, inner.name) = (Some(2), "Heading 2".into()),
            "h3" | "h4" | "h5" | "h6" => (inner.heading, inner.name) = (Some(3), "Heading 3".into()),
            "p" | "div" => {
                if let Some(class) = e.attr("class").and_then(|c| c.split_whitespace().next()) {
                    inner.name = style_name(class);
                }
            }
            "blockquote" => inner.name = "Quote".into(),
            "figcaption" | "caption" => inner.name = "Caption".into(),
            "ul" => inner.lists.push(ListKind::Bullet),
            "ol" => inner.lists.push(ListKind::Number),
            "li" => {
                let kind = inner.lists.last().copied().unwrap_or(ListKind::Bullet);
                let level = (inner.lists.len().saturating_sub(1) as u8).min(MAX_LEVEL);
                let none = declared.get("list-style-type").is_some_and(|v| v == "none");
                inner.list = (!none).then_some(ListItem { kind, level, start: ListStart::Auto });
            }
            "pre" => inner.pre = true,
            "a" => {
                if let Some(link @ Link::Web(_)) = Link::parse(e.attr("href").unwrap_or("")) {
                    let id = self.doc.links.keys().next_back().map_or(1, |k| k + 1);
                    self.doc.links.insert(id, link);
                    inner.link = Some(id);
                }
            }
            _ => {}
        }
        if block {
            self.flush();
            // Indents add up, and a box's background and border show on what is inside.
            let outer = &cx.block;
            let mut own = computed;
            own.left_pt += if matches!(name, "li" | "ul" | "ol") { 0.0 } else { outer.left_pt };
            own.fill = own.fill.or(outer.fill);
            own.border |= outer.border;
            inner.block = own;
            inner.computed.fill = None;
        }
        if (display == "flex" || display == "grid") && self.row(n, &declared, &inner) {
            return;
        }
        for c in n.children() {
            self.node(c, &inner);
        }
        if block {
            self.flush();
        }
    }

    /// A `flex` or `grid` element. Two pictures side by side become a row block;
    /// anything else is read one after the other.
    fn row(&mut self, n: NodeRef<Node>, declared: &HashMap<String, String>, cx: &Context) -> bool {
        let grid = declared.get("display").is_some_and(|d| d == "grid");
        let columns = declared.get("grid-template-columns").map_or(1, |v| {
            let repeat = v.trim().strip_prefix("repeat(").and_then(|r| r.split(',').next()?.trim().parse().ok());
            repeat.unwrap_or_else(|| css::split_top(v, ' ').len())
        });
        let across = if grid {
            columns > 1
        } else {
            !declared.get("flex-direction").is_some_and(|d| d.starts_with("column"))
        };
        let children: Vec<NodeRef<Node>> = n.children().filter(|c| c.value().is_element()).collect();
        if !across || children.len() < 2 {
            return false;
        }
        let only_picture = |c: NodeRef<'_, Node>| {
            let pictures: Vec<_> = c.descendants().filter(|d| d.value().as_element().is_some_and(|e| e.name() == "img")).collect();
            let words = c.descendants().any(|d| d.value().as_text().is_some_and(|t| !t.trim().is_empty()));
            (pictures.len() == 1 && !words).then(|| pictures[0].value().as_element().cloned()).flatten()
        };
        let pictures: Vec<Element> = children.iter().filter_map(|c| only_picture(*c)).collect();
        if children.len() > 2 || (grid && columns > 2) {
            self.report.insert("More than two columns were placed one after the other".into());
        } else if pictures.len() == 2 {
            let sides: Vec<Option<ColumnItem>> =
                pictures.iter().map(|p| self.image(p, &HashMap::new()).map(ColumnItem::Image)).collect();
            self.flush();
            self.items.push(Item::Block(BlockKind::Columns { left: sides[0].clone(), right: sides[1].clone() }));
            return true;
        } else {
            self.report.insert("Text side by side was placed one after the other".into());
        }
        // Each child is a block of its own.
        for c in children {
            self.flush();
            self.node(c, cx);
        }
        self.flush();
        true
    }

    fn image(&mut self, e: &Element, declared: &HashMap<String, String>) -> Option<ImageSpec> {
        let src = e.attr("src")?;
        let bytes = match src.strip_prefix("data:") {
            Some(data) => {
                let (_, encoded) = data.split_once(";base64,")?;
                let encoded: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
                base64::engine::general_purpose::STANDARD.decode(encoded).ok()?
            }
            None => self.file(src)?,
        };
        let Some(format) = ImageFormat::sniff(&bytes) else {
            self.report.insert("A picture that is not PNG, JPEG or SVG was left out".into());
            return None;
        };
        let media = media_name(&bytes, format);
        self.doc.media.insert(media.clone(), Media::new(bytes));
        let mut image = ImageSpec::new(media);
        let text_pt = self.doc.page.text_width_mm() * 72.0 / 25.4;
        let width = declared
            .get("width")
            .and_then(|w| length(w, 12.0, text_pt))
            .or_else(|| e.attr("width").and_then(|w| w.parse::<f32>().ok()).map(|px| px * 0.75));
        if let Some(width) = width {
            image.width_pct = (width / text_pt * 100.0).round().clamp(5.0, 100.0) as u8;
        }
        image.alt = e.attr("alt").unwrap_or("").to_string();
        Some(image)
    }

    fn picture(&mut self, e: &Element, declared: &HashMap<String, String>) {
        let align = self.draft.as_ref().map(|d| d.block.align);
        let Some(mut image) = self.image(e, declared) else { return };
        image.align = match align {
            Some(Alignment::Left) | None => Alignment::Center,
            Some(a) => a,
        };
        self.flush();
        self.items.push(Item::Block(BlockKind::Image { image }));
    }

    fn text(&mut self, t: &str, cx: &Context) {
        let mut text = if cx.pre { t.replace("\r\n", "\n").replace('\n', "\u{2028}") } else { collapse(t) };
        let ends_open = self.draft.as_ref().and_then(|d| d.spans.last()).map(|s| s.text.ends_with([' ', '\u{2028}']));
        if ends_open.is_none() {
            text = text.trim_start_matches([' ', '\u{2028}']).to_string();
        } else if ends_open == Some(true) && !cx.pre && text.starts_with(' ') {
            text.remove(0);
        }
        if text.is_empty() {
            return;
        }
        if cx.computed.upper {
            text = text.to_uppercase();
        }
        let draft = self.draft.get_or_insert_with(|| Draft {
            name: cx.name.clone(),
            heading: cx.heading,
            list: cx.list,
            block: cx.block.clone(),
            spans: vec![],
        });
        draft.spans.push(Span { text, style: cx.computed.clone(), link: cx.link });
    }

    fn flush(&mut self) {
        let Some(mut draft) = self.draft.take() else { return };
        while let Some(last) = draft.spans.last_mut() {
            let n = last.text.trim_end_matches([' ', '\u{2028}']).len();
            last.text.truncate(n);
            if !last.text.is_empty() {
                break;
            }
            draft.spans.pop();
        }
        if draft.spans.iter().any(|s| !s.text.trim().is_empty()) {
            self.items.push(Item::Text(draft));
        }
    }

    /// Make the named styles from the first paragraph of each, then the blocks.
    fn finish(&mut self, body: &Computed) {
        let mut made: BTreeMap<String, ParaStyle> = BTreeMap::new();
        for item in &self.items {
            let Item::Text(d) = item else { continue };
            if d.list.is_some() {
                continue;
            }
            made.entry(d.name.clone()).or_insert_with(|| para_style(&d.block, d.heading.is_some()));
        }
        made.entry(NORMAL.into()).or_insert_with(|| {
            let p = body.child("p", &HashMap::new());
            para_style(&p, false)
        });
        for (name, look) in &made {
            self.doc.styles.paragraph.insert(name.clone(), *look);
        }
        self.formulas();
        for item in std::mem::take(&mut self.items) {
            let kind = match item {
                Item::Block(kind) => kind,
                Item::Text(d) => self.paragraph(d),
                Item::Chart(mark) => match self.chart(mark) {
                    Some(chart) => BlockKind::Chart { chart },
                    None => continue,
                },
            };
            self.push(kind);
        }
    }

    fn paragraph(&mut self, d: Draft) -> BlockKind {
        let name = if d.list.is_some() { NORMAL.to_string() } else { d.name };
        let look = self.doc.styles.para(&name);
        let mut runs: Vec<Run> = vec![];
        for span in d.spans {
            let s = &span.style;
            let half_pt = (s.size_pt * 2.0).round() as u16;
            let style = TextStyle {
                bold: s.bold && !look.bold,
                italic: s.italic && !look.italic,
                underline: s.underline && span.link.is_none(),
                strike: s.strike,
                script: s.script,
                font: (s.font != look.font).then_some(s.font),
                half_pt: (half_pt != (look.size_pt * 2.0).round() as u16).then_some(half_pt),
                color: (s.color != look.color && span.link.is_none()).then_some(s.color),
                highlight: s.fill.filter(|f| Some(*f) != d.block.fill),
                link: span.link,
                ..TextStyle::default()
            };
            self.fill_in(&span.text.replace('\u{a0}', " "), style, &mut runs);
        }
        let b = &d.block;
        let differs = |v: f32, from: f32| ((v - from).abs() >= 0.75).then(|| v.max(0.0).round() as u16);
        let list = d.list;
        let format = ParaFormat {
            line_pct: b.line.map(|l| (l / 1.2 * 100.0).round() as u16).filter(|p| p.abs_diff(100) > 8),
            before_pt: differs(spacing(b).0, look.space_before_pt).filter(|_| list.is_none()),
            after_pt: differs(spacing(b).1, look.space_after_pt).filter(|_| list.is_none()),
            indent_mm: if list.is_some() { None } else { differs(mm(b.left_pt), look.indent_mm).and_then(|v| whole(f32::from(v))) },
            first_mm: None,
            shading: b.fill,
            border: b.border,
        };
        let para = Paragraph {
            runs,
            align: b.align,
            style: (d.heading.is_none() && name != NORMAL).then_some(name),
            list,
            format,
            ..Paragraph::default()
        };
        match d.heading {
            Some(level) => BlockKind::Heading { level, para },
            None => BlockKind::Paragraph { para },
        }
    }
}

/// Space above and below in Ledger's terms. A browser's line box holds space
/// above and below the letters that Ledger's blocks do not, so it is added to
/// the margins (which collapse in both).
fn spacing(c: &Computed) -> (f32, f32) {
    let leading = (c.line.unwrap_or(1.15) - 0.66).max(0.0) * c.size_pt;
    (c.top_pt.max(0.0) + leading, c.bottom_pt.max(0.0) + leading)
}

fn para_style(c: &Computed, heading: bool) -> ParaStyle {
    ParaStyle {
        font: c.font,
        size_pt: (c.size_pt * 2.0).round() / 2.0,
        color: c.color,
        bold: c.bold,
        italic: c.italic,
        space_before_pt: spacing(c).0,
        space_after_pt: spacing(c).1,
        indent_mm: mm(c.left_pt).max(0.0),
        first_line_mm: mm(c.first_pt).max(0.0),
        keep_with_next: heading,
        align: None,
    }
}
