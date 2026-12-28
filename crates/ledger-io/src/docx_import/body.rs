//! The body of the document: paragraphs, runs, fields, links, notes and
//! pictures, in order.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

use ledger_model::{
    Alignment, Block, BlockId, BlockKind, CaptionKind, ChartId, CharStyleName, ContentsKind, Document, ImageSpec, Link, ListItem,
    ListKind, ListStart, NORMAL, ParaFormat, Paragraph, Rgb, Run, Script, TextStyle,
};

use super::chart::read_chart;
use super::page::{Section, Sections};
use super::styles::{Numbering, ParaProps, Resolved, RunProps, Styles, Theme, alignment, ledger_name, style_sheet};
use super::table::read_table;
use super::xml::*;
use super::{Imported, Package, Rel, Report};

const EMU_PER_MM: f64 = 36_000.0;

/// A complex field that is open.
struct Field {
    instr: String,
    /// Past `separate`: what follows is the shown result.
    result: bool,
}

/// The paragraph being read.
#[derive(Default)]
struct Draft {
    runs: Vec<Run>,
    /// Pictures, in order, after the text.
    pictures: Vec<ImageSpec>,
    charts: Vec<ChartId>,
    /// Text box paragraphs, placed after this one.
    boxes: Vec<String>,
    caption: Option<CaptionKind>,
    bookmarks: Vec<String>,
}

struct Reader<'p, R: Read + Seek> {
    pkg: &'p mut Package<R>,
    rels: HashMap<String, Rel>,
    styles: Styles,
    numbering: Numbering,
    theme: Theme,
    footnotes: HashMap<String, String>,
    endnotes: HashMap<String, String>,
    doc: Document,
    report: Report,
    fields: Vec<Field>,
    /// Ledger style name to the Word style it first came from.
    used: HashMap<String, Option<String>>,
    seen_lists: HashSet<u32>,
    last_list: Option<u32>,
    bookmarks: HashMap<String, BlockId>,
    /// Links to a bookmark: the link's number and the bookmark's name.
    anchors: Vec<(u32, String)>,
    sections: Sections,
    /// Finished sections with the number of blocks before their end.
    ends: Vec<(usize, Section)>,
}

fn notes<R: Read + Seek>(pkg: &mut Package<R>, part: &str, tag: &str) -> HashMap<String, String> {
    let Some(text) = pkg.text(part) else { return HashMap::new() };
    let Ok(x) = roxmltree::Document::parse(&text) else { return HashMap::new() };
    children(x.root_element(), tag)
        .filter(|n| attr(*n, "type").is_none_or(|t| t == "normal"))
        .filter_map(|n| {
            let words: Vec<String> =
                children(n, "p").map(|p| all(p, "t").filter_map(|t| t.text()).collect::<String>().trim().to_string()).collect();
            Some((attr(n, "id")?.to_string(), words.join(" ").trim().to_string()))
        })
        .collect()
}

fn parse(t: &Option<String>) -> Option<roxmltree::Document<'_>> {
    roxmltree::Document::parse(t.as_deref()?).ok()
}

pub(super) fn read_body<R: Read + Seek>(pkg: &mut Package<R>, root: N, doc: Document) -> Result<Imported, crate::FileError> {
    let theme_text = pkg.text("word/theme/theme1.xml");
    let theme = parse(&theme_text).map(|x| Theme::read(x.root_element())).unwrap_or_default();
    let styles_text = pkg.text("word/styles.xml");
    let styles = parse(&styles_text).map(|x| Styles::read(x.root_element(), &theme)).unwrap_or_default();
    let numbering_text = pkg.text("word/numbering.xml");
    let numbering = parse(&numbering_text).map(|x| Numbering::read(x.root_element())).unwrap_or_default();
    let footnotes = notes(pkg, "word/footnotes.xml", "footnote");
    let endnotes = notes(pkg, "word/endnotes.xml", "endnote");
    let rels = pkg.rels("document.xml");
    let mut r = Reader {
        pkg,
        rels,
        styles,
        numbering,
        theme,
        footnotes,
        endnotes,
        doc,
        report: Report::default(),
        fields: vec![],
        used: HashMap::from([(NORMAL.to_string(), None)]),
        seen_lists: HashSet::new(),
        last_list: None,
        bookmarks: HashMap::new(),
        anchors: vec![],
        sections: Sections::default(),
        ends: vec![],
    };
    if all(root, "commentReference").next().is_some() {
        r.report.add("Comments were left out");
    }
    if all(root, "ins").next().is_some() || all(root, "del").next().is_some() {
        r.report.add("Tracked changes were taken as accepted");
    }
    let body = child(root, "body").ok_or_else(|| crate::FileError::Corrupt("the Word document has no body".into()))?;
    r.blocks(body);
    let last = r.section(child(body, "sectPr"));
    Ok(r.finish(last))
}

impl<R: Read + Seek> Reader<'_, R> {
    fn blocks(&mut self, parent: N) {
        for n in parent.children().filter(N::is_element) {
            match n.tag_name().name() {
                "p" => self.paragraph(n),
                "tbl" => {
                    if let Some(table) = read_table(n, &mut self.doc, &mut self.report) {
                        self.push(BlockKind::Table { table });
                        self.last_list = None;
                    }
                }
                "sdt" => {
                    if let Some(c) = child(n, "sdtContent") {
                        self.blocks(c);
                    }
                }
                "customXml" | "ins" | "moveTo" => self.blocks(n),
                "altChunk" => self.report.add("Embedded content from another file was left out"),
                _ => {}
            }
        }
    }

    fn push(&mut self, kind: BlockKind) -> BlockId {
        let id = self.doc.ids.block();
        self.doc.blocks.push(Block { id, kind });
        id
    }

    fn in_toc(&self) -> bool {
        self.fields.iter().any(|f| f.instr.trim_start().to_ascii_uppercase().starts_with("TOC"))
    }

    fn section(&mut self, sect: Option<N>) -> Section {
        self.sections.read(sect, self.pkg, &self.rels, &mut self.doc, &mut self.report)
    }

    fn paragraph(&mut self, p: N) {
        let ppr = child(p, "pPr");
        let style_id = ppr.and_then(|x| child_val(x, "pStyle")).map(String::from);
        let style = self.styles.paragraph(style_id.as_deref());
        let direct = ppr.map(ParaProps::read).unwrap_or_default();
        let merged = style.para.with(&direct);
        if on_page_break_before(ppr) && !self.doc.blocks.is_empty() {
            self.push(BlockKind::PageBreak);
        }

        let was_in_toc = self.in_toc();
        let mut draft = Draft::default();
        self.inline(p, &style, None, &mut draft);
        // A table of contents is made again by Ledger; its old lines are left.
        if !was_in_toc && !self.in_toc() {
            self.emit(draft, &style, style_id, &direct, &merged, ppr);
        }

        if let Some(sect) = ppr.and_then(|x| child(x, "sectPr")) {
            let s = self.section(Some(sect));
            self.ends.push((self.doc.blocks.len(), s));
        }
    }

    fn emit(&mut self, draft: Draft, style: &Resolved, style_id: Option<String>, direct: &ParaProps, merged: &ParaProps, ppr: Option<N>) {
        let Draft { mut runs, pictures, charts, boxes, caption, bookmarks } = draft;
        let mut name = ledger_name(&style.name);
        let lower = style.name.to_lowercase();
        let level = lower
            .strip_prefix("heading ")
            .and_then(|n| n.parse::<u8>().ok())
            .or_else(|| merged.outline.map(|l| l + 1));
        if level.is_some_and(|l| l > 3) {
            self.report.add("Headings below level 3 became level 3");
        }
        let level = level.map(|l| l.clamp(1, 3));
        if let Some(l) = level {
            name = format!("Heading {l}");
        }
        if caption.is_some() {
            strip_caption_label(&mut runs);
            name = "Caption".into();
        }
        self.used.entry(name.clone()).or_insert_with(|| style_id.clone());

        let empty = runs.iter().all(|r| matches!(r, Run::Text { text, .. } if text.trim().is_empty()));
        // A paragraph that only holds pictures or text boxes adds no empty line.
        let only_objects = empty && (!pictures.is_empty() || !charts.is_empty() || !boxes.is_empty());
        let mut first_block = None;
        if !only_objects {
            let list = merged.num.filter(|_| level.is_none()).and_then(|(num, ilvl)| self.list_item(num, ilvl));
            if list.is_none() && !empty {
                self.last_list = None;
            }
            let shading = ppr.and_then(|x| child(x, "shd")).and_then(|s| attr(s, "fill")).and_then(Rgb::parse);
            let mm = |v: Option<f64>| v.filter(|v| *v > 0.0).map(|v| v.round() as u16);
            let format = ParaFormat {
                line_pct: merged.line_pct.filter(|p| (p.abs_diff(100)) > 8),
                before_pt: direct.before_pt.map(|v| v.round() as u16),
                after_pt: direct.after_pt.map(|v| v.round() as u16),
                indent_mm: if list.is_some() { None } else { mm(direct.left_mm) },
                first_mm: if list.is_some() { None } else { mm(direct.first_mm) },
                shading,
                border: ppr.and_then(|x| child(x, "pBdr")).is_some(),
            };
            let para = Paragraph {
                runs,
                align: merged.align.unwrap_or(Alignment::Left),
                style: (level.is_none() && name != NORMAL).then(|| name.clone()),
                list,
                caption,
                placeholder: None,
                format,
            };
            let kind = match level {
                Some(level) => BlockKind::Heading { level, para },
                None => BlockKind::Paragraph { para },
            };
            first_block = Some(self.push(kind));
        }
        for text in boxes {
            let id = self.push(BlockKind::Paragraph { para: Paragraph::plain(text) });
            first_block.get_or_insert(id);
        }
        for image in pictures {
            let id = self.push(BlockKind::Image { image });
            first_block.get_or_insert(id);
        }
        for chart in charts {
            let id = self.push(BlockKind::Chart { chart });
            first_block.get_or_insert(id);
        }
        if let Some(id) = first_block {
            for b in bookmarks {
                self.bookmarks.insert(b, id);
            }
        }
    }

    fn list_item(&mut self, num: u32, level: u8) -> Option<ListItem> {
        let kind = self.numbering.kind(num, level)?;
        let new = self.seen_lists.insert(num);
        let start = match kind {
            ListKind::Number if new && self.seen_lists.len() > 1 && level == 0 => ListStart::Restart,
            ListKind::Number if !new && self.last_list != Some(num) => ListStart::Continue,
            _ => ListStart::Auto,
        };
        self.last_list = Some(num);
        Some(ListItem { kind, level: level.min(ledger_model::lists::MAX_LEVEL), start })
    }

    /// The runs and other inline content under `n`.
    fn inline(&mut self, n: N, style: &Resolved, link: Option<u32>, draft: &mut Draft) {
        for c in n.children().filter(N::is_element) {
            match c.tag_name().name() {
                "r" => self.run(c, style, link, draft),
                "hyperlink" => {
                    let link = self.hyperlink(c).or(link);
                    self.inline(c, style, link, draft);
                }
                "fldSimple" => {
                    let instr = attr(c, "instr").unwrap_or("").to_string();
                    self.field_starts(&instr, draft);
                    self.inline(c, style, link, draft);
                }
                "bookmarkStart" => draft.bookmarks.extend(attr(c, "name").map(String::from)),
                "ins" | "moveTo" | "smartTag" | "customXml" => self.inline(c, style, link, draft),
                "sdt" => {
                    if let Some(x) = child(c, "sdtContent") {
                        self.inline(x, style, link, draft);
                    }
                }
                "oMath" | "oMathPara" => {
                    self.report.add("An equation became plain text");
                    let words: String = all(c, "t").filter_map(|t| t.text()).collect();
                    push_text(&mut draft.runs, &words, TextStyle { italic: true, ..TextStyle::default() });
                }
                _ => {}
            }
        }
    }

    fn hyperlink(&mut self, h: N) -> Option<u32> {
        let id = ledger_model::links::next_id(&self.doc);
        if let Some(rel) = attr(h, "id").and_then(|i| self.rels.get(i)).filter(|r| r.external) {
            self.doc.links.insert(id, Link::parse(&rel.target)?);
            return Some(id);
        }
        // A place in the document: filled in once its block is known.
        let anchor = attr(h, "anchor")?;
        self.doc.links.insert(id, Link::Heading(BlockId(0)));
        self.anchors.push((id, anchor.to_string()));
        Some(id)
    }

    fn field_starts(&mut self, instr: &str, draft: &mut Draft) {
        let mut words = instr.split_whitespace();
        match words.next().unwrap_or("").to_ascii_uppercase().as_str() {
            "TOC" => {
                let kind = if instr.contains("\"Table") {
                    ContentsKind::Tables
                } else if instr.contains("\"Figure") {
                    ContentsKind::Figures
                } else {
                    ContentsKind::Headings
                };
                self.push(BlockKind::Contents { contents: kind });
            }
            "SEQ" => match words.next().unwrap_or("").to_ascii_lowercase().as_str() {
                "table" => draft.caption = Some(CaptionKind::Table),
                "figure" => draft.caption = Some(CaptionKind::Figure),
                _ => {}
            },
            _ => {}
        }
    }

    fn run(&mut self, r: N, style: &Resolved, link: Option<u32>, draft: &mut Draft) {
        let rpr = child(r, "rPr");
        let look = self.text_style(rpr, style, link);
        for c in r.children().filter(N::is_element) {
            let shown = self.fields.iter().all(|f| f.result);
            match c.tag_name().name() {
                "fldChar" => match attr(c, "fldCharType") {
                    Some("begin") => self.fields.push(Field { instr: String::new(), result: false }),
                    Some("separate") => {
                        if let Some(f) = self.fields.last_mut() {
                            f.result = true;
                            let instr = f.instr.clone();
                            self.field_starts(&instr, draft);
                        }
                    }
                    Some("end") => {
                        self.fields.pop();
                    }
                    _ => {}
                },
                "instrText" => {
                    if let Some(f) = self.fields.last_mut() {
                        f.instr.push_str(c.text().unwrap_or(""));
                    }
                }
                _ if !shown => {}
                "t" => push_text(&mut draft.runs, c.text().unwrap_or(""), look),
                "tab" => push_text(&mut draft.runs, "\t", look),
                "noBreakHyphen" => push_text(&mut draft.runs, "\u{2011}", look),
                "cr" => push_text(&mut draft.runs, "\u{2028}", look),
                "br" if attr(c, "type") == Some("page") => self.split_at_page_break(style, draft),
                "br" => push_text(&mut draft.runs, "\u{2028}", look),
                "sym" => self.report.add("A symbol from a symbol font was left out"),
                "footnoteReference" | "endnoteReference" => {
                    let end = c.tag_name().name() == "endnoteReference";
                    let map = if end { &self.endnotes } else { &self.footnotes };
                    if let Some(text) = attr(c, "id").and_then(|i| map.get(i)) {
                        draft.runs.push(Run::Note { text: text.clone() });
                        if end {
                            self.report.add("Endnotes became footnotes");
                        }
                    }
                }
                "drawing" | "pict" | "object" => self.object(c, draft),
                "AlternateContent" => {
                    if let Some(x) = child(c, "Choice").or_else(|| child(c, "Fallback")) {
                        self.object(x, draft);
                    }
                }
                _ => {}
            }
        }
    }

    /// A page break inside a paragraph: what came before it goes first.
    fn split_at_page_break(&mut self, style: &Resolved, draft: &mut Draft) {
        if !draft.runs.is_empty() {
            let name = ledger_name(&style.name);
            let para = Paragraph {
                runs: std::mem::take(&mut draft.runs),
                style: (name != NORMAL && !name.starts_with("Heading")).then_some(name),
                align: style.para.align.unwrap_or(Alignment::Left),
                ..Paragraph::default()
            };
            self.push(BlockKind::Paragraph { para });
        }
        self.push(BlockKind::PageBreak);
    }

    /// A drawing: a picture, a text box, a chart or something Ledger cannot hold.
    fn object(&mut self, o: N, draft: &mut Draft) {
        let boxes: Vec<N> = all(o, "txbxContent").collect();
        for b in &boxes {
            self.report.add("A text box became ordinary paragraphs");
            for p in all(*b, "p") {
                let text: String = all(p, "t").filter_map(|t| t.text()).collect();
                if !text.trim().is_empty() {
                    draft.boxes.push(text);
                }
            }
        }
        if let Some(c) = all(o, "chart").next() {
            self.chart(c, o, draft);
            return;
        }
        let embed = all(o, "blip")
            .find_map(|b| attr(b, "embed"))
            .or_else(|| all(o, "imagedata").find_map(|i| attr(i, "id")));
        let Some(rel) = embed.and_then(|id| self.rels.get(id)).cloned() else {
            if boxes.is_empty() {
                self.report.add("A shape or diagram was left out");
            }
            return;
        };
        let Some(media) = self.pkg.picture(&rel, &mut self.doc) else {
            self.report.add("A picture that is not PNG, JPEG or SVG was left out");
            return;
        };
        let mut image = ImageSpec::new(media);
        if let Some(width) = all(o, "extent").find_map(|e| num(e, "cx")) {
            let text_mm = f64::from(self.doc.page.text_width_mm());
            image.width_pct = (width / EMU_PER_MM / text_mm * 100.0).round().clamp(5.0, 100.0) as u8;
        }
        if let Some(d) = all(o, "docPr").next() {
            image.alt = attr(d, "descr").unwrap_or("").to_string();
        }
        if let Some(anchor) = all(o, "anchor").next() {
            self.report.add("A floating picture was placed on its own line");
            image.align = child(anchor, "positionH")
                .and_then(|h| child(h, "align"))
                .and_then(|a| a.text())
                .and_then(alignment)
                .unwrap_or(Alignment::Center);
        }
        draft.pictures.push(image);
    }

    fn chart(&mut self, c: N, drawing: N, draft: &mut Draft) {
        let xml = attr(c, "id").and_then(|id| self.rels.get(id)).cloned().and_then(|rel| self.pkg.part(&rel));
        let Some(id) = xml.and_then(|x| read_chart(&x, &mut self.doc, &mut self.report)) else {
            self.report.add("A chart without saved numbers was left out");
            return;
        };
        let text_mm = f64::from(self.doc.page.text_width_mm());
        let width = all(drawing, "extent").find_map(|e| num(e, "cx"));
        if let (Some(width), Some(spec)) = (width, self.doc.charts.get_mut(&id)) {
            let pct = (width / EMU_PER_MM / text_mm * 100.0).round();
            spec.width_pct = pct.clamp(f64::from(ledger_model::ChartSpec::MIN_WIDTH_PCT), 100.0) as u8;
        }
        draft.charts.push(id);
    }

    /// The formatting a run has on top of its paragraph style.
    fn text_style(&mut self, rpr: Option<N>, style: &Resolved, link: Option<u32>) -> TextStyle {
        let mut out = TextStyle { link, ..TextStyle::default() };
        let Some(rpr) = rpr else { return out };
        let mut props = RunProps::read(rpr, &self.theme);
        if let Some(id) = child_val(rpr, "rStyle") {
            let (name, look) = self.styles.character(id);
            match name.to_lowercase().as_str() {
                "strong" => out.char_style = Some(CharStyleName::Strong),
                "emphasis" => out.char_style = Some(CharStyleName::Emphasis),
                "hyperlink" | "footnote reference" => {}
                _ => props = look.with(&props),
            }
        }
        let base = &style.run;
        out.bold = props.bold.unwrap_or(false) && !base.bold.unwrap_or(false);
        out.italic = props.italic.unwrap_or(false) && !base.italic.unwrap_or(false);
        out.underline = props.underline.unwrap_or(false);
        out.strike = props.strike.unwrap_or(false);
        out.font = props.font.filter(|f| Some(*f) != base.font);
        out.half_pt = props.half_pt.filter(|s| Some(*s) != base.half_pt);
        out.color = props.color.filter(|c| *c != base.color.unwrap_or(Rgb::BLACK));
        out.highlight = child_val(rpr, "highlight")
            .and_then(highlight)
            .or_else(|| child(rpr, "shd").and_then(|s| attr(s, "fill")).and_then(Rgb::parse));
        out.script = match child_val(rpr, "vertAlign") {
            Some("superscript") => Some(Script::Super),
            Some("subscript") => Some(Script::Sub),
            _ => None,
        };
        out
    }

    /// Put in the section breaks, the styles and the links within the document.
    fn finish(mut self, last: Section) -> Imported {
        let mut sections: Vec<Section> = vec![];
        let mut boundaries = vec![];
        for (at, s) in self.ends.drain(..) {
            boundaries.push(at);
            sections.push(s);
        }
        sections.push(last);
        self.doc.page = sections[0].setup.clone();
        let mut shift = 0;
        let mut setup = sections[0].setup.clone();
        for (at, s) in boundaries.into_iter().zip(sections.into_iter().skip(1)) {
            // A continuous break that changes nothing needs no new page.
            if s.continuous {
                if s.setup != setup {
                    self.report.add("A section break in the middle of a page was left out");
                }
                continue;
            }
            setup = s.setup.clone();
            let id = self.doc.ids.block();
            let kind = BlockKind::SectionBreak { page: Box::new(s.setup), restart_at: s.restart_at };
            self.doc.blocks.insert(at + shift, Block { id, kind });
            shift += 1;
        }
        self.doc.styles = style_sheet(&self.styles, &self.used);
        for (id, anchor) in std::mem::take(&mut self.anchors) {
            match self.bookmarks.get(&anchor) {
                Some(block) => {
                    self.doc.links.insert(id, Link::Heading(*block));
                }
                None => {
                    self.doc.links.remove(&id);
                    unlink(&mut self.doc, id);
                }
            }
        }
        if self.doc.blocks.is_empty() {
            self.push(BlockKind::Paragraph { para: Paragraph::plain("") });
        }
        Imported { doc: self.doc, report: self.report.lines() }
    }
}

fn unlink(doc: &mut Document, id: u32) {
    for b in &mut doc.blocks {
        if let BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } = &mut b.kind {
            for r in &mut para.runs {
                if let Run::Text { style, .. } = r
                    && style.link == Some(id)
                {
                    style.link = None;
                }
            }
        }
    }
}

fn on_page_break_before(ppr: Option<N>) -> bool {
    ppr.and_then(|p| on(p, "pageBreakBefore")).unwrap_or(false)
}

/// Add text to the last run when it looks the same.
fn push_text(runs: &mut Vec<Run>, text: &str, style: TextStyle) {
    if text.is_empty() {
        return;
    }
    match runs.last_mut() {
        Some(Run::Text { text: t, style: s }) if *s == style => t.push_str(text),
        _ => runs.push(Run::Text { text: text.to_string(), style }),
    }
}

/// Take "Table 3: " off the front of a caption; Ledger writes it itself.
fn strip_caption_label(runs: &mut Vec<Run>) {
    let all: String = runs.iter().filter_map(|r| if let Run::Text { text, .. } = r { Some(text.as_str()) } else { None }).collect();
    let rest = all
        .trim_start_matches(|c: char| c.is_alphabetic())
        .trim_start()
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-')
        .trim_start_matches([':', '.', '-', '–', '—'])
        .trim_start();
    let mut cut = all.chars().count() - rest.chars().count();
    for r in runs.iter_mut() {
        let Run::Text { text, .. } = r else { continue };
        let n = text.chars().count().min(cut);
        *text = text.chars().skip(n).collect();
        cut -= n;
        if cut == 0 {
            break;
        }
    }
    runs.retain(|r| !matches!(r, Run::Text { text, .. } if text.is_empty()));
}

fn highlight(name: &str) -> Option<Rgb> {
    let (r, g, b) = match name {
        "yellow" => (255, 255, 0),
        "green" => (0, 255, 0),
        "cyan" => (0, 255, 255),
        "magenta" => (255, 0, 255),
        "blue" => (0, 0, 255),
        "red" => (255, 0, 0),
        "lightGray" => (211, 211, 211),
        "darkGray" => (169, 169, 169),
        "darkYellow" => (128, 128, 0),
        "darkGreen" => (0, 128, 0),
        "darkRed" => (128, 0, 0),
        "darkBlue" => (0, 0, 128),
        _ => return None,
    };
    Some(Rgb(r, g, b))
}

