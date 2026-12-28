//! The computed style of an element (P12-S5): what the cascade gives it, with
//! the values inherited from its parent and the browser's own defaults.

use std::collections::HashMap;

use ledger_model::{Alignment, FontFamily, Rgb, Script};

#[derive(Debug, Clone, PartialEq)]
pub struct Computed {
    pub font: FontFamily,
    pub size_pt: f32,
    pub color: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub script: Option<Script>,
    pub align: Alignment,
    /// Line height as a multiple of the size.
    pub line: Option<f32>,
    pub upper: bool,
    // Not inherited.
    pub top_pt: f32,
    pub bottom_pt: f32,
    pub left_pt: f32,
    pub first_pt: f32,
    pub fill: Option<Rgb>,
    pub border: bool,
}

impl Default for Computed {
    /// What a browser starts from: 16 px serif, black.
    fn default() -> Self {
        Computed {
            font: FontFamily::Serif,
            size_pt: 12.0,
            color: Rgb::BLACK,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            script: None,
            align: Alignment::Left,
            line: None,
            upper: false,
            top_pt: 0.0,
            bottom_pt: 0.0,
            left_pt: 0.0,
            first_pt: 0.0,
            fill: None,
            border: false,
        }
    }
}

const NAMED: [(&str, u32); 17] = [
    ("black", 0x000000),
    ("white", 0xFFFFFF),
    ("red", 0xFF0000),
    ("green", 0x008000),
    ("blue", 0x0000FF),
    ("navy", 0x000080),
    ("gray", 0x808080),
    ("grey", 0x808080),
    ("silver", 0xC0C0C0),
    ("maroon", 0x800000),
    ("teal", 0x008080),
    ("purple", 0x800080),
    ("orange", 0xFFA500),
    ("yellow", 0xFFFF00),
    ("lime", 0x00FF00),
    ("aqua", 0x00FFFF),
    ("olive", 0x808000),
];

pub fn colour(v: &str) -> Option<Rgb> {
    let v = v.trim().to_ascii_lowercase();
    if let Some(inner) = v.strip_prefix("rgb(").or_else(|| v.strip_prefix("rgba(")) {
        let parts: Vec<f32> =
            inner.trim_end_matches(')').split([',', ' ', '/']).filter_map(|p| p.trim().parse().ok()).collect();
        if parts.len() < 3 || parts.get(3) == Some(&0.0) {
            return None;
        }
        return Some(Rgb(parts[0] as u8, parts[1] as u8, parts[2] as u8));
    }
    if let Some((_, n)) = NAMED.iter().find(|(name, _)| *name == v) {
        return Some(Rgb((n >> 16) as u8, (n >> 8) as u8, *n as u8));
    }
    let hex = v.strip_prefix('#')?;
    if hex.len() == 3 {
        let long: String = hex.chars().flat_map(|c| [c, c]).collect();
        return Rgb::parse(&long);
    }
    Rgb::parse(hex.get(..6)?)
}

/// A CSS length in points. `em` is the element's size, `whole` what 100% is.
pub fn length(v: &str, em: f32, whole: f32) -> Option<f32> {
    let v = v.trim().to_ascii_lowercase();
    let split = v.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(v.len());
    let n: f32 = v[..split].parse().ok()?;
    Some(match &v[split..] {
        "pt" => n,
        "px" => n * 0.75,
        "pc" => n * 12.0,
        "mm" => n * 72.0 / 25.4,
        "cm" => n * 720.0 / 25.4,
        "in" => n * 72.0,
        "em" => n * em,
        "rem" => n * 12.0,
        "%" => n / 100.0 * whole,
        "" if n == 0.0 => 0.0,
        _ => return None,
    })
}

/// The bundled font nearest to a `font-family` list.
pub fn family(list: &str) -> FontFamily {
    for name in list.split(',') {
        let name = name.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
        let sans = ["sans", "arial", "helvetica", "calibri", "segoe", "roboto", "inter", "verdana", "tahoma", "lato", "system-ui", "aptos"];
        if sans.iter().any(|s| name.contains(s)) {
            return FontFamily::Sans;
        }
        if ["serif", "times", "georgia", "cambria", "garamond", "libertinus", "book"].iter().any(|s| name.contains(s)) {
            return FontFamily::Serif;
        }
    }
    FontFamily::Serif
}

fn size_word(v: &str, parent: f32) -> Option<f32> {
    Some(match v {
        "xx-small" => 6.75,
        "x-small" => 7.5,
        "small" => 10.0,
        "medium" => 12.0,
        "large" => 13.5,
        "x-large" => 18.0,
        "xx-large" => 24.0,
        "smaller" => parent / 1.2,
        "larger" => parent * 1.2,
        _ => return None,
    })
}

impl Computed {
    /// The style of an element named `name` inside `self`: inherited values,
    /// then the browser's defaults for the element, then what was `declared`.
    pub fn child(&self, name: &str, declared: &HashMap<String, String>) -> Computed {
        let mut s = Computed {
            top_pt: 0.0,
            bottom_pt: 0.0,
            left_pt: 0.0,
            first_pt: 0.0,
            fill: None,
            border: false,
            ..self.clone()
        };
        let parent = self.size_pt;
        // Browser defaults: size as a multiple of the parent, margins in em.
        let (scale, margin) = match name {
            "h1" => (2.0, 0.67),
            "h2" => (1.5, 0.83),
            "h3" => (1.17, 1.0),
            "h4" => (1.0, 1.33),
            "h5" => (0.83, 1.67),
            "h6" => (0.67, 2.33),
            "p" | "blockquote" | "pre" => (1.0, 1.0),
            "small" => (1.0 / 1.2, 0.0),
            "sup" | "sub" => (1.0, 0.0),
            _ => (1.0, 0.0),
        };
        s.size_pt = parent * scale;
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "b" | "strong" | "th" => s.bold = true,
            "i" | "em" | "cite" | "address" => s.italic = true,
            "u" | "ins" => s.underline = true,
            "s" | "strike" | "del" => s.strike = true,
            "sup" => s.script = Some(Script::Super),
            "sub" => s.script = Some(Script::Sub),
            "center" => s.align = Alignment::Center,
            "mark" => s.fill = Some(Rgb(255, 255, 0)),
            "a" => {
                s.color = Rgb(0x05, 0x63, 0xC1);
                s.underline = true;
            }
            _ => {}
        }
        if let Some(v) = declared.get("font-size") {
            let v = v.trim().to_ascii_lowercase();
            if let Some(n) = size_word(&v, parent).or_else(|| length(&v, parent, parent)) {
                s.size_pt = n.clamp(4.0, 96.0);
            }
        }
        let em = s.size_pt;
        s.top_pt = margin * em;
        s.bottom_pt = margin * em;
        if name == "blockquote" {
            s.left_pt = 30.0;
        }
        let get = |k: &str| declared.get(k).map(|v| v.trim().to_ascii_lowercase()).filter(|v| v != "inherit");
        if let Some(v) = declared.get("font-family") {
            s.font = family(v);
        }
        if let Some(c) = get("color").and_then(|v| colour(&v)) {
            s.color = c;
        }
        if let Some(v) = get("font-weight") {
            s.bold = matches!(v.as_str(), "bold" | "bolder") || v.parse::<u16>().is_ok_and(|w| w >= 600);
        }
        if let Some(v) = get("font-style") {
            s.italic = v != "normal";
        }
        if let Some(v) = get("text-decoration-line") {
            s.underline = v.contains("underline");
            s.strike = v.contains("line-through");
        }
        match get("text-align").as_deref() {
            Some("center") => s.align = Alignment::Center,
            Some("right" | "end") => s.align = Alignment::Right,
            Some("justify") => s.align = Alignment::Justify,
            Some("left" | "start") => s.align = Alignment::Left,
            _ => {}
        }
        match get("vertical-align").as_deref() {
            Some("super") => s.script = Some(Script::Super),
            Some("sub") => s.script = Some(Script::Sub),
            _ => {}
        }
        if let Some(v) = get("line-height") {
            s.line = v.parse::<f32>().ok().or_else(|| length(&v, em, em).map(|pt| pt / em));
        }
        if let Some(v) = get("text-transform") {
            s.upper = v == "uppercase";
        }
        let size = |k: &str, was: f32| get(k).and_then(|v| length(&v, em, 450.0)).unwrap_or(was);
        s.top_pt = size("margin-top", s.top_pt);
        s.bottom_pt = size("margin-bottom", s.bottom_pt);
        s.left_pt = size("margin-left", s.left_pt) + size("padding-left", 0.0);
        s.first_pt = size("text-indent", 0.0);
        if let Some(v) = get("background-color") {
            s.fill = colour(&v).filter(|c| *c != Rgb(255, 255, 255));
        }
        if let Some(v) = get("border") {
            s.border = v != "none";
        }
        s
    }
}
