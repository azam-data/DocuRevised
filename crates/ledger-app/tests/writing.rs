//! P1-S3: writing in the editor, driven through the real window with egui_kittest.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::{BlockType, Caret, FilePicker, LedgerApp, Session};
use ledger_model::{Alignment, BlockKind, Run, TextStyle};

#[derive(Clone, Default)]
struct FakePicker(Rc<RefCell<VecDeque<PathBuf>>>);

impl FilePicker for FakePicker {
    fn pick_open(&mut self) -> Option<PathBuf> {
        self.0.borrow_mut().pop_front()
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<PathBuf> {
        self.0.borrow_mut().pop_front()
    }
}

fn harness() -> (Harness<'static, LedgerApp>, FakePicker) {
    let picker = FakePicker::default();
    let app = LedgerApp::new(Session::default(), Box::new(picker.clone()));
    let mut h =
        Harness::builder().with_size([1000.0, 800.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    (h, picker)
}

fn typ(h: &mut Harness<'_, LedgerApp>, text: &str) {
    // One event per word, as a fast typist's keystrokes arrive.
    for piece in text.split_inclusive(' ') {
        h.event(Event::Text(piece.into()));
        h.run();
    }
}

fn key(h: &mut Harness<'_, LedgerApp>, k: Key) {
    h.key_press(k);
    h.run();
}

fn chord(h: &mut Harness<'_, LedgerApp>, m: Modifiers, k: Key) {
    h.key_press_modifiers(m, k);
    h.run();
}

/// Each block as (kind, plain text).
fn outline(h: &Harness<'_, LedgerApp>) -> Vec<(String, String)> {
    h.state()
        .session
        .doc
        .blocks
        .iter()
        .map(|b| {
            let text = |p: &ledger_model::Paragraph| {
                p.runs
                    .iter()
                    .map(|r| match r {
                        Run::Text { text, .. } => text.clone(),
                        Run::Field { .. } | Run::Ref { .. } | Run::Note { .. } => "#".into(),
                    })
                    .collect::<String>()
            };
            match &b.kind {
                BlockKind::Paragraph { para } => ("p".into(), text(para)),
                BlockKind::Heading { level, para } => (format!("h{level}"), text(para)),
                BlockKind::PageBreak => ("break".into(), String::new()),
                _ => ("other".into(), String::new()),
            }
        })
        .collect()
}

fn o(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn typing_into_an_empty_document_and_enter_starts_a_new_paragraph() {
    let (mut h, _) = harness();
    assert!(h.query_by_label("Start writing here").is_some());
    typ(&mut h, "Dear Board,");
    key(&mut h, Key::Enter);
    typ(&mut h, "Deposits grew.");
    assert_eq!(outline(&h), o(&[("p", "Dear Board,"), ("p", "Deposits grew.")]));
    assert!(h.state().session.is_dirty());
}

#[test]
fn undo_goes_back_a_word_at_a_time() {
    let (mut h, _) = harness();
    typ(&mut h, "one two three");
    assert_eq!(outline(&h), o(&[("p", "one two three")]));
    chord(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(outline(&h), o(&[("p", "one two ")]));
    chord(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(outline(&h), o(&[("p", "one ")]));
    chord(&mut h, Modifiers::COMMAND, Key::Y);
    assert_eq!(outline(&h), o(&[("p", "one two ")]));
    // Typing goes on where the caret was.
    typ(&mut h, "four");
    assert_eq!(outline(&h), o(&[("p", "one two four")]));
}

#[test]
fn headings_from_the_keyboard_and_enter_after_a_heading_gives_a_paragraph() {
    let (mut h, _) = harness();
    typ(&mut h, "Liquidity");
    chord(&mut h, Modifiers::COMMAND | Modifiers::ALT, Key::Num1);
    key(&mut h, Key::Enter);
    typ(&mut h, "Body text.");
    assert_eq!(outline(&h), o(&[("h1", "Liquidity"), ("p", "Body text.")]));
    chord(&mut h, Modifiers::COMMAND | Modifiers::ALT, Key::Num2);
    assert_eq!(outline(&h)[1].0, "h2");
    chord(&mut h, Modifiers::COMMAND | Modifiers::ALT, Key::Num0);
    assert_eq!(outline(&h)[1].0, "p");
}

#[test]
fn bold_italic_and_underline_apply_to_what_is_typed_next() {
    let (mut h, _) = harness();
    typ(&mut h, "Total ");
    chord(&mut h, Modifiers::COMMAND, Key::B);
    typ(&mut h, "deposits");
    chord(&mut h, Modifiers::COMMAND, Key::B);
    chord(&mut h, Modifiers::COMMAND, Key::I);
    typ(&mut h, " rose");
    let BlockKind::Paragraph { para } = &h.state().session.doc.blocks[0].kind else { panic!() };
    let plain = TextStyle::default();
    let bold = TextStyle { bold: true, ..plain };
    let italic = TextStyle { italic: true, ..plain };
    assert_eq!(
        para.runs,
        vec![
            Run::Text { text: "Total ".into(), style: plain },
            Run::Text { text: "deposits".into(), style: bold },
            Run::Text { text: " rose".into(), style: italic },
        ]
    );
}

#[test]
fn bold_on_a_selection_and_the_toolbar_buttons() {
    let (mut h, _) = harness();
    typ(&mut h, "Net profit");
    // Select "profit" with Shift+Left six times.
    for _ in 0..6 {
        chord(&mut h, Modifiers::SHIFT, Key::ArrowLeft);
    }
    h.get_by_label("B").click();
    h.run();
    h.get_by_label("U").click();
    h.run();
    let BlockKind::Paragraph { para } = &h.state().session.doc.blocks[0].kind else { panic!() };
    let style = TextStyle { bold: true, underline: true, ..Default::default() };
    assert_eq!(para.runs[1], Run::Text { text: "profit".into(), style });
    // The selection survives the clicks: B again turns bold off for it.
    h.get_by_label("B").click();
    h.run();
    let BlockKind::Paragraph { para } = &h.state().session.doc.blocks[0].kind else { panic!() };
    assert_eq!(
        para.runs[1],
        Run::Text { text: "profit".into(), style: TextStyle { underline: true, ..Default::default() } }
    );
}

#[test]
fn alignment_from_toolbar_and_keyboard() {
    let (mut h, _) = harness();
    typ(&mut h, "Centred title");
    h.get_by_label("Center").click();
    h.run();
    let align = |h: &Harness<'_, LedgerApp>| match &h.state().session.doc.blocks[0].kind {
        BlockKind::Paragraph { para } => para.align,
        _ => panic!(),
    };
    assert_eq!(align(&h), Alignment::Center);
    chord(&mut h, Modifiers::COMMAND, Key::R);
    assert_eq!(align(&h), Alignment::Right);
    chord(&mut h, Modifiers::COMMAND, Key::J);
    assert_eq!(align(&h), Alignment::Justify);
    chord(&mut h, Modifiers::COMMAND, Key::L);
    assert_eq!(align(&h), Alignment::Left);
}

#[test]
fn page_break_splits_at_the_caret_and_backspace_removes_it() {
    let (mut h, _) = harness();
    typ(&mut h, "page one page two");
    for _ in 0.."page two".len() {
        key(&mut h, Key::ArrowLeft);
    }
    chord(&mut h, Modifiers::COMMAND, Key::Enter);
    assert_eq!(outline(&h), o(&[("p", "page one "), ("break", ""), ("p", "page two")]));
    typ(&mut h, ">");
    assert_eq!(outline(&h)[2].1, ">page two", "caret is at the start of the part after the break");
    key(&mut h, Key::ArrowLeft);
    key(&mut h, Key::Backspace);
    assert_eq!(outline(&h), o(&[("p", "page one "), ("p", ">page two")]));
    key(&mut h, Key::Backspace);
    assert_eq!(outline(&h), o(&[("p", "page one >page two")]), "joined to the paragraph above");
    typ(&mut h, "|");
    assert_eq!(outline(&h)[0].1, "page one |>page two", "caret at the join");
}

#[test]
fn delete_at_the_end_joins_the_next_block() {
    let (mut h, _) = harness();
    typ(&mut h, "ab");
    key(&mut h, Key::Enter);
    typ(&mut h, "cd");
    key(&mut h, Key::ArrowUp);
    key(&mut h, Key::End);
    key(&mut h, Key::Delete);
    assert_eq!(outline(&h), o(&[("p", "abcd")]));
}

#[test]
fn arrow_keys_move_between_blocks() {
    let (mut h, _) = harness();
    typ(&mut h, "first");
    key(&mut h, Key::Enter);
    typ(&mut h, "second");
    key(&mut h, Key::ArrowUp);
    typ(&mut h, "!");
    assert_eq!(outline(&h), o(&[("p", "first!"), ("p", "second")]), "up goes to the end of the block above");
    key(&mut h, Key::ArrowDown);
    typ(&mut h, "^");
    assert_eq!(outline(&h)[1].1, "^second", "down goes to the start of the block below");
    key(&mut h, Key::ArrowLeft);
    key(&mut h, Key::ArrowLeft);
    typ(&mut h, "?");
    assert_eq!(outline(&h)[0].1, "first!?", "left at the start goes to the end above");
}

#[test]
fn page_break_block_can_be_selected_moved_and_deleted() {
    let (mut h, _) = harness();
    typ(&mut h, "a");
    key(&mut h, Key::Enter);
    typ(&mut h, "b");
    chord(&mut h, Modifiers::COMMAND, Key::Enter);
    typ(&mut h, "c");
    assert_eq!(outline(&h), o(&[("p", "a"), ("p", "b"), ("break", ""), ("p", "c")]));
    h.get_by_label("Page break block").click();
    h.run();
    assert!(matches!(h.state().editor.current, Some(Caret::Block(_))));
    chord(&mut h, Modifiers::ALT | Modifiers::SHIFT, Key::ArrowUp);
    assert_eq!(outline(&h), o(&[("p", "a"), ("break", ""), ("p", "b"), ("p", "c")]));
    key(&mut h, Key::Delete);
    assert_eq!(outline(&h), o(&[("p", "a"), ("p", "b"), ("p", "c")]));
    // The caret is in the block that took its place.
    typ(&mut h, "+");
    assert_eq!(outline(&h)[1].1, "+b");
    // Move a text block down with the toolbar.
    h.get_by_label("Move down").click();
    h.run();
    assert_eq!(outline(&h), o(&[("p", "a"), ("p", "c"), ("p", "+b")]));
}

#[test]
fn pasting_several_lines_makes_several_paragraphs_in_one_undo_step() {
    let (mut h, _) = harness();
    typ(&mut h, "start ");
    h.event(Event::Paste("line one\r\nline two\nline three".into()));
    h.run();
    assert_eq!(outline(&h), o(&[("p", "start line one"), ("p", "line two"), ("p", "line three")]));
    typ(&mut h, "!");
    assert_eq!(outline(&h)[2].1, "line three!");
    chord(&mut h, Modifiers::COMMAND, Key::Z);
    chord(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(outline(&h), o(&[("p", "start ")]));
}

/// The P1-S3 acceptance test: a two-page memo is written, saved, reopened, and
/// undone step by step back to an empty document.
#[test]
fn a_two_page_memo_is_written_saved_reopened_and_undone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("memo.ldg");
    let (mut h, picker) = harness();

    typ(&mut h, "Board memo: liquidity position");
    chord(&mut h, Modifiers::COMMAND | Modifiers::ALT, Key::Num1);
    chord(&mut h, Modifiers::COMMAND, Key::E);
    key(&mut h, Key::Enter);
    typ(&mut h, "This memo reports the liquidity position for the month. All figures are made up.");
    for section in 1..=3 {
        key(&mut h, Key::Enter);
        typ(&mut h, &format!("Section {section}"));
        chord(&mut h, Modifiers::COMMAND | Modifiers::ALT, Key::Num2);
        for p in 1..=3 {
            key(&mut h, Key::Enter);
            typ(&mut h, &format!("Paragraph {p} of section {section}. "));
            chord(&mut h, Modifiers::COMMAND, Key::B);
            typ(&mut h, "Key point.");
            chord(&mut h, Modifiers::COMMAND, Key::B);
            typ(&mut h, " Further detail follows here.");
        }
        if section == 1 {
            chord(&mut h, Modifiers::COMMAND, Key::Enter);
            typ(&mut h, "Page two starts here.");
        }
    }
    let blocks = &h.state().session.doc.blocks;
    assert_eq!(blocks.len(), 16);
    assert_eq!(blocks.iter().filter(|b| b.kind == BlockKind::PageBreak).count(), 1);
    let Some(tb) = h.state().session.text_block(blocks[0].id) else { panic!() };
    assert_eq!((tb.kind, tb.align), (BlockType::Heading(1), Alignment::Center));
    let Some(tb) = h.state().session.text_block(blocks[3].id) else { panic!() };
    assert_eq!(tb.text.to_runs().len(), 3, "plain, bold, plain");

    picker.0.borrow_mut().push_back(path.clone());
    chord(&mut h, Modifiers::COMMAND, Key::S);
    assert!(!h.state().session.is_dirty());
    let written = h.state().session.doc.clone();

    // Undo step by step: every step changes something, and the end is the empty document.
    let mut steps = 0;
    let mut last = written.clone();
    while h.state().session.can_undo() {
        chord(&mut h, Modifiers::COMMAND, Key::Z);
        let now = h.state().session.doc.clone();
        assert_ne!(now.blocks, last.blocks, "undo step {steps} changed the document");
        last = now;
        steps += 1;
    }
    assert!(h.state().session.doc.blocks.is_empty(), "back to the empty document");
    assert!(steps > 40 && steps < 200, "about one step per word or command, got {steps}");
    // And all the way forward again, which matches the saved file.
    while h.state().session.can_redo() {
        chord(&mut h, Modifiers::COMMAND, Key::Y);
    }
    assert_eq!(h.state().session.doc.blocks, written.blocks);
    assert!(!h.state().session.is_dirty(), "redone back to the saved state");

    chord(&mut h, Modifiers::COMMAND, Key::N);
    assert!(h.state().session.doc.blocks.is_empty());
    picker.0.borrow_mut().push_back(path.clone());
    chord(&mut h, Modifiers::COMMAND, Key::O);
    assert_eq!(h.state().session.doc, written, "reopened exactly");
}
