//! P8-S7: word, line and document keys, double and triple click, drag and drop and the context menu on the page.
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::{Block, BlockKind, DocPos, DocRange, Document, Paragraph};

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

const FIRST: &str = "Liquidity stayed steady this month.";

/// A short first paragraph, then long ones that run over several pages.
fn doc() -> Document {
    let mut doc = Document::new("t");
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(FIRST) } });
    for i in 0..10 {
        let id = doc.ids.block();
        let text = format!("Part {i} ") + &"the deposit base grew while advances held their level ".repeat(14);
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(text) } });
    }
    doc
}

fn harness() -> Harness<'static, LedgerApp> {
    let app = LedgerApp::new(Session::with_document(doc()), Box::new(NoPicker));
    let mut h = Harness::builder().with_size([1400.0, 900.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.state_mut().preview.open = true;
    h.step();
    let end = Instant::now() + Duration::from_secs(60);
    while h.state().preview.page_count() == 0 {
        assert!(Instant::now() < end, "no pages");
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
    h
}

fn press(h: &mut Harness<'_, LedgerApp>, pos: egui::Pos2, pressed: bool) {
    h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
}

/// Click into the first paragraph (which gives the page view the keyboard), then put the caret at `at`.
fn focus_at(h: &mut Harness<'_, LedgerApp>, sel: DocRange) {
    // Near the left of the line: the page runs under the pane's scroll bar on the right.
    let r = h.get_by_label(FIRST).rect();
    let pos = r.left_center() + egui::vec2(12.0, 0.0);
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    press(h, pos, true);
    h.step();
    press(h, pos, false);
    h.step();
    assert!(h.state().preview.caret().is_some(), "the click put a caret on the page");
    h.state_mut().preview.set_selection(Some(sel));
    h.step();
}

fn key(h: &mut Harness<'_, LedgerApp>, key: egui::Key, modifiers: egui::Modifiers) {
    h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.step();
}

fn block(h: &Harness<'_, LedgerApp>, i: usize) -> ledger_model::BlockId {
    h.state().session.doc.blocks[i].id
}

fn text(h: &Harness<'_, LedgerApp>, i: usize) -> String {
    h.state().session.text_block(block(h, i)).unwrap().text.text
}

fn sel(h: &Harness<'_, LedgerApp>) -> DocRange {
    h.state().preview.selection().expect("a selection")
}

fn at(h: &Harness<'_, LedgerApp>, i: usize, o: usize) -> DocPos {
    DocPos::new(block(h, i), o)
}

/// Click into the page, then select block `i` from offset `a` to `b`.
fn focus(h: &mut Harness<'_, LedgerApp>, i: usize, a: usize, b: usize) {
    let (x, y) = (at(h, i, a), at(h, i, b));
    focus_at(h, DocRange::new(x, y));
}

const CTRL: egui::Modifiers = egui::Modifiers::COMMAND;
const CTRL_SHIFT: egui::Modifiers = egui::Modifiers { shift: true, ..egui::Modifiers::COMMAND };

#[test]
fn ctrl_arrows_move_and_select_by_word_and_ctrl_backspace_deletes_one() {
    let mut h = harness();
    focus(&mut h, 0, 0, 0);
    key(&mut h, egui::Key::ArrowRight, CTRL);
    assert_eq!(sel(&h), DocRange::caret(at(&h, 0, 10)), "past Liquidity and its space");
    key(&mut h, egui::Key::ArrowRight, CTRL_SHIFT);
    assert_eq!(sel(&h), DocRange::new(at(&h, 0, 10), at(&h, 0, 17)), "extends over stayed and its space");
    key(&mut h, egui::Key::ArrowLeft, CTRL);
    assert_eq!(sel(&h), DocRange::caret(at(&h, 0, 10)), "Ctrl+Left leaves the selection and goes back a word from the focus");
    key(&mut h, egui::Key::Backspace, CTRL);
    assert_eq!(text(&h, 0), "stayed steady this month.");
    assert_eq!(sel(&h), DocRange::caret(at(&h, 0, 0)));
    // One undo step for the word.
    h.state_mut().session.undo();
    assert_eq!(text(&h, 0), FIRST);
}

#[test]
fn home_end_and_ctrl_home_end() {
    let mut h = harness();
    focus(&mut h, 0, 12, 12);
    key(&mut h, egui::Key::End, egui::Modifiers::NONE);
    assert_eq!(sel(&h), DocRange::caret(at(&h, 0, FIRST.len())));
    key(&mut h, egui::Key::Home, egui::Modifiers::NONE);
    assert_eq!(sel(&h), DocRange::caret(at(&h, 0, 0)));
    // In a paragraph that wraps, End stops at the end of the first line only.
    let p = at(&h, 1, 3);
    h.state_mut().preview.set_selection(Some(DocRange::caret(p)));
    h.step();
    key(&mut h, egui::Key::End, egui::Modifiers::NONE);
    let end = sel(&h).focus.offset;
    assert!(end > 10 && end < 200, "end of the first line, not of the paragraph: {end}");
    key(&mut h, egui::Key::Home, egui::Modifiers::SHIFT);
    assert_eq!(sel(&h), DocRange::new(at(&h, 1, end), at(&h, 1, 0)), "Shift+Home selects back to the line start");
    key(&mut h, egui::Key::End, CTRL);
    let last = h.state().session.doc.blocks.len() - 1;
    let len = text(&h, last).chars().count();
    assert_eq!(sel(&h), DocRange::caret(at(&h, last, len)));
    key(&mut h, egui::Key::Home, CTRL);
    assert_eq!(sel(&h), DocRange::caret(at(&h, 0, 0)));
}

#[test]
fn ctrl_a_selects_everything_and_typing_replaces_it() {
    let mut h = harness();
    focus(&mut h, 0, 3, 3);
    key(&mut h, egui::Key::A, CTRL);
    let last = h.state().session.doc.blocks.len() - 1;
    let end = text(&h, last).chars().count();
    assert_eq!(sel(&h), DocRange::new(at(&h, 0, 0), at(&h, last, end)));
    h.event(egui::Event::Text("X".into()));
    h.step();
    assert_eq!(h.state().session.doc.blocks.len(), 1);
    assert_eq!(text(&h, 0), "X");
}

fn click_n(h: &mut Harness<'_, LedgerApp>, pos: egui::Pos2, n: usize) {
    // Frames are slow in a debug build: allow the clicks more time.
    h.ctx.options_mut(|o| o.input_options.max_double_click_delay = 30.0);
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    for _ in 0..n {
        press(h, pos, true);
        h.step();
        press(h, pos, false);
        h.step();
    }
}

#[test]
fn double_click_selects_a_word_and_triple_click_the_paragraph() {
    let mut h = harness();
    let r = h.get_by_label(FIRST).rect();
    let pos = r.left_center() + egui::vec2(12.0, 0.0);
    click_n(&mut h, pos, 2);
    assert_eq!(sel(&h), DocRange::new(at(&h, 0, 0), at(&h, 0, 9)), "Liquidity");
    click_n(&mut h, pos, 1);
    assert_eq!(sel(&h), DocRange::new(at(&h, 0, 0), at(&h, 0, FIRST.len())), "the third click takes the paragraph");
}

#[test]
fn dragging_selected_text_moves_it_and_one_undo_puts_it_back() {
    let mut h = harness();
    let r = h.get_by_label(FIRST).rect();
    let from = r.left_center() + egui::vec2(12.0, 0.0);
    let to = egui::pos2(r.right() - 1.0, r.center().y);
    focus(&mut h, 0, 0, 9);
    h.event(egui::Event::PointerMoved(from));
    h.step();
    press(&mut h, from, true);
    h.step();
    for i in 1..=6 {
        h.event(egui::Event::PointerMoved(from + (to - from) * (i as f32 / 6.0)));
        h.step();
    }
    press(&mut h, to, false);
    h.step();
    assert_eq!(text(&h, 0), format!("{}Liquidity", &FIRST[9..]));
    let s = sel(&h);
    assert_eq!((s.anchor.offset, s.focus.offset), (FIRST.len() - 9, FIRST.len()), "the moved word stays selected");
    assert!(h.state_mut().session.undo());
    assert_eq!(text(&h, 0), FIRST, "one undo for the whole move");
}

#[test]
fn the_context_menu_selects_all_and_cuts() {
    let mut h = harness();
    let r = h.get_by_label(FIRST).rect();
    let pos = r.left_center() + egui::vec2(12.0, 0.0);
    focus(&mut h, 0, 0, 9);
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: true, modifiers: egui::Modifiers::NONE });
    h.step();
    h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE });
    h.step();
    h.step();
    h.get_by_label("Cut").click();
    h.step();
    h.step();
    assert_eq!(text(&h, 0), &FIRST[9..], "Cut took the selected word");
    // Again, now for Select all.
    h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: true, modifiers: egui::Modifiers::NONE });
    h.step();
    h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE });
    h.step();
    h.step();
    h.get_by_label("Select all").click();
    h.step();
    h.step();
    let last = h.state().session.doc.blocks.len() - 1;
    assert_eq!(sel(&h).anchor, at(&h, 0, 0));
    assert_eq!(sel(&h).focus.block, block(&h, last));
}

#[test]
fn dragging_past_the_bottom_edge_scrolls_and_keeps_selecting() {
    let mut h = harness();
    let r = h.get_by_label(FIRST).rect();
    let a = r.left_center() + egui::vec2(2.0, 0.0);
    h.event(egui::Event::PointerMoved(a));
    h.step();
    press(&mut h, a, true);
    h.step();
    // Down to the very bottom of the window, then hold there.
    let b = egui::pos2(a.x + 30.0, 895.0);
    for i in 1..=5 {
        h.event(egui::Event::PointerMoved(a + (b - a) * (i as f32 / 5.0)));
        h.step();
    }
    let first_focus = sel(&h).focus.block;
    for _ in 0..60 {
        h.step();
    }
    press(&mut h, b, false);
    h.step();
    let s = sel(&h);
    let index = |h: &Harness<'_, LedgerApp>, b| h.state().session.doc.block_index(b).unwrap();
    assert!(index(&h, s.focus.block) > index(&h, first_focus), "the selection grew while the page scrolled");
    assert_eq!(s.anchor.block, block(&h, 0), "the anchor stays where the drag began");
}
