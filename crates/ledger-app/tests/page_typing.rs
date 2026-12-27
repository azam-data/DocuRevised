//! P8-S4: typing, selecting and the clipboard on the page, through the real window.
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

fn settle(h: &mut Harness<'_, LedgerApp>) {
    let end = Instant::now() + Duration::from_secs(60);
    // A change made outside a frame is only sent to the page worker by the next one.
    h.step();
    while !h.state().preview.is_current() {
        assert!(Instant::now() < end, "never caught up");
        std::thread::sleep(Duration::from_millis(30));
        h.step();
    }
    h.step();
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

fn key(h: &mut Harness<'_, LedgerApp>, key: egui::Key, shift: bool) {
    let modifiers = if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
    h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.step();
}

fn block(h: &Harness<'_, LedgerApp>, i: usize) -> ledger_model::BlockId {
    h.state().session.doc.blocks[i].id
}

fn text(h: &Harness<'_, LedgerApp>, i: usize) -> String {
    h.state().session.text_block(block(h, i)).unwrap().text.text
}

#[test]
fn page_text_is_readable_by_screen_readers() {
    let h = harness();
    let node = h.get_by_label(FIRST);
    assert!(node.rect().width() > 50.0, "the node sits where the text is drawn");
}

#[test]
fn shift_arrows_select_and_typing_replaces_the_selection() {
    let mut h = harness();
    let b0 = block(&h, 0);
    focus_at(&mut h, DocRange::caret(DocPos::new(b0, 0)));
    for _ in 0..9 {
        key(&mut h, egui::Key::ArrowRight, true);
    }
    let sel = h.state().preview.selection().unwrap();
    assert_eq!(sel, DocRange::new(DocPos::new(b0, 0), DocPos::new(b0, 9)));
    h.event(egui::Event::Text("Cash".into()));
    h.step();
    assert_eq!(text(&h, 0), FIRST.replacen("Liquidity", "Cash", 1));
    assert!(h.state().preview.selection().unwrap().is_collapsed());
    settle(&mut h);
}

#[test]
fn cut_and_paste_move_text_and_undo_in_steps() {
    let mut h = harness();
    let b0 = block(&h, 0);
    focus_at(&mut h, DocRange::new(DocPos::new(b0, 0), DocPos::new(b0, 10)));
    h.event(egui::Event::Cut);
    h.step();
    assert_eq!(text(&h, 0), "stayed steady this month.");
    let end = FIRST.len() - 10;
    h.state_mut().preview.set_selection(Some(DocRange::caret(DocPos::new(b0, end))));
    h.step();
    // The system clipboard still holds what Ledger put there: its own copy is pasted.
    h.event(egui::Event::Paste("Liquidity ".into()));
    h.step();
    assert_eq!(text(&h, 0), "stayed steady this month.Liquidity ");
    assert!(h.state_mut().session.undo());
    assert!(h.state_mut().session.undo());
    assert_eq!(text(&h, 0), FIRST);
}

#[test]
fn a_burst_of_keys_is_never_dropped_while_pages_are_laid_out() {
    let mut h = harness();
    let b0 = block(&h, 0);
    focus_at(&mut h, DocRange::caret(DocPos::new(b0, 0)));
    let typed = "fast typing reaches the model ";
    // Several characters a frame, and frames far quicker than a layout.
    for chunk in typed.as_bytes().chunks(3) {
        for c in chunk {
            h.event(egui::Event::Text((*c as char).to_string()));
        }
        h.step();
    }
    assert_eq!(text(&h, 0), format!("{typed}{FIRST}"));
    assert_eq!(h.state().preview.caret().unwrap().offset, typed.chars().count());
    settle(&mut h);
    assert!(h.state().preview.error().is_none());
}

#[test]
fn down_moves_by_line_and_shift_down_selects_across_a_page_break() {
    let mut h = harness();
    settle(&mut h);
    let b1 = block(&h, 1);
    focus_at(&mut h, DocRange::caret(DocPos::new(b1, 5)));
    key(&mut h, egui::Key::ArrowDown, false);
    let c = h.state().preview.caret().unwrap();
    assert_eq!(c.block, b1);
    assert!(c.offset > 40, "one line further: offset {}", c.offset);
    // Shift+Down until the selection reaches page 2.
    let pages_before = h.state().preview.page_count();
    assert!(pages_before >= 2);
    let start = DocPos::new(b1, 5);
    h.state_mut().preview.set_selection(Some(DocRange::caret(start)));
    h.step();
    for _ in 0..80 {
        key(&mut h, egui::Key::ArrowDown, true);
    }
    let sel = h.state().preview.selection().unwrap();
    assert_eq!(sel.anchor, start);
    let doc = &h.state().session.doc;
    let far = doc.block_index(sel.focus.block).unwrap();
    assert!(far >= 5, "the selection runs over several paragraphs and pages (to block {far})");
    // Delete it: the two ends join.
    let tail = h.state().session.text_block(sel.focus.block).unwrap().text.text.chars().skip(sel.focus.offset).collect::<String>();
    key(&mut h, egui::Key::Delete, false);
    assert_eq!(text(&h, 1), format!("Part {tail}"));
    settle(&mut h);
}

#[test]
fn dragging_selects_and_shift_click_extends() {
    let mut h = harness();
    let r = h.get_by_label(FIRST).rect();
    let (a, b) = (r.left_center() + egui::vec2(2.0, 0.0), r.left_center() + egui::vec2(80.0, 0.0));
    h.event(egui::Event::PointerMoved(a));
    h.step();
    press(&mut h, a, true);
    h.step();
    for i in 1..=5 {
        h.event(egui::Event::PointerMoved(a + (b - a) * (i as f32 / 5.0)));
        h.step();
    }
    press(&mut h, b, false);
    h.step();
    let sel = h.state().preview.selection().expect("a selection");
    assert!(!sel.is_collapsed());
    assert_eq!(sel.anchor.offset, 0);
    assert!(sel.focus.offset > 5 && sel.focus.offset < FIRST.len());
}


/// P9-S1: Shift+Enter breaks the line inside the paragraph; Ctrl+Shift+Space is a non-breaking space.
#[test]
fn shift_enter_is_a_line_break_and_ctrl_shift_space_a_non_breaking_space() {
    let mut h = harness();
    let b0 = block(&h, 0);
    let n = h.state().session.doc.blocks.len();
    focus_at(&mut h, DocRange::caret(DocPos::new(b0, 9)));
    key(&mut h, egui::Key::Enter, true);
    let modifiers = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    h.event(egui::Event::Key { key: egui::Key::Space, physical_key: None, pressed: true, repeat: false, modifiers });
    h.step();
    assert_eq!(h.state().session.doc.blocks.len(), n, "still one paragraph");
    assert_eq!(text(&h, 0), FIRST.replacen("Liquidity", "Liquidity\u{2028}\u{a0}", 1));
    settle(&mut h);
}

/// P9-S2: Tab and Shift+Tab in a list item change its level on the page.
#[test]
fn tab_in_a_list_item_changes_its_level() {
    let mut h = harness();
    let b0 = block(&h, 0);
    h.state_mut().session.toggle_list(&[b0], ledger_model::ListKind::Bullet);
    settle(&mut h);
    focus_at(&mut h, DocRange::caret(DocPos::new(b0, 3)));
    // Tab is taken from keyboard focus only once the caret's block is known to be a list item:
    // a frame after the page has the keyboard.
    settle(&mut h);
    h.step();
    assert!(h.state().preview.caret().is_some());
    key(&mut h, egui::Key::Tab, false);
    assert_eq!(h.state().session.list_item(b0).unwrap().level, 1);
    // Wait for the new layout too: under load the second key can come before it.
    settle(&mut h);
    key(&mut h, egui::Key::Tab, true);
    assert_eq!(h.state().session.list_item(b0).unwrap().level, 0);
    assert_eq!(text(&h, 0), FIRST, "no tab character typed");
    settle(&mut h);
}
