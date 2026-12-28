//! P13-S4: the Markdown export, checked by parsing it back with pulldown-cmark
//! and against a golden (`UPDATE_GOLDEN=1` rewrites it).
use std::path::Path;

use ledger_calc::Calc;
use ledger_layout::markdown;
use ledger_model::{Block, BlockKind, Document, Paragraph, Run, TextStyle, sample};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag};

fn parse(md: &str) -> Vec<Event<'_>> {
    Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES | Options::ENABLE_STRIKETHROUGH).collect()
}

fn text_of(doc: &Document) -> String {
    markdown(doc, &Calc::new(doc), "report_files").text
}

#[test]
fn the_sample_reads_back_with_its_headings_and_tables() {
    let doc = sample::document();
    let md = text_of(&doc);
    let events = parse(&md);
    let headings = doc.blocks.iter().filter(|b| matches!(b.kind, BlockKind::Heading { .. })).count();
    let tables: Vec<_> = doc
        .blocks
        .iter()
        .filter_map(|b| match b.kind {
            BlockKind::Table { table } => doc.tables.get(&table),
            _ => None,
        })
        .collect();
    let started = |f: &dyn Fn(&Tag) -> bool| events.iter().filter(|e| matches!(e, Event::Start(t) if f(t))).count();
    assert_eq!(started(&|t| matches!(t, Tag::Heading { level, .. } if *level <= HeadingLevel::H3)), headings);
    assert_eq!(started(&|t| matches!(t, Tag::Table(_))), tables.len());
    // One row per body row, one cell per column.
    let rows: usize = tables.iter().map(|t| t.rows.len() - (t.header_rows as usize)).sum();
    assert_eq!(started(&|t| matches!(t, Tag::TableRow)), rows);
    assert!(!md.contains('='), "shown values, never formulas");

    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/markdown/sample.md");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
        std::fs::write(&golden, &md).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&golden).expect("golden"), md);
}

#[test]
fn text_that_looks_like_markup_stays_text_and_styles_footnotes_and_lists_read_back() {
    let mut doc = Document::new("T");
    let push = |doc: &mut Document, para: Paragraph| {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para } });
    };
    for s in ["# not a heading", "1. not a list", "a*b_c | <d> [e]"] {
        push(&mut doc, Paragraph::plain(s));
    }
    let bold = TextStyle { bold: true, ..Default::default() };
    let mut para = Paragraph::plain("");
    para.runs = vec![
        Run::Text { text: "Total ".into(), style: bold },
        Run::Note { text: "Unaudited".into() },
    ];
    push(&mut doc, para);
    let md = text_of(&doc);
    let events = parse(&md);
    assert!(!events.iter().any(|e| matches!(e, Event::Start(Tag::Heading { .. } | Tag::List(_) | Tag::Table(_) | Tag::Link { .. }))), "{md}");
    let text: String = events.iter().filter_map(|e| match e { Event::Text(t) => Some(t.as_ref()), _ => None }).collect();
    for s in ["# not a heading", "1. not a list", "a*b_c | <d> [e]", "Unaudited"] {
        assert!(text.contains(s), "{s} missing from {text}");
    }
    assert!(md.contains("**Total** [^1]"), "{md}");
}
