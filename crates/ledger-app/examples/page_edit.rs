//! Speed of one edit with the split source (P8-S2):
//! `cargo run -p ledger-app --release --example page_edit`.
//! Builds the made-up report of P8-S1 at 10, 50, 100 and 200 pages, then types
//! into a paragraph in the middle five times and prints where the time goes:
//! calculation sync, source cache, the window layout of the edited page and
//! rasterising its pages that changed (= keystroke to screen), then the full
//! layout that follows in the background; "diff" counts window pages that the
//! full layout drew differently (should be 0). "+pg" repeats it with "Page x of y" in the footer,
//! "+st" adds a table of contents, a list of tables, captions and footnotes (P9-S5).

use std::time::{Duration, Instant};

use ledger_calc::Calc;
use ledger_layout::{Compiler, SourceCache, bench};
use ledger_model::{BlockKind, Document, Run};

const PX_PER_PT: f32 = 2.0;
const EDITS: usize = 5;

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Type one character into the paragraph nearest the middle.
fn type_middle(doc: &mut Document, n: usize) {
    let mid = doc.blocks.len() / 2;
    for b in doc.blocks[mid..].iter_mut() {
        if let BlockKind::Paragraph { para } = &mut b.kind
            && let Some(Run::Text { text, .. }) = para.runs.first_mut()
        {
            text.insert(n.min(text.len()), 'x');
            return;
        }
    }
}

fn measure(target: usize, page_numbers: bool, structure: bool) {
    let mut doc = bench::report(target as f64 / 200.0);
    if structure {
        bench::with_structure(&mut doc);
    }
    doc.page.running.page_numbers = page_numbers;
    let mut calc = Calc::new(&doc);
    let mut cache = SourceCache::new();
    let mut compiler = Compiler::new();
    let t = Instant::now();
    let src = cache.build(&doc, &calc);
    let first_src = t.elapsed();
    let t = Instant::now();
    let mut layout = compiler.layout(&src).expect("compiles");
    let full = t.elapsed();
    // Putting the caret in the paragraph warms the window there (the app does this on click).
    let t = Instant::now();
    let mid = doc.blocks.len() / 2;
    let para = doc.blocks[mid..].iter().find(|b| matches!(b.kind, BlockKind::Paragraph { .. })).unwrap().id.0;
    compiler.warm_window(&src, &layout, para);
    let warm = t.elapsed();
    let (mut sync, mut source, mut lay, mut raster, mut total, mut worst) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0f64);
    let mut changed = 0;
    let (mut mismatch, mut fullt) = (0, 0.0);
    for i in 0..EDITS {
        let t0 = Instant::now();
        type_middle(&mut doc, i);
        calc.sync(&doc);
        let t1 = Instant::now();
        let src = cache.build(&doc, &calc);
        let t2 = Instant::now();
        // Window first: the edited page on screen.
        let win = compiler.layout_window(&src, &layout).expect("something changed").expect("compiles");
        let t3 = Instant::now();
        let pages: Vec<usize> = win
            .keep
            .clone()
            .filter(|&w| {
                let d = win.layout.first_page + w;
                d >= layout.page_count() || layout.page_hash(d) != win.layout.page_hash(w)
            })
            .collect();
        for &p in &pages {
            std::hint::black_box(win.layout.render_page(p, PX_PER_PT));
        }
        let t4 = Instant::now();
        // Then the full layout, which replaces it.
        let next = compiler.layout(&src).expect("compiles");
        let t5 = Instant::now();
        for w in win.keep.clone() {
            let d = win.layout.first_page + w;
            if d < next.page_count() && next.page_hash(d) != win.layout.page_hash(w) {
                mismatch += 1;
            }
        }
        changed = changed.max(pages.len());
        sync += ms(t1 - t0);
        source += ms(t2 - t1);
        lay += ms(t3 - t2);
        raster += ms(t4 - t3);
        total += ms(t4 - t0);
        worst = worst.max(ms(t4 - t0));
        fullt += ms(t5 - t4);
        layout = next;
    }
    let n = EDITS as f64;
    println!(
        "{:>6}{:<3} {:>5} | {:>7.0} {:>7.0} {:>5.0} | {:>6.1} {:>6.1} {:>6.1} {:>6.1} | {:>6.1} {:>6.1} | {:>3} | {:>6.1} {:>4}",
        target,
        if structure { "+st" } else if page_numbers { "+pg" } else { "" },
        layout.page_count(),
        ms(first_src),
        ms(full),
        ms(warm),
        sync / n,
        source / n,
        lay / n,
        raster / n,
        total / n,
        worst,
        changed,
        fullt / n,
        mismatch
    );
}

/// A keystroke through the app's `Session` (undo step, unsaved flag, calculation) at 200 pages.
fn session_keystroke() {
    let doc = bench::report(1.0);
    let mut s = ledger_app::Session::with_document(doc);
    let mid = s.doc.blocks.len() / 2;
    let id = s.doc.blocks[mid..].iter().find(|b| matches!(b.kind, BlockKind::Paragraph { .. })).unwrap().id;
    let mut caret = ledger_app::page_edit::PageCaret { block: id, offset: 3 };
    let mut times = vec![];
    for _ in 0..EDITS {
        let t = Instant::now();
        caret = ledger_app::page_edit::apply(&mut s, caret, &ledger_app::page_edit::Key::Insert("x".into())).unwrap();
        times.push(ms(t.elapsed()));
    }
    println!("session keystroke at 200 pages (apply, undo step, unsaved flag, calc sync): {times:.1?} ms");
}

fn run() {
    session_keystroke();
    println!("ms, mean of {EDITS} one-character edits; px/pt {PX_PER_PT}; release build");
    println!(
        "{:>9} {:>5} | {:>7} {:>7} {:>5} | {:>6} {:>6} {:>6} {:>6} | {:>6} {:>6} | {:>3} | {:>6} {:>4}",
        "target", "pages", "src-1st", "full", "warm", "sync", "source", "window", "raster", "total", "worst", "chg", "full", "diff"
    );
    for target in [10usize, 50, 100, 200] {
        measure(target, false, false);
        measure(target, true, false);
        // Table of contents, list of tables, captions and footnotes (P9-S5).
        measure(target, true, true);
    }
}

fn main() {
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
