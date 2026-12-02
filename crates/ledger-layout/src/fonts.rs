//! The fonts bundled with Ledger besides Typst's own (P9-S1): Source Sans 3,
//! the document's sans font (D6: open, and in TeX Live), for styles and charts.
//! Licence: SIL Open Font License 1.1 (`fonts/OFL.txt`).

/// Regular, bold, italic and bold italic.
pub const SANS: [&[u8]; 4] = [
    include_bytes!("../fonts/SourceSans3-Regular.ttf"),
    include_bytes!("../fonts/SourceSans3-Bold.ttf"),
    include_bytes!("../fonts/SourceSans3-It.ttf"),
    include_bytes!("../fonts/SourceSans3-BoldIt.ttf"),
];
