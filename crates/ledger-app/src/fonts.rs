//! Document fonts. The editor shows the document in Libertinus Serif, the
//! font Typst embeds and the PDF will use, with real bold and italic faces.
//! The rest of the interface keeps egui's own font. Source Sans 3 and the Taka
//! sign come after it, so symbols egui lacks (P9-S11) still have a glyph.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use ledger_model::TextStyle;

const FACES: [(&str, &str); 4] =
    [("Regular", "doc-regular"), ("Bold", "doc-bold"), ("Italic", "doc-italic"), ("Bold Italic", "doc-bold-italic")];

/// Find the four Libertinus Serif faces among Typst's embedded fonts.
fn libertinus() -> Vec<(&'static str, &'static [u8])> {
    let mut found = Vec::new();
    for data in typst_assets::fonts() {
        let Ok(face) = ttf_parser::Face::parse(data, 0) else {
            continue;
        };
        let name =
            |id| face.names().into_iter().find(|n| n.name_id == id && n.is_unicode()).and_then(|n| n.to_string());
        if name(ttf_parser::name_id::FAMILY).as_deref() != Some("Libertinus Serif") {
            continue;
        }
        let sub = name(ttf_parser::name_id::SUBFAMILY).unwrap_or_default();
        if let Some((_, key)) = FACES.iter().find(|(s, _)| *s == sub) {
            found.push((*key, data));
        }
    }
    found
}

/// Add the document faces to egui. Takes effect from the next frame.
pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    for (key, data) in [("ledger-sans", ledger_layout::fonts::SANS[0]), ("ledger-taka", ledger_layout::fonts::TAKA)] {
        defs.font_data.insert(key.into(), FontData::from_static(data).into());
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            defs.families.entry(fam).or_default().push(key.into());
        }
    }
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (key, data) in libertinus() {
        defs.font_data.insert(key.into(), FontData::from_static(data).into());
        let mut chain = vec![key.to_string()];
        chain.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(key.into()), chain);
    }
    ctx.set_fonts(defs);
}

/// The family for a style, once [`install`] has taken effect. `None` before then,
/// or if the faces are missing: the caller falls back to egui's own font.
pub fn family(ctx: &egui::Context, style: TextStyle) -> Option<FontFamily> {
    let key = match (style.bold, style.italic) {
        (false, false) => "doc-regular",
        (true, false) => "doc-bold",
        (false, true) => "doc-italic",
        (true, true) => "doc-bold-italic",
    };
    let family = FontFamily::Name(key.into());
    ctx.fonts(|f| f.definitions().families.contains_key(&family)).then_some(family)
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_four_faces_are_found() {
        let keys: Vec<_> = super::libertinus().into_iter().map(|(k, _)| k).collect();
        for (_, key) in super::FACES {
            assert!(keys.contains(&key), "{key} found");
        }
    }
}
