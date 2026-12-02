//! Direct text and paragraph formatting in Word (P9-S10): font, size,
//! colour, highlight (as shading), strikethrough, super- and subscript; line
//! spacing, space before and after, indents and shading.

use docx_rs::{Hyperlink, HyperlinkType, LineSpacing, LineSpacingType, Paragraph, Run, RunFonts, Shading, ShdType, SpecialIndentType, VertAlignType};
use ledger_model::{ParaFormat, Script, TextStyle};

/// Twentieths of a point per millimetre.
const TWIPS_PER_MM: f32 = 56.692_9;

pub fn run(mut r: Run, style: &TextStyle) -> Run {
    if let Some(f) = style.font {
        r = r.fonts(RunFonts::new().ascii(f.name()).hi_ansi(f.name()).cs(f.name()));
    }
    if let Some(h) = style.half_pt {
        r = r.size(h as usize);
    }
    if let Some(c) = style.color {
        r = r.color(c.hex());
    }
    if let Some(c) = style.highlight {
        r = r.shading(Shading::new().shd_type(ShdType::Clear).fill(c.hex()));
    }
    if style.strike {
        r = r.strike();
    }
    if let Some(s) = style.script {
        let a = if s == Script::Super { VertAlignType::SuperScript } else { VertAlignType::SubScript };
        r.run_property = r.run_property.vert_align(a);
    }
    r
}

/// A run inside a hyperlink (P9-S11): to a web address or file, or to a
/// heading's bookmark. Blue and underlined unless the run has its own colour.
pub fn hyperlink(link: &ledger_model::Link, mut r: Run, style: &TextStyle) -> Hyperlink {
    if style.color.is_none() {
        r = r.color("1F4E9C");
    }
    if !style.underline {
        r = r.underline("single");
    }
    match link {
        ledger_model::Link::Heading(b) => Hyperlink::new(crate::docx_captions::bookmark(*b), HyperlinkType::Anchor).add_run(r),
        other => Hyperlink::new(other.url().unwrap_or_default(), HyperlinkType::External).add_run(r),
    }
}

pub fn para(mut p: Paragraph, f: &ParaFormat) -> Paragraph {
    if f.is_default() {
        return p;
    }
    if f.line_pct.is_some() || f.before_pt.is_some() || f.after_pt.is_some() {
        let mut s = LineSpacing::new();
        if let Some(pct) = f.line_pct {
            s = s.line_rule(LineSpacingType::Auto).line(i32::from(pct) * 240 / 100);
        }
        if let Some(b) = f.before_pt {
            s = s.before(u32::from(b) * 20);
        }
        if let Some(a) = f.after_pt {
            s = s.after(u32::from(a) * 20);
        }
        p = p.line_spacing(s);
    }
    if f.indent_mm.is_some() || f.first_mm.is_some() {
        let left = f.indent_mm.map(|m| (f32::from(m) * TWIPS_PER_MM) as i32);
        let first = f.first_mm.map(|m| SpecialIndentType::FirstLine((f32::from(m) * TWIPS_PER_MM) as i32));
        p = p.indent(left, first, None, None);
    }
    p
}
