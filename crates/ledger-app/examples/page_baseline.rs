//! Speed baseline for page editing (P8-S1): `cargo run -p ledger-app --release --example page_baseline`.
//! Builds the made-up report at 10, 50, 100 and 200 pages and prints where the time goes.
//! Texture upload is measured up to the GPU: the conversion to egui's pixel type and its size.

use std::time::{Duration, Instant};

use ledger_calc::Calc;
use ledger_layout::{Compiler, Rendered, bench, typst_source};
use ledger_model::{BlockKind, Document, Run};

const PX_PER_PT: f32 = 2.0;

fn ms(d: Duration) -> String {
    format!("{:>8.0}", d.as_secs_f64() * 1000.0)
}

fn changed(a: &Rendered, b: &Rendered) -> usize {
    a.pages.iter().zip(&b.pages).filter(|(x, y)| x.rgba != y.rgba).count() + a.pages.len().abs_diff(b.pages.len())
}

/// Type one word into the paragraph nearest the middle of the document.
fn edit_middle(doc: &mut Document) {
    let mid = doc.blocks.len() / 2;
    for b in doc.blocks[mid..].iter_mut() {
        if let BlockKind::Paragraph { para } = &mut b.kind
            && let Some(Run::Text { text, .. }) = para.runs.first_mut()
        {
            text.insert_str(0, "edited ");
            return;
        }
    }
}

fn run() {
    let compiler = Compiler::new();
    println!("ms unless noted; px/pt {PX_PER_PT}; release build");
    println!(
        "{:>6} {:>6} | {:>8} {:>8} | {:>8} {:>8} {:>8} | {:>8} {:>8} {:>8} {:>6} | {:>8} {:>8} | {:>8} {:>8} {:>6} | {:>8} {:>8}",
        "target", "pages", "calc", "source", "compile", "raster", "to-egui", "edit-syn", "edit-src", "edit-cmp", "chg-pg", "TOC cmp", "TOC rast", "TOC edit", "pdf", "MB/pg", "src KB", "cells"
    );
    for target in [10usize, 50, 100, 200] {
        let scale = target as f64 / 200.0;
        let mut doc = bench::report(scale);
        let cells: usize = doc.tables.values().map(|t| t.cells.len()).sum();
        let t = Instant::now();
        let mut calc = Calc::new(&doc);
        let calc_t = t.elapsed();
        let t = Instant::now();
        let src = typst_source(&doc, &calc);
        let src_t = t.elapsed();
        let none = ledger_layout::Assets::default();
        let (first, tm) = compiler.timed(&src, &none, PX_PER_PT).expect("compiles");
        // Same source again: Typst's cache is warm.
        let (_, warm) = compiler.timed(&src, &none, PX_PER_PT).expect("compiles");
        let t = Instant::now();
        let n: usize = first.pages.iter().map(|p| eframe::egui::ColorImage::from_rgba_premultiplied([p.width_px, p.height_px], &p.rgba).pixels.len()).sum();
        let egui_t = t.elapsed();
        let mb_page = first.pages[0].rgba.len() as f64 / 1e6;
        let _ = n;
        // One edit in the middle: change the model, sync, rewrite the source, compile.
        edit_middle(&mut doc);
        let t = Instant::now();
        calc.sync(&doc);
        let sync_t = t.elapsed();
        let src2 = typst_source(&doc, &calc);
        let edit_src = t.elapsed() - sync_t;
        let (second, edit_tm) = compiler.timed(&src2, &none, PX_PER_PT).expect("compiles");
        let chg = changed(&first, &second);
        // With a contents list, references, page x of y and pictures.
        let (ssrc, assets) = bench::structured(&doc, &calc, scale);
        let (sfirst, stm) = compiler.timed(&ssrc, &assets, PX_PER_PT).expect("structured compiles");
        edit_middle(&mut doc);
        calc.sync(&doc);
        let (ssrc2, _) = bench::structured(&doc, &calc, scale);
        let (_, s_edit) = compiler.timed(&ssrc2, &assets, PX_PER_PT).expect("structured compiles");
        let t = Instant::now();
        let pdf = compiler.pdf_with(&ssrc, &assets).expect("pdf");
        let pdf_t = t.elapsed();
        println!(
            "{:>6} {:>6} | {} {} | {} {} {} | {} {} {} {:>6} | {} {} | {} {} {:>6.2} | {:>8} {:>8}   (warm same-source compile {} ms; structured pages {}; pdf {} KB)",
            target,
            tm.pages,
            ms(calc_t),
            ms(src_t),
            ms(tm.compile),
            ms(tm.raster),
            ms(egui_t),
            ms(sync_t),
            ms(edit_src),
            ms(edit_tm.compile),
            chg,
            ms(stm.compile),
            ms(stm.raster),
            ms(s_edit.compile),
            ms(pdf_t),
            mb_page,
            src.len() / 1024,
            cells,
            ms(warm.compile).trim(),
            sfirst.pages.len(),
            pdf.len() / 1024,
        );
    }
}

fn main() {
    // Typst recurses deeply; run on a big stack like the preview worker does.
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
