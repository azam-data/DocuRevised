//! P8-S8: the page as the editing surface: the Outline, charts and page
//! breaks as objects, commands at the page caret and the zoom modes.
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::app::Action;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::{Block, BlockId, BlockKind, DocPos, DocRange, Document, Paragraph, sample};

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn harness_with(doc: Document, height: f32) -> Harness<'static, LedgerApp> {
    let mut app = LedgerApp::new(Session::with_document(doc), Box::new(NoPicker));
    app.set_page_mode(true);
    let mut h = Harness::builder().with_size([1400.0, height]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.step();
    h.state_mut().preview.set_zoom(0.5);
    settle(&mut h);
    h
}

fn settle(h: &mut Harness<'_, LedgerApp>) {
    let end = Instant::now() + Duration::from_secs(60);
    while h.state().preview.page_count() == 0 || !h.state().preview.is_current() {
        assert!(Instant::now() < end, "never caught up");
        std::thread::sleep(Duration::from_millis(30));
        h.step();
    }
    h.step();
    h.step();
}

fn press(h: &mut Harness<'_, LedgerApp>, pos: egui::Pos2, pressed: bool) {
    h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
}

fn click_at(h: &mut Harness<'_, LedgerApp>, pos: egui::Pos2) {
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    press(h, pos, true);
    h.step();
    press(h, pos, false);
    h.step();
}

fn drag(h: &mut Harness<'_, LedgerApp>, from: egui::Pos2, to: egui::Pos2) {
    h.event(egui::Event::PointerMoved(from));
    h.step();
    press(h, from, true);
    h.step();
    for i in 1..=8 {
        h.event(egui::Event::PointerMoved(from + (to - from) * (i as f32 / 8.0)));
        h.step();
    }
    press(h, to, false);
    h.step();
    h.step();
}

fn run(h: &mut Harness<'_, LedgerApp>, action: Action) {
    let ctx = h.ctx.clone();
    h.state_mut().run(&ctx, action);
    h.step();
    h.step();
}

fn button<'a>(h: &'a Harness<'_, LedgerApp>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(egui::accesskit::Role::Button, label)
}

fn titles(h: &Harness<'_, LedgerApp>) -> Vec<String> {
    let s = &h.state().session;
    s.doc.blocks.iter().filter_map(|b| s.text_block(b.id).map(|t| t.text.text)).collect()
}

/// Headings Alpha, Beta, Gamma, each with a paragraph.
fn doc_with_headings() -> Document {
    let mut doc = Document::new("t");
    for name in ["Alpha", "Beta", "Gamma"] {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Heading { level: 1, para: Paragraph::plain(name) } });
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(format!("Text of {name}.")) } });
    }
    doc
}

#[test]
fn the_outline_lists_headings_jumps_and_drag_moves_a_section() {
    let mut h = harness_with(doc_with_headings(), 900.0);
    let beta = h.state().session.doc.blocks[2].id;
    button(&h, "Beta").click();
    h.step();
    h.step();
    assert_eq!(h.state().preview.selection(), Some(DocRange::caret(DocPos::new(beta, 0))), "a click on a heading puts the caret there");
    // Drag Alpha onto Gamma: Alpha and its text go below Gamma's section.
    let (a, g) = (button(&h, "Alpha").rect().center(), button(&h, "Gamma").rect().center());
    drag(&mut h, a, g);
    assert_eq!(titles(&h), ["Beta", "Text of Beta.", "Gamma", "Text of Gamma.", "Alpha", "Text of Alpha."]);
    assert!(h.state_mut().session.undo());
    assert_eq!(titles(&h)[0], "Alpha", "one undo step puts the section back");
}

#[test]
fn commands_act_at_the_page_caret_and_their_result_goes_back_to_the_page() {
    let mut h = harness_with(doc_with_headings(), 900.0);
    let r = h.get_by_label("Text of Alpha.").rect();
    click_at(&mut h, r.left_center() + egui::vec2(10.0, 0.0));
    h.event(egui::Event::Text("X".into()));
    h.step();
    assert!(titles(&h)[1].contains('X'), "typing works with no block column: {:?}", titles(&h));
    run(&mut h, Action::PageBreak);
    let kinds: Vec<_> = h.state().session.doc.blocks.iter().map(|b| matches!(b.kind, BlockKind::PageBreak)).collect();
    assert_eq!(kinds.iter().filter(|k| **k).count(), 1, "one page break, after the paragraph");
    assert!(kinds[2], "right after the paragraph the caret was in");
    // The page selection now sits on the block the command left the caret in.
    assert!(h.state().preview.selection().is_some());
    run(&mut h, Action::Undo);
    assert!(!h.state().session.doc.blocks.iter().any(|b| matches!(b.kind, BlockKind::PageBreak)));
    run(&mut h, Action::Heading2);
    let level2 = h.state().session.doc.blocks.iter().filter(|b| matches!(b.kind, BlockKind::Heading { level: 2, .. })).count();
    assert_eq!(level2, 1, "Heading 2 applied to the block the page caret is in");
}

fn chart_block(h: &Harness<'_, LedgerApp>) -> BlockId {
    h.state().session.doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Chart { .. })).expect("a chart").id
}

fn chart_rect(h: &mut Harness<'_, LedgerApp>) -> egui::Rect {
    let c = chart_block(h);
    for _ in 0..30 {
        if let Some(r) = h.state().preview.object_screen_rect(c)
            && r.top() > 100.0
            && r.bottom() < 800.0
        {
            return r;
        }
        h.state_mut().preview.scroll_to(c, Some(egui::Align::Center));
        h.step();
        h.step();
    }
    panic!("the chart never came into view: {:?}", h.state().preview.object_screen_rect(c));
}

#[test]
fn a_chart_is_selected_by_a_click_resized_by_its_handle_and_moved_by_a_drag() {
    let mut h = harness_with(sample::document(), 900.0);
    let chart = chart_block(&h);
    let r = chart_rect(&mut h);
    click_at(&mut h, r.center());
    let sel = h.state().preview.selection().expect("selected");
    assert_eq!((sel.anchor.block, sel.focus.block), (chart, chart), "the chart is selected as a whole");
    let r = chart_rect(&mut h);
    // The right handle, dragged to the middle of the chart's right half.
    let handle = egui::pos2(r.right(), r.center().y);
    drag(&mut h, handle, egui::pos2(r.center().x + r.width() / 4.0, r.center().y));
    let id = h.state().session.chart_of_block(chart, ledger_app::chart_edit::Side::Only).unwrap();
    let pct = h.state().session.doc.charts[&id].width_pct;
    assert!((40..=60).contains(&pct), "about half the width: {pct}");
    assert!(h.state_mut().session.undo());
    assert_eq!(h.state().session.doc.charts[&id].width_pct, 100, "one undo for the whole drag");
    // Move the chart onto the paragraph above it.
    let before = h.state().session.doc.block_index(chart).unwrap();
    assert!(before >= 2);
    let target = h.state().session.doc.blocks[0].id;
    let r = chart_rect(&mut h);
    let top = h.get_by_role_and_label(egui::accesskit::Role::Paragraph, "Deposits").rect();
    let _ = target;
    drag(&mut h, r.center(), top.left_center() + egui::vec2(8.0, 0.0));
    let after = h.state().session.doc.block_index(chart).unwrap();
    assert!(after < before, "the chart moved up: {before} -> {after}");
    assert!(h.state_mut().session.undo());
    assert_eq!(h.state().session.doc.block_index(chart), Some(before));
}

#[test]
fn zoom_fits_the_width_or_shows_two_pages_side_by_side() {
    let mut doc = Document::new("t");
    for i in 0..60 {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(format!("Paragraph {i}. ") + &"deposits grew steadily. ".repeat(20)) } });
    }
    let mut h = harness_with(doc, 900.0);
    assert!(h.state().preview.page_count() >= 2);
    h.state_mut().preview.set_zoom_mode(ledger_app::preview::ZoomMode::FitWidth);
    h.step();
    h.step();
    let (p1, w) = (h.get_by_label("Preview page 1").rect(), h.ctx.content_rect().width());
    assert!(p1.width() > 700.0 && p1.right() < w, "the page fills the pane: {p1:?} in {w}");
    h.state_mut().preview.set_zoom_mode(ledger_app::preview::ZoomMode::TwoPages);
    h.step();
    h.step();
    let (a, b) = (h.get_by_label("Preview page 1").rect(), h.get_by_label("Preview page 2").rect());
    assert!((a.top() - b.top()).abs() < 1.0 && b.left() > a.right(), "pages 1 and 2 share a row: {a:?} {b:?}");
    // A click on the right-hand page lands on its text, not the left one's.
    let t = h.get_all_by_label_contains("Paragraph").map(|n| n.rect()).find(|r| r.left() > a.right() && r.top() > a.top()).expect("text on the second page");
    click_at(&mut h, t.left_center() + egui::vec2(6.0, 0.0));
    let sel = h.state().preview.selection().expect("caret");
    let first_on_left = h.state().session.doc.blocks[0].id;
    assert_ne!(sel.focus.block, first_on_left);
}

fn key_mod(h: &mut Harness<'_, LedgerApp>, key: egui::Key, modifiers: egui::Modifiers) {
    h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.step();
    h.event(egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
    h.step();
}

fn long_text_doc() -> Document {
    let mut doc = Document::new("t");
    for i in 0..40 {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(format!("Paragraph {i}. ") + &"deposits grew steadily. ".repeat(12)) } });
    }
    doc
}

#[test]
fn ctrl_up_down_go_by_paragraph_and_page_keys_by_screenful() {
    let mut h = harness_with(long_text_doc(), 900.0);
    let first = h.state().session.doc.blocks[0].id;
    let r = h.get_by_label_contains("Paragraph 0.").rect();
    click_at(&mut h, r.left_center() + egui::vec2(20.0, 0.0));
    let ctrl = egui::Modifiers::COMMAND;
    key_mod(&mut h, egui::Key::ArrowDown, ctrl);
    let sel = h.state().preview.selection().unwrap();
    assert_eq!((sel.focus.block, sel.focus.offset), (h.state().session.doc.blocks[1].id, 0), "the start of the next paragraph");
    key_mod(&mut h, egui::Key::ArrowUp, ctrl);
    let sel = h.state().preview.selection().unwrap();
    assert_eq!((sel.focus.block, sel.focus.offset), (first, 0), "the previous paragraph's start");
    key_mod(&mut h, egui::Key::PageDown, egui::Modifiers::NONE);
    let down = h.state().preview.selection().unwrap().focus;
    let index = |h: &Harness<'_, LedgerApp>, b| h.state().session.doc.block_index(b).unwrap();
    assert!(index(&h, down.block) >= 1, "Page Down moved on: {down:?}");
    key_mod(&mut h, egui::Key::PageDown, egui::Modifiers::SHIFT);
    let s = h.state().preview.selection().unwrap();
    assert!(!s.is_collapsed(), "Shift+Page Down selects");
    key_mod(&mut h, egui::Key::PageUp, egui::Modifiers::NONE);
    key_mod(&mut h, egui::Key::PageUp, egui::Modifiers::NONE);
    let up = h.state().preview.selection().unwrap().focus;
    assert!(index(&h, up.block) <= index(&h, down.block), "Page Up goes back");
}

#[test]
fn up_from_below_a_table_enters_its_cells_and_down_leaves_by_the_bottom_row() {
    let mut h = harness_with(sample::document(), 900.0);
    let r = h.get_by_label_contains("Total deposits stand at").rect();
    click_at(&mut h, r.left_center() + egui::vec2(12.0, 0.0));
    // The first line of the paragraph under the Rates table: Up goes into the table.
    key_mod(&mut h, egui::Key::ArrowUp, egui::Modifiers::NONE);
    let f = h.state().preview.cell_focus().expect("the table's cells hold the keys");
    let g = h.state().editor.grid.as_ref().expect("a cell selection");
    assert_eq!(f.block, g.block);
    let (row, _) = g.cursor();
    let last = h.state().session.doc.tables.get(&g.table).unwrap().rows.len() - 1;
    assert_eq!(row, last, "from below: the bottom row");
}

#[test]
fn a_press_and_drag_right_after_a_click_selects_by_words() {
    let mut h = harness_with(long_text_doc(), 900.0);
    // Frames are slow in a debug build: the press counts as following the click.
    h.ctx.options_mut(|o| o.input_options.max_double_click_delay = 30.0);
    let r = h.get_by_label_contains("Paragraph 0.").rect();
    let a = r.left_center() + egui::vec2(20.0, -8.0);
    click_at(&mut h, a);
    h.event(egui::Event::PointerMoved(a));
    press(&mut h, a, true);
    h.step();
    for i in 1..=8 {
        h.event(egui::Event::PointerMoved(a + egui::vec2(6.0 * i as f32, 0.0)));
        h.step();
    }
    press(&mut h, a + egui::vec2(48.0, 0.0), false);
    h.step();
    let s = h.state().preview.selection().unwrap();
    let text = h.state().session.text_block(s.focus.block).unwrap().text.text;
    let (lo, hi) = (s.anchor.offset.min(s.focus.offset), s.anchor.offset.max(s.focus.offset));
    let picked: String = text.chars().skip(lo).take(hi - lo).collect();
    assert!(picked.len() > 3, "something is selected: {picked:?}");
    assert!(lo == 0 || text.chars().nth(lo - 1) == Some(' '), "starts at a word start: {picked:?}");
    assert!(hi == text.chars().count() || text.chars().nth(hi) == Some(' ') || text.chars().nth(hi - 1) == Some(' ') || !text.chars().nth(hi).is_some_and(char::is_alphanumeric), "ends at a word end: {picked:?}");
}

/// 90 rows of "Item n", so the table runs over two pages.
fn long_table_doc() -> (Document, ledger_model::TableId, Vec<ledger_model::RowId>, Vec<ledger_model::ColId>) {
    let mut tmp = Session::with_document(Document::new("t"));
    let spec = ledger_app::table_edit::NewTable { name: "Long".into(), kind: ledger_model::TableKind::Presentation, rows: 90, cols: 3, header_rows: 1 };
    tmp.insert_table(None, &spec);
    let mut doc = tmp.doc.clone();
    let tid = *doc.tables.keys().next().unwrap();
    let t = doc.tables.get_mut(&tid).unwrap();
    let (rows, cols) = (t.rows.clone(), t.columns.iter().map(|c| c.id).collect::<Vec<_>>());
    for (r, row) in rows.iter().enumerate() {
        for (c, col) in cols.iter().enumerate() {
            let text = if r == 0 { format!("Head {c}") } else { format!("Item {r}") };
            t.cells.insert((*row, *col), ledger_model::Cell::new(ledger_model::CellInput::Text(text)));
        }
    }
    (doc, tid, rows, cols)
}

#[test]
fn the_page_scrolls_to_a_cell_the_keys_moved_to() {
    let (doc, tid, rows, cols) = long_table_doc();
    let mut h = harness_with(doc, 900.0);
    let block = h.state().session.doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Table { .. })).unwrap().id;
    let first = h.state().preview.cell_screen_rect(&h.state().session, block, rows[1], cols[0]).expect("row 1 on screen");
    click_at(&mut h, first.center());
    for _ in 0..70 {
        key_mod(&mut h, egui::Key::ArrowDown, egui::Modifiers::NONE);
    }
    let g = h.state().editor.grid.as_ref().expect("cells");
    assert_eq!(g.cursor().0, 71);
    let r = h.state().preview.cell_screen_rect(&h.state().session, block, rows[71], cols[0]).expect("the cell is on a page on screen");
    let pane = h.ctx.content_rect();
    assert!(r.top() >= pane.top() && r.bottom() <= pane.bottom(), "the cell is in view: {r:?} in {pane:?}");
    let _ = tid;
}
