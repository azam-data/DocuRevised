//! P8-S5: styling, alignment and input-method text on the page, through the real window.
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::{Alignment, Block, BlockKind, DocPos, DocRange, Document, Paragraph};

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

fn doc() -> Document {
    let mut doc = Document::new("t");
    for t in [FIRST, "Advances held their level.", "Deposits grew."] {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(t) } });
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

/// Click into the first paragraph (the page view gets the keyboard), then set the selection.
fn focus_at(h: &mut Harness<'_, LedgerApp>, sel: DocRange) {
    let r = h.get_by_label(FIRST).rect();
    let pos = r.left_center() + egui::vec2(12.0, 0.0);
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    press(h, pos, true);
    h.step();
    press(h, pos, false);
    h.step();
    h.state_mut().preview.set_selection(Some(sel));
    h.step();
}

fn shortcut(h: &mut Harness<'_, LedgerApp>, key: egui::Key) {
    h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    h.step();
}

fn block(h: &Harness<'_, LedgerApp>, i: usize) -> ledger_model::BlockId {
    h.state().session.doc.blocks[i].id
}

fn bold(h: &Harness<'_, LedgerApp>, i: usize) -> Vec<bool> {
    h.state().session.text_block(block(h, i)).unwrap().text.attrs.iter().map(|a| a.style.bold).collect()
}

fn text(h: &Harness<'_, LedgerApp>, i: usize) -> String {
    h.state().session.text_block(block(h, i)).unwrap().text.text
}

#[test]
fn ctrl_b_on_a_selection_bolds_it_and_ctrl_z_takes_it_back() {
    let mut h = harness();
    let b0 = block(&h, 0);
    focus_at(&mut h, DocRange::new(DocPos::new(b0, 0), DocPos::new(b0, 9)));
    shortcut(&mut h, egui::Key::B);
    let on = bold(&h, 0);
    assert!(on[..9].iter().all(|b| *b) && !on[9]);
    assert!(h.state().preview.selection().unwrap().anchor != h.state().preview.selection().unwrap().focus, "selection kept");
    shortcut(&mut h, egui::Key::Z);
    assert!(bold(&h, 0).iter().all(|b| !*b));
}

#[test]
fn ctrl_b_at_a_caret_styles_the_next_typed_text_only() {
    let mut h = harness();
    let b0 = block(&h, 0);
    focus_at(&mut h, DocRange::caret(DocPos::new(b0, 0)));
    shortcut(&mut h, egui::Key::B);
    h.event(egui::Event::Text("Net ".into()));
    h.step();
    assert_eq!(text(&h, 0), format!("Net {FIRST}"));
    let on = bold(&h, 0);
    assert!(on[..4].iter().all(|b| *b), "typed text is bold");
    assert!(on[4..].iter().all(|b| !*b), "the old text is not");
}

#[test]
fn alignment_applies_to_every_paragraph_selected() {
    let mut h = harness();
    let (b0, b1) = (block(&h, 0), block(&h, 1));
    focus_at(&mut h, DocRange::new(DocPos::new(b0, 3), DocPos::new(b1, 2)));
    shortcut(&mut h, egui::Key::E);
    let align = |h: &Harness<'_, LedgerApp>, i: usize| match &h.state().session.doc.blocks[i].kind {
        BlockKind::Paragraph { para } => para.align,
        _ => unreachable!(),
    };
    assert_eq!((align(&h, 0), align(&h, 1), align(&h, 2)), (Alignment::Center, Alignment::Center, Alignment::Left));
}

#[test]
fn input_method_text_shows_while_composing_and_goes_in_on_commit() {
    let mut h = harness();
    let b0 = block(&h, 0);
    focus_at(&mut h, DocRange::caret(DocPos::new(b0, 0)));
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit { text: "ne".into(), active_range_chars: None }));
    h.step();
    assert_eq!(h.state().preview.composing(), "ne");
    assert_eq!(text(&h, 0), FIRST, "composing does not touch the document");
    assert!(h.output().platform_output.ime.is_some(), "the caret place is reported to the system");
    h.event(egui::Event::Ime(egui::ImeEvent::Commit("né".into())));
    h.step();
    assert_eq!(h.state().preview.composing(), "");
    assert_eq!(text(&h, 0), format!("né{FIRST}"));
    assert_eq!(h.state().preview.selection().unwrap(), DocRange::caret(DocPos::new(b0, 2)));
    assert!(h.state_mut().session.undo());
    assert_eq!(text(&h, 0), FIRST);
}
