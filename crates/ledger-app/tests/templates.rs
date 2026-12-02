//! P9-S9: templates with prompts, the Monthly board memo, find and replace.
use ledger_app::Session;
use ledger_app::rich::StyledText;
use ledger_calc::show::{Flag, flag, field_text};
use ledger_model::{BlockKind, CellInput, Run, templates};

fn memo() -> Session {
    Session::with_document(templates::board_memo())
}

#[test]
fn board_memo_lays_out_and_its_prompts_are_listed_until_written() {
    let mut s = memo();
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(src.contains("#ledger-prompt(\"Say in one or two sentences"), "prompts shown greyed");
    let pdf = std::env::temp_dir().join(format!("ledger-memo-{}.pdf", std::process::id()));
    ledger_app::export::export_pdf(&s, &pdf).expect("the memo compiles");
    let _ = std::fs::remove_file(pdf);

    // Its check row is green, the sentence quotes the total in million.
    let t = s.doc.tables.values().find(|t| t.name == "Position").unwrap().clone();
    assert_eq!(flag(s.calc(), &t, t.rows[4], t.columns[3].id), Flag::Green);
    assert_eq!(field_text(&s.doc, s.calc(), t.id, t.rows[3], t.columns[1].id), "2,285.2");
    let warnings: Vec<String> = s.export_warnings().into_iter().map(|w| w.text).collect();
    assert_eq!(warnings.len(), 3, "three prompts not written yet: {warnings:?}");
    assert!(warnings[0].starts_with("Not written yet: \"Say in one"));

    // Typing replaces the prompt; the paragraph keeps it for when it is empty again.
    let block = s.unfilled_prompts()[0].0;
    s.type_text(block, StyledText::plain("The board is asked to note the position."), 5);
    assert_eq!(s.export_warnings().len(), 2);
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(!src.contains("#ledger-prompt(\"Say in one"));
    let BlockKind::Paragraph { para } = &s.doc.blocks[s.doc.block_index(block).unwrap()].kind else { panic!() };
    assert!(para.placeholder.is_some());

    // Roll forward keeps the prompts and clears the inputs.
    let opts = ledger_app::session::RollOptions { report_date: "2027-01-31".into(), keep_previous: false };
    assert!(s.roll_forward(&opts));
    assert!(s.roll_issues().iter().any(|i| i.text == "Position B2: input is blank"));
}

#[test]
fn a_template_file_starts_a_new_unsaved_document() {
    let mut s = memo();
    let dir = std::env::temp_dir().join(format!("ledger-tpl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(s.save_template(&dir.join("memo")));
    let file = dir.join("memo.ldgt");
    assert!(file.exists(), "the extension is added");
    let mut fresh = Session::default();
    assert!(fresh.new_from_template_file(&file));
    assert!(fresh.path().is_none(), "saving asks for a name");
    assert_eq!(fresh.doc.blocks.len(), s.doc.blocks.len());
    assert_eq!(fresh.unfilled_prompts().len(), 3);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn find_and_replace_covers_text_captions_notes_and_typed_cells_only() {
    let mut s = memo();
    // A footnote that mentions the board.
    let block = s.unfilled_prompts()[0].0;
    s.type_text(block, StyledText::plain("Board note."), 0);
    s.insert_note(block, 5, "Approved by the Board in November.");
    let hits = s.find("board", false);
    let places: Vec<&str> = hits.iter().map(|h| h.place.as_str()).collect();
    assert!(places.contains(&"Paragraph 1"), "title: {places:?}");
    assert!(places.contains(&"Memo B1"), "typed cell: {places:?}");
    assert!(places.contains(&"Paragraph 2"), "text and footnote: {places:?}");
    assert_eq!(hits.iter().find(|h| h.place == "Paragraph 2").unwrap().count, 2);
    assert!(s.find("board", true).is_empty(), "match case");
    assert!(s.find("2285", false).is_empty() && s.find("SUM", false).is_empty(), "no values or formulas");

    let n = s.replace_all("board", "Council", false);
    assert_eq!(n, hits.iter().map(|h| h.count).sum::<usize>());
    assert!(s.find("board", false).is_empty());
    let memo = s.doc.tables.values().find(|t| t.name == "Memo").unwrap();
    assert_eq!(memo.cell(memo.rows[0], memo.columns[1].id).unwrap().input, CellInput::Text("Council of Directors".into()));
    let note = s.doc.blocks.iter().find_map(|b| match &b.kind {
        BlockKind::Paragraph { para } => para.runs.iter().find_map(|r| match r {
            Run::Note { text } => Some(text.clone()),
            _ => None,
        }),
        _ => None,
    });
    assert_eq!(note.as_deref(), Some("Approved by the Council in November."));
    s.undo();
    assert_eq!(s.find("board", false).len(), hits.len(), "one undo step");
}
