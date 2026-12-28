//! Import an HTML template and write its first page as a PNG, for the
//! side-by-side comparison with a browser (`tests/html_import/compare.js`).
//!
//! `cargo run -p ledger-app --example html_render -- template.html page.png`

use std::path::PathBuf;

use ledger_app::Session;

fn main() {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let (Some(from), Some(to)) = (args.next(), args.next()) else {
        eprintln!("usage: html_render template.html page.png");
        std::process::exit(2);
    };
    let mut session = Session::default();
    for line in session.import_html(&from).expect("the template imports") {
        println!("{line}");
    }
    let source = ledger_layout::typst_source(&session.doc, session.calc());
    let assets = ledger_layout::Assets::of_media(&session.doc);
    // 96 pixels to the inch, as a browser.
    let rendered = ledger_layout::Compiler::new().render_with(&source, &assets, 96.0 / 72.0).expect("the page lays out");
    let page = &rendered.pages[0];
    let size = resvg::tiny_skia::IntSize::from_wh(page.width_px as u32, page.height_px as u32).expect("a page size");
    let pixels = resvg::tiny_skia::Pixmap::from_vec(page.rgba.clone(), size).expect("the page's pixels");
    pixels.save_png(to).expect("the PNG is written");
}
