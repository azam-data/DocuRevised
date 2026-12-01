//! P8-S6: table cells on the page, through the real window: select, keys,
//! the cell editor, pointing at cells for a formula, repeated header rows on
//! later pages, empty cells and column border drags.
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::{BlockId, BlockKind, CellInput, ColId, Document, RowId, TableId, sample};

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn harness_with(doc: Document) -> Harness<'static, LedgerApp> {
    harness_sized(doc, 900.0)
}

fn harness_sized(doc: Document, height: f32) -> Harness<'static, LedgerApp> {
    let app = LedgerApp::new(Session::with_document(doc), Box::new(NoPicker));
    let mut h = Harness::builder().with_size([1400.0, height]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.state_mut().preview.open = true;
    h.step();
    // Small enough that a whole page fits the pane's width.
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

/// The block, table, and the ids of cell (r, c) of the table named `name`.
fn cell(h: &Harness<'_, LedgerApp>, name: &str, r: usize, c: usize) -> (BlockId, TableId, RowId, ColId) {
    let doc = &h.state().session.doc;
    let t = doc.tables.values().find(|t| t.name == name).expect("table");
    let block = doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Table { table } if table == t.id)).unwrap().id;
    (block, t.id, t.rows[r], t.columns[c].id)
}

fn screen_now(h: &Harness<'_, LedgerApp>, name: &str, r: usize, c: usize) -> Option<egui::Rect> {
    let (b, _, row, col) = cell(h, name, r, c);
    let s = h.state();
    s.preview.cell_screen_rect(&s.session, b, row, col)
}

/// The cell's place on screen, after scrolling the page view so all of it shows
/// (the pane is narrower than a page in the test window).
fn screen(h: &mut Harness<'_, LedgerApp>, name: &str, r: usize, c: usize) -> egui::Rect {
    let width = h.ctx.content_rect().width();
    for _ in 0..40 {
        let rect = screen_now(h, name, r, c).expect("cell on screen");
        let dx = if rect.right() > width - 24.0 { -(rect.right() - width + 40.0) } else { 0.0 };
        let dy = if rect.bottom() > 860.0 { -(rect.bottom() - 700.0) } else { 0.0 };
        if dx == 0.0 && dy == 0.0 {
            return rect;
        }
        let over = h.get_by_label("Preview page 1").rect().left_top() + egui::vec2(10.0, 10.0);
        let at = egui::pos2(over.x.max(rect.left() - 5.0).min(width - 30.0), rect.center().y.clamp(120.0, 800.0));
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(dx, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        h.step();
    }
    panic!("could not scroll {name} {r},{c} into view");
}

fn press(h: &mut Harness<'_, LedgerApp>, pos: egui::Pos2, pressed: bool, modifiers: egui::Modifiers) {
    h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers });
}

fn click_at(h: &mut Harness<'_, LedgerApp>, pos: egui::Pos2, modifiers: egui::Modifiers) {
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    press(h, pos, true, modifiers);
    h.step();
    press(h, pos, false, modifiers);
    h.step();
}

fn click(h: &mut Harness<'_, LedgerApp>, name: &str, r: usize, c: usize) {
    let p = screen(h, name, r, c).center();
    click_at(h, p, egui::Modifiers::NONE);
}

fn key(h: &mut Harness<'_, LedgerApp>, key: egui::Key) {
    h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
    h.step();
    h.event(egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE });
    h.step();
}

fn cursor(h: &Harness<'_, LedgerApp>) -> Option<(TableId, RowId, ColId)> {
    h.state().editor.grid.as_ref().map(|g| g.cursor_cell())
}

fn input(h: &Harness<'_, LedgerApp>, t: TableId, row: RowId, col: ColId) -> Option<CellInput> {
    h.state().session.doc.tables[&t].cell(row, col).map(|c| c.input.clone())
}

#[test]
fn clicking_a_cell_on_the_page_selects_it_and_arrows_move() {
    let mut h = harness_with(sample::document());
    click(&mut h, "Rates", 2, 1);
    let (_, t, row, col) = cell(&h, "Rates", 2, 1);
    assert_eq!(cursor(&h), Some((t, row, col)));
    assert!(h.state().preview.cell_focus().is_some(), "the page holds the cells");
    assert!(h.state().preview.selection().is_none(), "no text caret at the same time");
    key(&mut h, egui::Key::ArrowDown);
    key(&mut h, egui::Key::ArrowRight);
    let (_, _, row, col) = cell(&h, "Rates", 3, 2);
    assert_eq!(cursor(&h), Some((t, row, col)));
}

#[test]
fn typing_over_a_cell_on_the_page_stores_it_in_one_undo_step() {
    let mut h = harness_with(sample::document());
    click(&mut h, "Rates", 1, 3);
    let (_, t, row, col) = cell(&h, "Rates", 1, 3);
    let before = input(&h, t, row, col);
    h.event(egui::Event::Text("4.1".into()));
    h.step();
    assert!(h.state().editor.grid.as_ref().unwrap().editing.is_some(), "typing opens the cell editor");
    h.step();
    key(&mut h, egui::Key::Enter);
    assert_eq!(input(&h, t, row, col), Some(CellInput::Number(4.1)));
    let (_, _, below, _) = cell(&h, "Rates", 2, 3);
    assert_eq!(cursor(&h), Some((t, below, col)), "Enter moves down");
    assert!(h.state_mut().session.undo());
    assert_eq!(input(&h, t, row, col), before);
}

#[test]
fn double_click_edits_and_escape_cancels() {
    let mut h = harness_with(sample::document());
    // Frames are slow in a debug build: allow the two clicks more time.
    h.ctx.options_mut(|o| o.input_options.max_double_click_delay = 30.0);
    let p = screen(&mut h, "Deposits", 1, 0).center();
    h.event(egui::Event::PointerMoved(p));
    h.step();
    for _ in 0..2 {
        press(&mut h, p, true, egui::Modifiers::NONE);
        h.step();
        press(&mut h, p, false, egui::Modifiers::NONE);
        h.step();
    }
    let e = h.state().editor.grid.as_ref().unwrap().editing.clone().expect("editing");
    assert_eq!(e.text, "Dhaka");
    h.step();
    key(&mut h, egui::Key::Escape);
    assert!(h.state().editor.grid.as_ref().unwrap().editing.is_none());
    let (_, t, row, col) = cell(&h, "Deposits", 1, 0);
    assert_eq!(input(&h, t, row, col), Some(CellInput::Text("Dhaka".into())));
}

#[test]
fn clicking_a_cell_while_typing_a_formula_puts_its_reference_in() {
    let mut h = harness_with(sample::document());
    // Deposits C3 (Sylhet, As of) is blank.
    click(&mut h, "Deposits", 2, 2);
    h.event(egui::Event::Text("=".into()));
    h.step();
    h.step();
    click(&mut h, "Deposits", 1, 1);
    let text = h.state().editor.grid.as_ref().unwrap().editing.as_ref().map(|e| e.text.clone());
    assert_eq!(text.as_deref(), Some("=B2"), "a click on a cell points at it");
    key(&mut h, egui::Key::Enter);
    let (_, t, row, col) = cell(&h, "Deposits", 2, 2);
    assert!(matches!(input(&h, t, row, col), Some(CellInput::Formula(f)) if f.contains('r')), "stored as a formula");
}

#[test]
fn a_click_in_text_lets_go_of_the_cells() {
    let mut h = harness_with(sample::document());
    click(&mut h, "Rates", 1, 1);
    assert!(h.state().preview.cell_focus().is_some());
    let text = h.get_by_label_contains("Total deposits stand at").rect();
    click_at(&mut h, text.left_center() + egui::vec2(12.0, 0.0), egui::Modifiers::NONE);
    assert!(h.state().preview.cell_focus().is_none());
    assert!(h.state().preview.selection().is_some(), "a caret in the paragraph");
    assert!(h.state().editor.grid.is_none());
}

/// A long table repeats its header row on every page: a click on the header
/// on a later page selects the header cell and the editor opens there.
#[test]
fn a_repeated_header_on_a_later_page_selects_the_header_cell() {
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
            t.cells.insert((*row, *col), ledger_model::Cell::new(CellInput::Text(text)));
        }
    }
    let block = doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Table { .. })).unwrap().id;
    // Tall enough for the first two pages.
    let mut h = harness_sized(doc, 2600.0);
    assert!(h.state().preview.page_count() >= 2);
    let page2 = h.get_by_label("Preview page 2").rect();
    let target = {
        let s = h.state();
        // The header cell's copies: the one on page 2.
        let r = s.preview.cell_screen_rect(&s.session, block, rows[0], cols[0]).expect("on screen");
        assert!(r.top() < page2.top(), "the first copy found is on page 1");
        let first = r;
        let shift = page2.top() - h.get_by_label("Preview page 1").rect().top();
        // Same place on the next page, shifted by one page; check it is a header copy there.
        egui::Rect::from_min_size(first.min + egui::vec2(0.0, shift), first.size())
    };
    click_at(&mut h, target.left_center() + egui::vec2(8.0, 0.0), egui::Modifiers::NONE);
    assert_eq!(cursor(&h), Some((tid, rows[0], cols[0])), "the header cell on page 2");
    let f = h.state().preview.cell_focus().unwrap();
    assert_eq!(f.page, 1, "the copy on the second page was clicked");
}

#[test]
fn dragging_a_column_border_on_the_page_changes_the_widths() {
    let mut h = harness_with(sample::document());
    let (_, t, _, _) = cell(&h, "Rates", 0, 0);
    let before: Vec<Option<u32>> = h.state().session.doc.tables[&t].columns.iter().map(|c| c.weight).collect();
    let a = screen(&mut h, "Rates", 1, 0);
    let from = egui::pos2(a.right(), a.center().y);
    let to = from + egui::vec2(40.0, 0.0);
    h.event(egui::Event::PointerMoved(from));
    h.step();
    press(&mut h, from, true, egui::Modifiers::NONE);
    h.step();
    for i in 1..=8 {
        h.event(egui::Event::PointerMoved(from + egui::vec2(5.0 * i as f32, 0.0)));
        h.step();
    }
    press(&mut h, to, false, egui::Modifiers::NONE);
    h.step();
    let after: Vec<Option<u32>> = h.state().session.doc.tables[&t].columns.iter().map(|c| c.weight).collect();
    assert_ne!(before, after, "weights stored");
    let w = |v: &Vec<Option<u32>>, i: usize| v[i].unwrap_or(0);
    assert!(w(&after, 0) > w(&after, 1), "the first column grew past the second: {after:?}");
    assert!(h.state_mut().session.undo());
    let back: Vec<Option<u32>> = h.state().session.doc.tables[&t].columns.iter().map(|c| c.weight).collect();
    assert_eq!(back, before, "one undo step");
}

#[test]
fn down_from_the_last_row_goes_on_to_the_text_below() {
    let mut h = harness_with(sample::document());
    click(&mut h, "Deposits", 3, 0);
    key(&mut h, egui::Key::ArrowDown);
    assert!(h.state().preview.cell_focus().is_none(), "the page let go of the cells");
    let sel = h.state().preview.selection().expect("a caret");
    let (b, ..) = cell(&h, "Deposits", 0, 0);
    let doc = &h.state().session.doc;
    assert_eq!(doc.block_index(sel.focus.block), doc.block_index(b).map(|i| i + 1), "the block after the table");
    // Escape from the cells selects the table as a block.
    click(&mut h, "Deposits", 1, 0);
    key(&mut h, egui::Key::Escape);
    let sel = h.state().preview.selection().expect("the table selected");
    assert_eq!((sel.anchor.block, sel.anchor.offset, sel.focus.offset), (b, 0, 1));
}
