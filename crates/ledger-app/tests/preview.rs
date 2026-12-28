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
    assert!(h.state().preview.caret().is_some() || h.state().editor.current.is_some(), "caret on the page or in the editor");
}

/// P8-S2: click into a paragraph on the page, type, and the page catches up.
#[test]
fn typing_on_the_page_edits_the_paragraph() {
    let mut h = harness();
    wait_for_pages(&mut h);
    // The sample's first paragraph after the title: click inside its first line.
    let r = h.get_by_label("Preview page 1").rect();
    let mut pos = None;
    for dy in (60..400).step_by(10) {
        let p = r.min + egui::vec2(120.0, dy as f32);
        click(&mut h, p);
        if h.state().preview.caret().is_some_and(|c| {
            let s = &h.state().session;
            s.text_block(c.block).is_some_and(|t| t.kind == ledger_app::session::BlockType::Paragraph)
        }) {
            pos = Some(p);
            break;
        }
    }
    assert!(pos.is_some(), "no paragraph found on page 1");
    let caret = h.state().preview.caret().unwrap();
    let before = h.state().session.text_block(caret.block).unwrap().text.text;
    h.event(egui::Event::Text("Q".into()));
    h.step();
    let after = h.state().session.text_block(caret.block).unwrap().text.text;
    let mut want = before.clone();
    want.insert(ledger_app::rich::byte_index(&before, caret.offset), 'Q');
    assert_eq!(after, want);
    assert_eq!(h.state().preview.caret().unwrap().offset, caret.offset + 1);
    h.event(egui::Event::Key {
        key: egui::Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    assert_eq!(h.state().session.text_block(caret.block).unwrap().text.text, before);
    let end = Instant::now() + Duration::from_secs(60);
    while !h.state().preview.is_current() {
        assert!(Instant::now() < end, "never caught up");
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
    assert!(h.state().preview.error().is_none());
}

fn click(h: &mut Harness<'_, LedgerApp>, pos: egui::Pos2) {
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.step();
    }
    h.step();
}

#[test]
fn editing_lays_out_again() {
    let mut h = harness();
    wait_for_pages(&mut h);
    assert!(h.state().preview.is_current());
    let first = h.state().session.doc.blocks[0].id;
    let mut before = h.state().session.doc.clone();
    let _ = &mut before;
    h.state_mut().session.type_text(first, ledger_app::rich::StyledText::plain("Changed title"), 5);
    h.step();
    assert!(!h.state().preview.is_current(), "stale until the layout lands");
    let end = Instant::now() + Duration::from_secs(60);
    while !h.state().preview.is_current() {
        assert!(Instant::now() < end, "never caught up");
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
}

/// P15-S2: another document replaces the pages of the last one at once, and a
/// long one shows its first pages before all of it is laid out.
#[test]
fn opening_another_document_drops_the_old_pages() {
    let mut h = harness();
    wait_for_pages(&mut h);
    let title = h.state().session.doc.blocks[0].id;
    h.state_mut().preview.set_selection(Some(ledger_model::DocRange::caret(ledger_model::DocPos::new(title, 2))));
    h.state_mut().session = Session::with_document(ledger_layout::bench::report(0.12));
    h.step();
    assert_eq!(h.state().preview.page_count(), 0, "no page of the old document");
    assert!(h.state().preview.selection().is_none());
    wait_for_pages(&mut h);
    let first = h.state().preview.page_count();
    assert!(!h.state().preview.is_current() && first < 10, "{first} pages first");
    // Type before the rest is there: the text is on the pages when it all is.
    let p = h.state().session.doc.blocks[1].id;
    let caret = ledger_app::page_edit::PageCaret { block: p, offset: 0 };
    ledger_app::page_edit::apply(&mut h.state_mut().session, caret, &ledger_app::page_edit::Key::Insert("Zebra ".into())).unwrap();
    let end = Instant::now() + Duration::from_secs(120);
    while !h.state().preview.is_current() {
        assert!(Instant::now() < end, "never laid out");
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
    assert!(h.state().preview.page_count() > first);
    h.step();
    let shown = h.query_all_by(|n| n.value().is_some_and(|v| v.contains("Zebra"))).count();
    assert!(shown > 0, "the typed word is on the page");
}
