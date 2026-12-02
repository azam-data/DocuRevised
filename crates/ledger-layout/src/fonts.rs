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
