//! P8-S3: ranges across blocks. Delete, style, copy and paste are single undo steps.

use ledger_model::*;
use proptest::prelude::*;

fn para(text: &str) -> Paragraph {
    Paragraph::plain(text)
}

/// Heading, paragraph, table block, paragraph, chart block, paragraph (the sample has all of them).
fn sample_doc() -> Document {
    sample::document()
}

fn text_doc(texts: &[(&str, Option<u8>)]) -> Document {
    let mut doc = Document::new("t");
    for (t, h) in texts {
        let id = doc.ids.block();
        let kind = match h {
            Some(level) => BlockKind::Heading { level: *level, para: para(t) },
            None => BlockKind::Paragraph { para: para(t) },
        };
        doc.blocks.push(Block { id, kind });
    }
    doc
}

fn at(doc: &Document, i: usize, offset: usize) -> DocPos {
    DocPos::new(doc.blocks[i].id, offset)
}

fn run(doc: &mut Document, h: &mut History, cmd: Command) {
    h.apply(doc, cmd).unwrap();
}

/// Block kinds and paragraphs with ids ignored.
fn shape(doc: &Document) -> Vec<String> {
    doc.blocks
        .iter()
        .map(|b| match &b.kind {
            BlockKind::Paragraph { para } => format!("p {para:?}"),
            BlockKind::Heading { level, para } => format!("h{level} {para:?}"),
            other => format!("{:?}", std::mem::discriminant(other)),
        })
        .collect()
}

#[test]
fn delete_inside_one_block_and_across_blocks_joins_the_ends() {
    let mut doc = text_doc(&[("Hello world", Some(1)), ("middle", None), ("Goodbye now", None)]);
    let before = doc.clone();
    let mut h = History::default();
    let mut ids = doc.ids.clone();
    let (cmd, caret) = delete_range(&doc, &mut ids, DocRange::new(at(&doc, 0, 5), at(&doc, 2, 7))).unwrap();
    run(&mut doc, &mut h, cmd);
    assert_eq!(doc.blocks.len(), 1);
    assert!(matches!(doc.blocks[0].kind, BlockKind::Heading { level: 1, .. }), "the first block keeps its kind");
    assert_eq!(text_in(&doc, DocRange::new(at(&doc, 0, 0), at(&doc, 0, 99))).unwrap(), "Hello now");
    assert_eq!(caret, at(&doc, 0, 5));
    assert!(h.undo(&mut doc));
    assert_eq!(doc, before, "one undo step brings everything back");
    // Reversed anchor and focus mean the same.
    let (cmd2, _) = delete_range(&doc, &mut ids, DocRange::new(at(&doc, 1, 3), at(&doc, 0, 2))).unwrap();
    run(&mut doc, &mut h, cmd2);
    assert_eq!(shape(&doc).len(), 2);
    assert!(delete_range(&doc, &mut ids, DocRange::caret(at(&doc, 0, 1))).is_none());
}

#[test]
fn deleting_across_a_table_removes_it_with_its_data() {
    let mut doc = sample_doc();
    let before = doc.clone();
    let mut h = History::default();
    let mut ids = doc.ids.clone();
    // Heading, table, paragraph: from inside the heading to inside the paragraph.
    let tables = doc.tables.len();
    let (cmd, _) = delete_range(&doc, &mut ids, DocRange::new(at(&doc, 0, 3), at(&doc, 2, 5))).unwrap();
    run(&mut doc, &mut h, cmd);
    assert_eq!(doc.tables.len(), tables - 1);
    assert!(h.undo(&mut doc));
    assert_eq!(doc, before);
}

#[test]
fn selecting_only_a_table_deletes_just_the_table() {
    let mut doc = sample_doc();
    let mut h = History::default();
    let mut ids = doc.ids.clone();
    let blocks = doc.blocks.len();
    let (cmd, caret) = delete_range(&doc, &mut ids, DocRange::new(at(&doc, 1, 0), at(&doc, 1, 1))).unwrap();
    run(&mut doc, &mut h, cmd);
    assert_eq!(doc.blocks.len(), blocks - 1);
    assert_eq!(caret, DocPos::new(doc.blocks[1].id, 0), "the caret goes to the block that follows");
}

#[test]
fn deleting_everything_leaves_one_empty_paragraph() {
    let mut doc = sample_doc();
    let mut h = History::default();
    let mut ids = doc.ids.clone();
    let last = doc.blocks.len() - 1;
    let all = DocRange::new(at(&doc, 0, 0), end_of(&doc, last));
    let (cmd, caret) = delete_range(&doc, &mut ids, all).unwrap();
    run(&mut doc, &mut h, cmd);
    assert!(doc.tables.is_empty());
    assert!(doc.blocks.iter().any(|b| b.id == caret.block));
    assert!(h.undo(&mut doc));
    assert_eq!(doc.blocks.len(), last + 1);
}

#[test]
fn style_toggles_across_blocks_and_skips_fields() {
    let mut doc = sample_doc();
    let before = doc.clone();
    let mut h = History::default();
    let last = doc.blocks.len() - 1;
    let range = DocRange::new(at(&doc, 0, 0), end_of(&doc, last));
    let cmd = style_range(&doc, range, StyleProp::Italic).unwrap();
    run(&mut doc, &mut h, cmd);
    for b in &doc.blocks {
        if let Some(Paragraph { runs, .. }) = match &b.kind {
            BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => Some(para),
            _ => None,
        } {
            for r in runs {
                if let Run::Text { style, .. } = r {
                    assert!(style.italic);
                }
            }
        }
    }
    // Everything is italic now, so the same command turns it off again.
    let cmd = style_range(&doc, range, StyleProp::Italic).unwrap();
    run(&mut doc, &mut h, cmd);
    assert_eq!(doc.blocks[0].kind, before.blocks[0].kind);
    assert!(h.undo(&mut doc) && h.undo(&mut doc));
    assert_eq!(doc, before);
    assert!(style_range(&doc, DocRange::caret(at(&doc, 0, 1)), StyleProp::Bold).is_none());
}

#[test]
fn alignment_applies_to_every_text_block_touched() {
    let mut doc = text_doc(&[("a", None), ("b", Some(2)), ("c", None)]);
    let mut h = History::default();
    let cmd = align_range(&doc, DocRange::new(at(&doc, 0, 0), at(&doc, 1, 1)), Alignment::Center).unwrap();
    run(&mut doc, &mut h, cmd);
    let aligns: Vec<_> = doc
        .blocks
        .iter()
        .map(|b| match &b.kind {
            BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => para.align,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(aligns, [Alignment::Center, Alignment::Center, Alignment::Left]);
}

#[test]
fn copy_and_paste_a_table_gives_it_new_ids_and_formulas_that_follow() {
    let mut doc = sample_doc();
    let mut h = History::default();
    let mut ids = doc.ids.clone();
    let frag = copy_range(&doc, DocRange::new(at(&doc, 1, 0), at(&doc, 1, 1))).unwrap();
    assert!(matches!(frag.pieces[0], Piece::Table { .. }));
    let frag = Fragment::from_json(&frag.to_json()).expect("own format round-trips");
    let last = doc.blocks.len() - 1;
    let (cmd, caret) = paste(&doc, &mut ids, end_of(&doc, last), &frag).unwrap();
    run(&mut doc, &mut h, cmd);
    doc.ids = ids;
    let old = doc.tables.values().find(|t| t.name == "Deposits").unwrap().clone();
    let copy = doc.tables.values().find(|t| t.name == "Deposits_2").expect("name made unique").clone();
    assert_ne!(copy.id, old.id);
    assert!(copy.rows.iter().all(|r| !old.rows.contains(r)));
    // Its formulas point at its own cells.
    let total = copy.cells.values().find_map(|c| match &c.input {
        CellInput::Formula(f) => Some(f.clone()),
        _ => None,
    });
    let f = total.expect("the total formula came along");
    assert!(f.contains(&format!("r{}", copy.rows[1].0)), "{f} should name the copy's rows");
    assert!(!f.contains(&format!("r{}c", old.rows[1].0)));
    assert!(matches!(doc.blocks.iter().find(|b| b.id == caret.block).unwrap().kind, BlockKind::Table { .. }));
    assert!(h.undo(&mut doc));
    assert!(doc.table_by_name("Deposits_2").is_none());
}

#[test]
fn paste_splits_a_paragraph_around_a_multi_block_fragment() {
    let mut doc = text_doc(&[("one two", None), ("three", Some(2)), ("four", None)]);
    let mut ids = doc.ids.clone();
    let frag = copy_range(&doc, DocRange::new(at(&doc, 0, 4), at(&doc, 2, 2))).unwrap();
    assert_eq!(frag.pieces.len(), 3);
    let mut h = History::default();
    // Paste into the middle of "one two" in a document with just that paragraph.
    let mut target = text_doc(&[("AB", None)]);
    target.ids = ids.clone();
    let (cmd, caret) = paste(&target, &mut ids, at(&target, 0, 1), &frag).unwrap();
    run(&mut target, &mut h, cmd);
    let n = target.blocks.len();
    assert_eq!(n, 3);
    assert_eq!(text_in(&target, DocRange::new(at(&target, 0, 0), end_of(&target, n - 1))).unwrap(), "Atwo\nthree\nfoB");
    assert!(matches!(target.blocks[1].kind, BlockKind::Heading { level: 2, .. }));
    assert_eq!(caret, at(&target, 2, 2), "the caret sits after the pasted text, before B");
    let _ = &mut doc;
}

fn text_doc_strategy() -> impl Strategy<Value = Document> {
    let line = ("[a-z ]{0,8}", proptest::option::of(1u8..=3), proptest::bool::ANY);
    proptest::collection::vec(line, 1..6).prop_map(|lines| {
        let mut doc = Document::new("p");
        for (t, h, bold) in lines {
            let id = doc.ids.block();
            let run = Run::Text { text: t, style: TextStyle { bold, ..TextStyle::default() } };
            let para = Paragraph { runs: if matches!(&run, Run::Text { text, .. } if text.is_empty()) { vec![] } else { vec![run] }, align: Alignment::Left, style: None, list: None, caption: None, placeholder: None, format: Default::default() };
            let kind = match h {
                Some(level) => BlockKind::Heading { level, para },
                None => BlockKind::Paragraph { para },
            };
            doc.blocks.push(Block { id, kind });
        }
        doc
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Any delete, style or align can be undone exactly.
    #[test]
    fn range_edits_undo_exactly(doc in text_doc_strategy(), a in (0usize..6, 0usize..10), f in (0usize..6, 0usize..10), which in 0u8..4) {
        let pos = |(i, o): (usize, usize)| DocPos::new(doc.blocks[i % doc.blocks.len()].id, o);
        let range = DocRange::new(pos(a), pos(f));
        let mut ids = doc.ids.clone();
        let cmd = match which {
            0 => delete_range(&doc, &mut ids, range).map(|(c, _)| c),
            1 => style_range(&doc, range, StyleProp::Bold),
            2 => style_range(&doc, range, StyleProp::Underline),
            _ => align_range(&doc, range, Alignment::Right),
        };
        if let Some(cmd) = cmd {
            let mut d = doc.clone();
            let mut h = History::default();
            h.apply(&mut d, cmd).unwrap();
            prop_assert!(h.undo(&mut d));
            prop_assert_eq!(&d, &doc);
        }
    }

    /// Cut then paste back where the caret landed restores the text, styles and kinds.
    #[test]
    fn cut_and_paste_back_restores_the_document(doc in text_doc_strategy(), a in (0usize..6, 0usize..10), f in (0usize..6, 0usize..10)) {
        let pos = |(i, o): (usize, usize)| clamp(&doc, DocPos::new(doc.blocks[i % doc.blocks.len()].id, o)).unwrap();
        let range = DocRange::new(pos(a), pos(f));
        let Some(frag) = copy_range(&doc, range) else { return Ok(()) };
        let mut ids = doc.ids.clone();
        let (del, caret) = delete_range(&doc, &mut ids, range).unwrap();
        let mut d = doc.clone();
        let mut h = History::default();
        h.apply(&mut d, del).unwrap();
        let (put, _) = paste(&d, &mut ids, caret, &frag).unwrap();
        h.apply(&mut d, put).unwrap();
        prop_assert_eq!(shape(&d), shape(&doc));
    }
}
