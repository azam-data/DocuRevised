//! P15-S2: the first pages of a long document, laid out before the rest.
use ledger_calc::Calc;
use ledger_layout::{Compiler, SourceCache, bench};
use ledger_model::Document;

#[test]
fn the_first_pages_are_those_of_the_whole_document() {
    let doc = bench::report(0.08);
    let src = SourceCache::new().build(&doc, &Calc::new(&doc));
    let mut c = Compiler::new();
    let head = c.layout_head(&src).expect("long enough").expect("compiles");
    let full = c.layout(&src).expect("compiles");
    assert!((2..full.page_count()).contains(&head.page_count()), "{} of {}", head.page_count(), full.page_count());
    for p in 0..head.page_count() {
        assert_eq!(head.page_hash(p), full.page_hash(p), "page {}", p + 1);
    }
    let last = head.blocks.last().unwrap();
    assert!(last.page < head.page_count());
    assert_eq!(full.blocks[..head.blocks.len()], head.blocks[..]);
}

#[test]
fn what_the_first_pages_cannot_know_is_left_open() {
    let mut doc = bench::report(0.08);
    bench::with_structure(&mut doc);
    doc.page.running.page_numbers = true;
    let src = SourceCache::new().build(&doc, &Calc::new(&doc));
    let mut c = Compiler::new();
    let head = c.layout_head(&src).expect("long enough").expect("compiles");
    let full = c.layout(&src).expect("compiles");
    let foot = |s: String| s.lines().filter(|l| l.contains(" of ")).map(String::from).collect::<Vec<_>>().join("|");
    assert!(head.page_text(0).contains('…'), "{}", foot(head.page_text(0)));
    assert!(!full.page_text(0).contains('…'));
    assert_eq!(head.blocks[..], full.blocks[..head.blocks.len()], "nothing moves when the rest arrives");
}

#[test]
fn a_short_document_has_no_separate_first_pages() {
    let doc = ledger_model::sample::document();
    let src = SourceCache::new().build(&doc, &Calc::new(&doc));
    assert!(Compiler::new().layout_head(&src).is_none());
    let empty = Document::new("empty");
    let src = SourceCache::new().build(&empty, &Calc::new(&empty));
    assert!(Compiler::new().layout_head(&src).is_none());
}
