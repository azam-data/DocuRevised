//! The fonts bundled with Ledger besides Typst's own (P9-S1): Source Sans 3,
//! the document's sans font (D6: open, and in TeX Live), for styles and charts.
//! Licence: SIL Open Font License 1.1 (`fonts/OFL.txt`).
//! Also the Taka sign ৳ (P9-S11), which neither Source Sans 3 nor Typst's fonts
//! have: Noto Sans Bengali cut down to that one glyph (OFL 1.1, `fonts/OFL-Noto.txt`).

/// Regular, bold, italic and bold italic.
pub const SANS: [&[u8]; 4] = [
    include_bytes!("../fonts/SourceSans3-Regular.ttf"),
    include_bytes!("../fonts/SourceSans3-Bold.ttf"),
    include_bytes!("../fonts/SourceSans3-It.ttf"),
    include_bytes!("../fonts/SourceSans3-BoldIt.ttf"),
];

/// Noto Sans Bengali with only the space and the Taka sign (P9-S11).
pub const TAKA: &[u8] = include_bytes!("../fonts/NotoSansBengali-Taka.ttf");

/// Every bundled font file: the sans faces, then the Taka sign.
pub fn all() -> impl Iterator<Item = &'static [u8]> {
    SANS.into_iter().chain([TAKA])
}

/// The document fonts as files, for exports that carry them (LaTeX, P13):
/// Libertinus Serif (the one Typst embeds), Source Sans 3 and the Taka sign.
pub fn font_files() -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = typst_kit::fonts::embedded()
        .filter(|(_, info)| info.family == "Libertinus Serif")
        .filter_map(|(font, info)| {
            let bold = info.variant.weight.to_number() >= 600;
            let italic = info.variant.style != typst::text::FontStyle::Normal;
            let face = match (bold, italic) {
                (false, false) => "Regular",
                (true, false) => "Bold",
                (false, true) => "Italic",
                (true, true) => "BoldItalic",
            };
            // Only the regular and bold weights, not the semibold.
            (matches!(info.variant.weight.to_number(), 400 | 700)).then(|| (format!("LibertinusSerif-{face}.otf"), font.data().to_vec()))
        })
        .collect();
    let names = ["SourceSans3-Regular.ttf", "SourceSans3-Bold.ttf", "SourceSans3-It.ttf", "SourceSans3-BoldIt.ttf"];
    out.extend(names.iter().zip(SANS).map(|(n, b)| (n.to_string(), b.to_vec())));
    out.push(("NotoSansBengali-Taka.ttf".into(), TAKA.to_vec()));
    out
}
