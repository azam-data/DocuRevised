//! Named styles in the Word export (P9-S1): each paragraph style becomes a Word
//! paragraph style ("Heading 1" keeps Word's id `Heading1`, so Word's navigation
//! pane and TOC see it), Strong and Emphasis become character styles. Normal is
//! the document defaults.

use docx_rs::{Docx, LineSpacing, RunFonts, SpecialIndentType, Style, StyleType};
use ledger_model::{CharStyleName, FontFamily, NORMAL, ParaStyle, StyleSheet, heading_level};

const TWIPS_PER_MM: f32 = 56.692_9;

/// Word's style id for a style name: "Heading 1" is `Heading1`.
pub fn style_id(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

pub fn char_style_id(c: CharStyleName) -> &'static str {
    c.name()
}

fn fonts(f: FontFamily) -> RunFonts {
    let n = f.name();
    RunFonts::new().ascii(n).hi_ansi(n).east_asia(n).cs(n)
}

fn half_points(pt: f32) -> usize {
    (pt * 2.0).round().max(2.0) as usize
}

fn para_style(id: &str, name: &str, s: &ParaStyle) -> Style {
    let mut st = Style::new(id, StyleType::Paragraph)
        .name(if heading_level(name).is_some() { name.to_lowercase() } else { name.to_string() })
        .based_on("Normal")
        .next("Normal")
        .fonts(fonts(s.font))
        .size(half_points(s.size_pt))
        .color(s.color.hex())
        .line_spacing(LineSpacing::new().before((s.space_before_pt * 20.0) as u32).after((s.space_after_pt * 20.0) as u32));
    if s.bold {
        st = st.bold();
    }
    if s.italic {
        st = st.italic();
    }
    if s.indent_mm != 0.0 || s.first_line_mm != 0.0 {
        let first = (s.first_line_mm != 0.0).then_some(SpecialIndentType::FirstLine((s.first_line_mm * TWIPS_PER_MM) as i32));
        st = st.indent(Some((s.indent_mm * TWIPS_PER_MM) as i32), first, None, None);
    }
    if let Some(a) = s.align {
        st = st.align(crate::docx_export::jc(a));
    }
    if let Some(l) = heading_level(name) {
        st = st.outline_lvl(l as usize - 1);
    }
    st.paragraph_property = st.paragraph_property.keep_next(s.keep_with_next);
    st
}

/// The document defaults from Normal, and every other style.
pub fn add_styles(mut d: Docx, sheet: &StyleSheet) -> Docx {
    let n = sheet.para(NORMAL);
    d = d
        .default_fonts(fonts(n.font))
        .default_size(half_points(n.size_pt))
        .default_line_spacing(LineSpacing::new().after((n.space_after_pt * 20.0) as u32));
    for name in sheet.names() {
        if name != NORMAL {
            d = d.add_style(para_style(&style_id(&name), &name, &sheet.para(&name)));
        }
    }
    for c in CharStyleName::ALL {
        let s = sheet.char(c);
        let mut st = Style::new(char_style_id(c), StyleType::Character).name(c.name());
        if s.bold {
            st = st.bold();
        }
        if s.italic {
            st = st.italic();
        }
        if let Some(col) = s.color {
            st = st.color(col.hex());
        }
        d = d.add_style(st);
    }
    d
}

