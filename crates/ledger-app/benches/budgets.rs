//! Speed budgets (P15-S1): `cargo bench -p ledger-app --bench budgets`.
//! Times the things the user waits for on the made-up report of
//! `ledger_layout::bench` and fails when one takes more than twice its budget
//! (the room is for slow CI machines). Budgets are listed in `docs/PERF.md`.

use std::time::Instant;

use ledger_app::Session;
use ledger_app::page_edit::{self, Key, PageCaret};
use ledger_app::recovery::Writer;
use ledger_layout::{Compiler, SourceCache, bench};
use ledger_model::BlockKind;

const PX_PER_PT: f32 = 2.0;
const RUNS: usize = 5;
/// A measurement fails above this many times its budget.
const TOLERANCE: f64 = 2.0;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

struct Report {
    failed: Vec<&'static str>,
}

impl Report {
    fn check(&mut self, what: &'static str, took: f64, budget: f64) {
        let over = took > budget * TOLERANCE;
        println!("{what:<52} {took:>8.1} ms  budget {budget:>6.0}{}", if over { "  FAIL" } else { "" });
        if over {
            self.failed.push(what);
        }
    }
}

/// Keystrokes in the middle of a 100-page document, as the window does them:
/// edit, source, the pages around the edit, and their pixels.
fn keystroke(r: &mut Report) {
    let mut doc = bench::report(0.5);
    bench::with_structure(&mut doc);
    let mut s = Session::with_document(doc);
    let mid = s.doc.blocks.len() / 2;
    let id = s.doc.blocks[mid..].iter().find(|b| matches!(b.kind, BlockKind::Paragraph { .. })).unwrap().id;
    let mut caret = PageCaret { block: id, offset: 3 };
    let mut cache = SourceCache::new();
    let mut compiler = Compiler::new();
    let src = cache.build(&s.doc, s.calc());
    let mut layout = compiler.layout(&src).expect("compiles");
    compiler.warm_window(&src, &layout, id.0);
    let mut times = vec![];
    for _ in 0..RUNS {
        let t = Instant::now();
        caret = page_edit::apply(&mut s, caret, &Key::Insert("x".into())).expect("types");
        let src = cache.build(&s.doc, s.calc());
        let win = compiler.layout_window(&src, &layout).expect("changed").expect("compiles");
        for w in win.keep.clone() {
            let page = win.layout.first_page + w;
            if page >= layout.page_count() || layout.page_hash(page) != win.layout.page_hash(w) {
                std::hint::black_box(win.layout.render_page(w, PX_PER_PT));
            }
        }
        times.push(ms(t));
        layout = compiler.layout(&src).expect("compiles");
    }
    r.check("keystroke to changed page, 100 pages (median)", median(times), 50.0);
}

/// Open the 200-page file, lay it out, edit a cell, and queue an autosave.
fn big_document(r: &mut Report) {
    let dir = std::env::temp_dir().join(format!("ledger-budgets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("report.ldg");
    ledger_io::save(&bench::report(1.0), &path).expect("saves");

    let t = Instant::now();
    let mut s = Session::default();
    s.open(&path).expect("opens");
    let opened = ms(t);
    r.check("open file and calculate, 200 pages", opened, 2000.0);

    let mut cache = SourceCache::new();
    let mut compiler = Compiler::new();
    let t = Instant::now();
    let src = cache.build(&s.doc, s.calc());
    let head = compiler.layout_head(&src).expect("long enough").expect("compiles");
    std::hint::black_box(head.render_page(0, PX_PER_PT));
    r.check("open to first page on screen, 200 pages", opened + ms(t), 2000.0);

    let t = Instant::now();
    let layout = compiler.layout(&src).expect("compiles");
    r.check("every page laid out, 200 pages", ms(t), 12_000.0);
    assert_eq!(head.page_text(0), layout.page_text(0), "the first page stays as shown");

    // A number that its row total, column total and a sentence depend on.
    let table = s.doc.blocks.iter().filter_map(|b| match b.kind { BlockKind::Table { table } => Some(table), _ => None }).nth(50).unwrap();
    let (row, col) = (s.doc.tables[&table].rows[3], s.doc.tables[&table].columns[2].id);
    let total = (s.doc.tables[&table].rows[bench::ROWS - 1], col);
    let mut times = vec![];
    for i in 0..RUNS {
        let before = s.calc().value(table, total.0, total.1).cloned();
        let t = Instant::now();
        assert!(s.set_cell_text(table, row, col, &format!("{}", 1000 + i)), "cell changes");
        times.push(ms(t));
        assert_ne!(s.calc().value(table, total.0, total.1).cloned(), before, "the total follows");
    }
    r.check("cell edit to dependents updated, 200 pages (median)", median(times), 100.0);

    let mut times = vec![];
    for i in 0..RUNS {
        let t = Instant::now();
        assert!(s.insert_row(table, 5 + i).is_some(), "row goes in");
        times.push(ms(t));
    }
    r.check("row inserted, dependents updated, 200 pages (median)", median(times), 100.0);

    let mut writer = Writer::new(&dir).expect("profile");
    let mut times = vec![];
    for _ in 0..RUNS {
        let t = Instant::now();
        writer.write(&s.doc, s.path());
        times.push(ms(t));
    }
    r.check("autosave, time taken from typing (median)", median(times), 50.0);
    writer.finish();
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

fn run() {
    let mut r = Report { failed: vec![] };
    keystroke(&mut r);
    big_document(&mut r);
    assert!(r.failed.is_empty(), "over {TOLERANCE}x budget: {:?}", r.failed);
}

fn main() {
    // Typst recurses deeply; run on a big stack like the preview worker does.
    let t = std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap();
    if t.join().is_err() {
        std::process::exit(1);
    }
}
