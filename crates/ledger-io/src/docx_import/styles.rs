//! `styles.xml` and `numbering.xml`: what each Word style looks like, which
//! Ledger style it becomes, and whether a list is bulleted or numbered.

use std::collections::HashMap;

use ledger_model::{Alignment, FontFamily, ListKind, NORMAL, ParaStyle, Rgb, StyleSheet, heading_level};

use super::xml::*;

pub const TWIPS_PER_MM: f64 = 56.692_9;

/// Character properties; `None` is not said.
#[derive(Debug, Clone, Default)]
pub struct RunProps {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub font: Option<FontFamily>,
    pub half_pt: Option<u16>,
    pub color: Option<Rgb>,
}

impl RunProps {
    pub fn read(rpr: N, theme: &Theme) -> Self {
        let font = child(rpr, "rFonts").and_then(|f| {
            attr(f, "ascii")
                .map(String::from)
                .or_else(|| attr(f, "asciiTheme").map(|t| theme.font(t)))
                .map(|name| family(&name))
        });
        RunProps {
            bold: on(rpr, "b"),
            italic: on(rpr, "i"),
            underline: on(rpr, "u"),
            strike: on(rpr, "strike"),
            font,
            half_pt: child_val(rpr, "sz").and_then(|v| v.parse().ok()),
            color: child_val(rpr, "color").and_then(Rgb::parse),
        }
    }

    /// `self` with what `over` says on top.
    pub fn with(&self, over: &RunProps) -> RunProps {
        RunProps {
            bold: over.bold.or(self.bold),
            italic: over.italic.or(self.italic),
            underline: over.underline.or(self.underline),
            strike: over.strike.or(self.strike),
            font: over.font.or(self.font),
            half_pt: over.half_pt.or(self.half_pt),
            color: over.color.or(self.color),
        }
    }
}

/// Serif for the usual serif faces; Ledger bundles one serif and one sans.
pub fn family(name: &str) -> FontFamily {
    const SERIF: [&str; 10] =
        ["times", "cambria", "georgia", "garamond", "book antiqua", "palatino", "libertinus", "constantia", "bookman", "century"];
    let n = name.to_lowercase();
    if SERIF.iter().any(|s| n.starts_with(s)) && !n.starts_with("century gothic") { FontFamily::Serif } else { FontFamily::Sans }
}

#[derive(Debug, Default)]
pub struct Theme {
    major: String,
    minor: String,
}

impl Theme {
    pub fn read(root: N) -> Self {
        let of = |name: &str| {
            all(root, name).next().and_then(|f| child(f, "latin")).and_then(|l| attr(l, "typeface")).unwrap_or("").to_string()
        };
        Theme { major: of("majorFont"), minor: of("minorFont") }
    }

    fn font(&self, theme_name: &str) -> String {
        if theme_name.starts_with("major") { self.major.clone() } else { self.minor.clone() }
    }
}

/// Paragraph properties used both by styles and by paragraphs.
#[derive(Debug, Clone, Default)]
pub struct ParaProps {
    pub align: Option<Alignment>,
    pub before_pt: Option<f64>,
    pub after_pt: Option<f64>,
    pub line_pct: Option<u16>,
    pub left_mm: Option<f64>,
    pub first_mm: Option<f64>,
    pub num: Option<(u32, u8)>,
    pub outline: Option<u8>,
    pub keep_next: Option<bool>,
}

impl ParaProps {
    pub fn read(ppr: N) -> Self {
        let spacing = child(ppr, "spacing");
        let ind = child(ppr, "ind");
        let numpr = child(ppr, "numPr");
        ParaProps {
            align: child_val(ppr, "jc").and_then(alignment),
            before_pt: spacing.and_then(|s| num(s, "before")).map(|v| v / 20.0),
            after_pt: spacing.and_then(|s| num(s, "after")).map(|v| v / 20.0),
            line_pct: spacing
                .filter(|s| !matches!(attr(*s, "lineRule"), Some("exact" | "atLeast")))
                .and_then(|s| num(s, "line"))
                .map(|v| (v / 2.4).round() as u16),
            left_mm: ind.and_then(|i| num(i, "left").or_else(|| num(i, "start"))).map(|v| v / TWIPS_PER_MM),
            first_mm: ind.and_then(|i| num(i, "firstLine")).map(|v| v / TWIPS_PER_MM),
            num: numpr.and_then(|n| {
                let id = child_val(n, "numId")?.parse().ok()?;
                Some((id, child_val(n, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0)))
            }),
            outline: child_val(ppr, "outlineLvl").and_then(|v| v.parse().ok()).filter(|l| *l < 9),
            keep_next: on(ppr, "keepNext"),
        }
    }

    pub fn with(&self, over: &ParaProps) -> ParaProps {
        ParaProps {
            align: over.align.or(self.align),
            before_pt: over.before_pt.or(self.before_pt),
            after_pt: over.after_pt.or(self.after_pt),
            line_pct: over.line_pct.or(self.line_pct),
            left_mm: over.left_mm.or(self.left_mm),
            first_mm: over.first_mm.or(self.first_mm),
            num: over.num.or(self.num),
            outline: over.outline.or(self.outline),
            keep_next: over.keep_next.or(self.keep_next),
        }
    }
}

pub fn alignment(v: &str) -> Option<Alignment> {
    match v {
        "left" | "start" => Some(Alignment::Left),
        "center" => Some(Alignment::Center),
        "right" | "end" => Some(Alignment::Right),
        "both" | "distribute" => Some(Alignment::Justify),
        _ => None,
    }
}

struct Raw {
    name: String,
    based_on: Option<String>,
    para: ParaProps,
    run: RunProps,
}

/// A Word style with everything it inherits.
#[derive(Debug, Clone, Default)]
pub struct Resolved {
    /// Word's own name, such as `heading 1`.
    pub name: String,
    pub para: ParaProps,
    pub run: RunProps,
}

#[derive(Default)]
pub struct Styles {
    raw: HashMap<String, Raw>,
    default_para: ParaProps,
    default_run: RunProps,
    /// The style of paragraphs that name none.
    default_id: Option<String>,
}

impl Styles {
    pub fn read(root: N, theme: &Theme) -> Self {
        let mut out = Styles::default();
        if let Some(d) = child(root, "docDefaults") {
            out.default_run = path(d, &["rPrDefault", "rPr"]).map(|r| RunProps::read(r, theme)).unwrap_or_default();
            out.default_para = path(d, &["pPrDefault", "pPr"]).map(ParaProps::read).unwrap_or_default();
        }
        for s in children(root, "style") {
            let Some(id) = attr(s, "styleId") else { continue };
            if attr(s, "type") == Some("paragraph") && attr(s, "default") == Some("1") {
                out.default_id = Some(id.into());
            }
            let raw = Raw {
                name: child_val(s, "name").unwrap_or(id).to_string(),
                based_on: child_val(s, "basedOn").map(String::from),
                para: child(s, "pPr").map(ParaProps::read).unwrap_or_default(),
                run: child(s, "rPr").map(|r| RunProps::read(r, theme)).unwrap_or_default(),
            };
            out.raw.insert(id.into(), raw);
        }
        out
    }

    /// The paragraph style `id` (or the default one) with its parents.
    pub fn paragraph(&self, id: Option<&str>) -> Resolved {
        let id = id.or(self.default_id.as_deref());
        let chain = self.chain(id);
        let mut out = Resolved {
            name: chain.first().map_or_else(|| "Normal".into(), |r| r.name.clone()),
            para: self.default_para.clone(),
            run: self.default_run.clone(),
        };
        for r in chain.iter().rev() {
            out.para = out.para.with(&r.para);
            out.run = out.run.with(&r.run);
        }
        out
    }

    /// What a character style adds, and its name.
    pub fn character(&self, id: &str) -> (String, RunProps) {
        let chain = self.chain(Some(id));
        let name = chain.first().map(|r| r.name.clone()).unwrap_or_default();
        (name, chain.iter().rev().fold(RunProps::default(), |a, r| a.with(&r.run)))
    }

    fn chain<'a>(&'a self, mut id: Option<&'a str>) -> Vec<&'a Raw> {
        let mut out = vec![];
        while let Some(r) = id.and_then(|i| self.raw.get(i)) {
            out.push(r);
            id = r.based_on.as_deref();
            if out.len() > 20 {
                break;
            }
        }
        out
    }
}

/// The Ledger style name for a Word style.
pub fn ledger_name(word: &str) -> String {
    let lower = word.to_lowercase();
    if let Some(n) = lower.strip_prefix("heading ") {
        return format!("Heading {}", n.parse::<u8>().unwrap_or(3).clamp(1, 3));
    }
    match lower.as_str() {
        "normal" | "list paragraph" | "body text" | "no spacing" | "header" | "footer" => NORMAL.into(),
        "title" => "Title".into(),
        "subtitle" => "Subtitle".into(),
        "caption" => "Caption".into(),
        "quote" | "intense quote" => "Quote".into(),
        "footnote text" => "Note".into(),
        _ => word.to_string(),
    }
}

/// The look of a resolved style as a Ledger paragraph style.
pub fn para_style(r: &Resolved, base: &ParaStyle, name: &str) -> ParaStyle {
    ParaStyle {
        font: r.run.font.unwrap_or(base.font),
        size_pt: r.run.half_pt.map_or(base.size_pt, |h| f32::from(h) / 2.0),
        color: r.run.color.unwrap_or(Rgb::BLACK),
        bold: r.run.bold.unwrap_or(false),
        italic: r.run.italic.unwrap_or(false),
        space_before_pt: r.para.before_pt.unwrap_or(0.0) as f32,
        space_after_pt: r.para.after_pt.unwrap_or(0.0) as f32,
        indent_mm: r.para.left_mm.unwrap_or(0.0) as f32,
        first_line_mm: r.para.first_mm.unwrap_or(0.0) as f32,
        keep_with_next: r.para.keep_next.unwrap_or(heading_level(name).is_some()),
        align: None,
    }
}

/// Put the looks of Word's styles into the document's sheet: the built-in
/// names, and any other style the document uses.
pub fn style_sheet(styles: &Styles, used: &HashMap<String, Option<String>>) -> StyleSheet {
    let mut sheet = StyleSheet::default();
    for (name, id) in used {
        let r = styles.paragraph(id.as_deref());
        let base = sheet.para(name);
        sheet.paragraph.insert(name.clone(), para_style(&r, &base, name));
    }
    sheet
}

/// Which of each list's levels are bullets.
#[derive(Default)]
pub struct Numbering {
    levels: HashMap<u32, HashMap<u8, ListKind>>,
}

impl Numbering {
    pub fn read(root: N) -> Self {
        let mut abs: HashMap<&str, HashMap<u8, ListKind>> = HashMap::new();
        for a in children(root, "abstractNum") {
            let Some(id) = attr(a, "abstractNumId") else { continue };
            let levels = children(a, "lvl")
                .filter_map(|l| {
                    let kind = match child_val(l, "numFmt")? {
                        "bullet" | "none" => ListKind::Bullet,
                        _ => ListKind::Number,
                    };
                    Some((attr(l, "ilvl")?.parse().ok()?, kind))
                })
                .collect();
            abs.insert(id, levels);
        }
        let levels = children(root, "num")
            .filter_map(|n| Some((attr(n, "numId")?.parse().ok()?, abs.get(child_val(n, "abstractNumId")?)?.clone())))
            .collect();
        Numbering { levels }
    }

    pub fn kind(&self, num: u32, level: u8) -> Option<ListKind> {
        self.levels.get(&num).map(|l| l.get(&level).copied().unwrap_or(ListKind::Bullet))
    }
}
