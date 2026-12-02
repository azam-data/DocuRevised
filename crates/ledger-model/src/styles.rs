//! Named paragraph and character styles (P9-S1).
//!
//! A paragraph names its style (`Paragraph::style`; none is Normal, a heading
//! block uses "Heading N"); a run may name a character style (Strong,
//! Emphasis). The look lives here, once per document, so changing a style
//! changes every paragraph that uses it. Every property has a plain LaTeX
//! equivalent (D6): a font from the document's font list, size, colour,
//! bold and italic, spacing, indents and keep with next.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::document::Alignment;

/// The document's font list (D6): the serif body font and one open sans font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontFamily {
    #[default]
    Serif,
    Sans,
}

impl FontFamily {
    pub const ALL: [FontFamily; 2] = [FontFamily::Serif, FontFamily::Sans];

    /// The font's name, as Typst, Word and LaTeX know it.
    pub fn name(self) -> &'static str {
        match self {
            FontFamily::Serif => "Libertinus Serif",
            FontFamily::Sans => "Source Sans 3",
        }
    }
}

/// A colour as six hex digits, `"1F3864"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const BLACK: Rgb = Rgb(0, 0, 0);

    pub fn hex(self) -> String {
        format!("{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    /// `"#1F3864"`, `"1f3864"`; anything else is `None`.
    pub fn parse(s: &str) -> Option<Rgb> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let b = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Rgb(b(0)?, b(2)?, b(4)?))
    }
}

impl TryFrom<String> for Rgb {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Rgb::parse(&s).ok_or_else(|| format!("not a colour: {s}"))
    }
}

impl From<Rgb> for String {
    fn from(c: Rgb) -> String {
        c.hex()
    }
}

/// How a paragraph style looks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParaStyle {
    pub font: FontFamily,
    pub size_pt: f32,
    pub color: Rgb,
    pub bold: bool,
    pub italic: bool,
    /// Space above and below the paragraph, in points.
    pub space_before_pt: f32,
    pub space_after_pt: f32,
    /// Left indent of every line, and extra indent of the first line, in millimetres.
    pub indent_mm: f32,
    pub first_line_mm: f32,
    /// Stay on the same page as the next paragraph.
    pub keep_with_next: bool,
    /// The style's own alignment; `None` follows the paragraph's.
    #[serde(default)]
    pub align: Option<Alignment>,
}

impl ParaStyle {
    fn body(size_pt: f32) -> Self {
        ParaStyle {
            font: FontFamily::Serif,
            size_pt,
            color: Rgb::BLACK,
            bold: false,
            italic: false,
            space_before_pt: 0.0,
            space_after_pt: 13.2,
            indent_mm: 0.0,
            first_line_mm: 0.0,
            keep_with_next: false,
            align: None,
        }
    }

    fn heading(size_pt: f32, before: f32, after: f32) -> Self {
        ParaStyle { bold: true, space_before_pt: before, space_after_pt: after, keep_with_next: true, ..Self::body(size_pt) }
    }
}

/// How a character style looks: only what it changes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CharStyle {
    pub bold: bool,
    pub italic: bool,
    #[serde(default)]
    pub color: Option<Rgb>,
}

/// The character styles a run can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CharStyleName {
    Strong,
    Emphasis,
}

impl CharStyleName {
    pub const ALL: [CharStyleName; 2] = [CharStyleName::Strong, CharStyleName::Emphasis];

    pub fn name(self) -> &'static str {
        match self {
            CharStyleName::Strong => "Strong",
            CharStyleName::Emphasis => "Emphasis",
        }
    }
}

/// Paragraph style names, in the order the Styles gallery shows them.
pub const NORMAL: &str = "Normal";
pub const PARA_STYLES: [&str; 9] =
    [NORMAL, "Title", "Subtitle", "Heading 1", "Heading 2", "Heading 3", "Caption", "Note", "Quote"];

/// The heading level a style name stands for: "Heading 2" is 2.
pub fn heading_level(name: &str) -> Option<u8> {
    name.strip_prefix("Heading ").and_then(|n| n.parse().ok()).filter(|l| (1..=6).contains(l))
}

/// Every style of a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StyleSheet {
    pub paragraph: BTreeMap<String, ParaStyle>,
    pub character: BTreeMap<CharStyleName, CharStyle>,
}

impl Default for StyleSheet {
    /// The built-in styles. Normal, Heading 1 and Heading 2 match the look
    /// documents had before styles existed.
    fn default() -> Self {
        let mut p = BTreeMap::new();
        let body = ParaStyle::body(11.0);
        p.insert(NORMAL.to_string(), body);
        p.insert("Title".into(), ParaStyle { size_pt: 22.0, space_after_pt: 4.0, keep_with_next: true, ..body });
        p.insert(
            "Subtitle".into(),
            ParaStyle { size_pt: 14.0, color: Rgb(0x59, 0x59, 0x59), space_after_pt: 12.0, keep_with_next: true, ..body },
        );
        // Sizes and spacing of Typst's own headings at these sizes.
        p.insert("Heading 1".into(), ParaStyle::heading(16.0, 20.6, 8.6));
        p.insert("Heading 2".into(), ParaStyle::heading(13.0, 15.6, 8.1));
        p.insert("Heading 3".into(), ParaStyle::heading(11.5, 16.6, 8.6));
        p.insert("Caption".into(), ParaStyle { size_pt: 9.5, italic: true, space_before_pt: 3.0, space_after_pt: 9.0, ..body });
        p.insert("Note".into(), ParaStyle { size_pt: 9.0, color: Rgb(0x40, 0x40, 0x40), ..body });
        p.insert("Quote".into(), ParaStyle { italic: true, indent_mm: 10.0, ..body });
        let mut c = BTreeMap::new();
        c.insert(CharStyleName::Strong, CharStyle { bold: true, italic: false, color: None });
        c.insert(CharStyleName::Emphasis, CharStyle { bold: false, italic: true, color: None });
        StyleSheet { paragraph: p, character: c }
    }
}

impl StyleSheet {
    pub fn is_default(&self) -> bool {
        *self == StyleSheet::default()
    }

    /// The named style, or Normal when the name is unknown.
    pub fn para(&self, name: &str) -> ParaStyle {
        self.paragraph
            .get(name)
            .or_else(|| self.paragraph.get(NORMAL))
            .copied()
            .unwrap_or_else(|| ParaStyle::body(11.0))
    }

    pub fn char(&self, name: CharStyleName) -> CharStyle {
        self.character.get(&name).copied().unwrap_or(CharStyle { bold: false, italic: false, color: None })
    }

    /// Style names in gallery order: the built-in ones, then any others.
    pub fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = PARA_STYLES.iter().map(|s| s.to_string()).collect();
        v.extend(self.paragraph.keys().filter(|k| !PARA_STYLES.contains(&k.as_str())).cloned());
        v
    }
}

/// A label-safe form of a style name: "Heading 1" is `heading-1`.
pub fn style_slug(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse_and_print() {
        assert_eq!(Rgb::parse("#1f3864"), Some(Rgb(0x1F, 0x38, 0x64)));
        assert_eq!(Rgb(0x1F, 0x38, 0x64).hex(), "1F3864");
        assert_eq!(Rgb::parse("12345"), None);
    }

    #[test]
    fn the_default_sheet_round_trips_and_names_every_built_in_style() {
        let s = StyleSheet::default();
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<StyleSheet>(&json).unwrap(), s);
        for n in PARA_STYLES {
            assert!(s.paragraph.contains_key(n), "{n}");
        }
        assert_eq!(heading_level("Heading 3"), Some(3));
        assert_eq!(heading_level("Title"), None);
        assert_eq!(s.para("nope"), s.para(NORMAL));
    }
}
