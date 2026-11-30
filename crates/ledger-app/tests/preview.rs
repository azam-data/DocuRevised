//! P4-S2: the preview pane through the real window.
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::sample;

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn wait_for_pages(h: &mut Harness<'_, LedgerApp>) {
    let end = Instant::now() + Duration::from_secs(60);
    while h.state().preview.page_count() == 0 {
        assert!(Instant::now() < end, "preview never produced pages");
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
}

fn harness() -> Harness<'static, LedgerApp> {
    let app = LedgerApp::new(Session::with_document(sample::document()), Box::new(NoPicker));
    let mut h = Harness::builder().with_size([1400.0, 900.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.state_mut().preview.open = true;
    h.step();
    h
}

#[test]
fn preview_shows_pages_and_click_selects_a_block() {
    let mut h = harness();
    wait_for_pages(&mut h);
    assert!(h.state().preview.error().is_none());
    let r = h.get_by_label("Preview page 1").rect();
    let pos = r.min + egui::vec2(40.0, 150.0);
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    for _ in 0..4 {
        h.step();
    }
    let hit = h.state().preview.last_jump.expect("click jumped to a block");
    assert!(h.state().session.doc.block_index(hit).is_some());
    assert!(h.state().editor.current.is_some(), "editor put the caret there");
}

#[test]
fn editing_recompiles_after_the_pause() {
    let mut h = harness();
    wait_for_pages(&mut h);
    assert!(h.state().preview.is_current());
    let first = h.state().session.doc.blocks[0].id;
    let mut before = h.state().session.doc.clone();
    let _ = &mut before;
    h.state_mut().session.type_text(first, ledger_app::rich::StyledText::plain("Changed title"), 5);
    h.step();
    assert!(!h.state().preview.is_current(), "stale until the pause is over");
    let end = Instant::now() + Duration::from_secs(60);
    while !h.state().preview.is_current() {
        assert!(Instant::now() < end, "never caught up");
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
}
