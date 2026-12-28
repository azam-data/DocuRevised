//! Sections: page size and margins, running header and footer, watermark.

use std::collections::HashMap;
use std::io::{Read, Seek};

use ledger_model::{Document, HeaderFooter, Margins, PageNumbers, PageSetup, Paper};

use super::styles::TWIPS_PER_MM;
use super::xml::*;
use super::{Package, Rel, Report};

/// One Word section as Ledger has it.
pub struct Section {
    pub setup: PageSetup,
    pub restart_at: Option<u32>,
    /// Starts on the same page as the one before.
    pub continuous: bool,
}

#[derive(Default)]
pub struct Sections {
    /// What a section without its own header or footer goes on with.
    last: HeaderFooter,
    watermark: String,
}

impl Sections {
    pub fn read<R: Read + Seek>(
        &mut self,
        sect: Option<N>,
        pkg: &mut Package<R>,
        rels: &HashMap<String, Rel>,
        doc: &mut Document,
        report: &mut Report,
    ) -> Section {
        let mut setup = PageSetup::default();
        let mut restart_at = None;
        let mut continuous = false;
        if let Some(s) = sect {
            if let Some(size) = child(s, "pgSz") {
                let (w, h) = (num(size, "w").unwrap_or(11906.0), num(size, "h").unwrap_or(16838.0));
                setup.landscape = w > h;
                let short = w.min(h) / TWIPS_PER_MM;
                setup.paper = if (short - 215.9).abs() < (short - 210.0).abs() { Paper::Letter } else { Paper::A4 };
                if (short - setup.paper.size_mm().0 as f64).abs() > 3.0 {
                    report.add("A page size other than A4 or Letter was changed to the nearest of the two");
                }
            }
            if let Some(m) = child(s, "pgMar") {
                let mm = |k: &str, d: f32| num(m, k).map_or(d, |v| (v.abs() / TWIPS_PER_MM * 10.0).round() as f32 / 10.0);
                let d = setup.margins;
                let margins = Margins {
                    top_mm: mm("top", d.top_mm),
                    right_mm: mm("right", d.right_mm),
                    bottom_mm: mm("bottom", d.bottom_mm),
                    left_mm: mm("left", d.left_mm),
                };
                let tried = PageSetup { margins, ..setup.clone() };
                if tried.is_valid() {
                    setup = tried;
                } else {
                    report.add("Page margins that leave no room for text were replaced by 20 mm");
                }
            }
            if child(s, "cols").and_then(|c| num(c, "num")).is_some_and(|n| n > 1.0) {
                report.add("Text in columns was put in one column");
            }
            continuous = child_val(s, "type") == Some("continuous");
            let numbering = child(s, "pgNumType");
            restart_at = numbering.and_then(|n| num(n, "start")).map(|v| v as u32);
            match numbering.and_then(|n| attr(n, "fmt")) {
                Some("lowerRoman") => self.last.numbers = PageNumbers::LowerRoman,
                Some("upperRoman") => self.last.numbers = PageNumbers::UpperRoman,
                Some(_) => self.last.numbers = PageNumbers::Arabic,
                None => {}
            }
            self.last.first_page_different = on(s, "titlePg").unwrap_or(false);
            for (kind, is_header) in [("headerReference", true), ("footerReference", false)] {
                for r in children(s, kind) {
                    let Some(rel) = attr(r, "id").and_then(|id| rels.get(id)).cloned() else { continue };
                    match attr(r, "type") {
                        Some("default") | None => self.part(pkg, &rel, is_header, doc, report),
                        Some("first") if self.last.first_page_different => {
                            if pkg.text(&format!("word/{}", rel.target)).is_some_and(|t| t.contains("<w:t")) {
                                report.add("The first page's own header or footer was left out");
                            }
                        }
                        Some("even") => report.add("Separate headers and footers for even pages were left out"),
                        _ => {}
                    }
                }
            }
        }
        setup.running = self.last.clone();
        setup.watermark = self.watermark.clone();
        Section { setup, restart_at, continuous }
    }

    /// Read one header or footer part into the running text.
    fn part<R: Read + Seek>(&mut self, pkg: &mut Package<R>, rel: &Rel, is_header: bool, doc: &mut Document, report: &mut Report) {
        let Some(text) = pkg.text(&format!("word/{}", rel.target)) else { return };
        let Ok(x) = roxmltree::Document::parse(&text) else { return };
        let root = x.root_element();
        if let Some(mark) = all(root, "textpath").find_map(|t| attr(t, "string")) {
            self.watermark = mark.to_string();
        }
        let mut parts = [String::new(), String::new(), String::new()];
        for p in all(root, "p") {
            let jc = path(p, &["pPr", "jc"]).and_then(val);
            let mut at = match jc {
                Some("center") => 1,
                Some("right" | "end") => 2,
                _ => 0,
            };
            let mut line = [String::new(), String::new(), String::new()];
            running_text(p, &mut line, &mut at);
            for (to, from) in parts.iter_mut().zip(line) {
                let from = from.trim();
                if !from.is_empty() {
                    if !to.is_empty() {
                        to.push(' ');
                    }
                    to.push_str(from);
                }
            }
        }
        if let Some(id) = all(root, "blip").find_map(|b| attr(b, "embed")) {
            let rels = pkg.rels(&rel.target);
            match rels.get(id).and_then(|r| pkg.picture(r, doc)) {
                Some(name) if is_header => self.last.logo = Some(name),
                _ => report.add("A picture in a header or footer was left out"),
            }
        }
        let [left, centre, right] = parts;
        let r = &mut self.last;
        if is_header {
            (r.header, r.header_center, r.header_right) = (left, centre, right);
        } else {
            (r.footer, r.footer_center, r.footer_right) = (left, centre, right);
        }
    }
}

/// A header paragraph's text: tabs move on to the centre and right parts, and
/// page and date fields become Ledger's `{page}`, `{pages}` and `{date}`.
fn running_text(p: N, out: &mut [String; 3], at: &mut usize) {
    // Depth of complex fields whose shown result is replaced.
    let mut replaced = 0usize;
    let mut instr = String::new();
    for n in p.descendants().filter(N::is_element) {
        match n.tag_name().name() {
            // The shown result of a simple field that has a token.
            "t" if n.ancestors().any(|a| is(a, "fldSimple") && field_token(attr(a, "instr").unwrap_or("")).is_some()) => {}
            "t" if replaced == 0 => out[*at].push_str(n.text().unwrap_or("")),
            "tab" if n.parent().is_some_and(|x| is(x, "r")) => *at = (*at + 1).min(2),
            "ptab" => *at = if attr(n, "alignment") == Some("right") { 2 } else { 1 },
            "instrText" => instr.push_str(n.text().unwrap_or("")),
            "fldSimple" => out[*at].push_str(field_token(attr(n, "instr").unwrap_or("")).unwrap_or("")),
            "fldChar" => match attr(n, "fldCharType") {
                Some("separate") => {
                    if let Some(token) = field_token(&instr) {
                        out[*at].push_str(token);
                        replaced = 1;
                    }
                    instr.clear();
                }
                Some("end") => {
                    if let Some(token) = field_token(&instr) {
                        out[*at].push_str(token);
                    }
                    instr.clear();
                    replaced = 0;
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn field_token(instr: &str) -> Option<&'static str> {
    match instr.split_whitespace().next()?.to_ascii_uppercase().as_str() {
        "PAGE" => Some("{page}"),
        "NUMPAGES" | "SECTIONPAGES" => Some("{pages}"),
        "DATE" | "SAVEDATE" | "PRINTDATE" => Some("{date}"),
        "TITLE" => Some("{title}"),
        _ => None,
    }
}
