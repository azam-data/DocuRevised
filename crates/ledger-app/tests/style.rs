//! P2-S3: column widths, table style, unit caption and merged header cells.
//! Session tests for each change and its undo, then the window: the finish-line
//! test (a 6-column and a 9-column table both fill the text width), a border
//! drag, and unmerging through the Table menu.

use eframe::egui::{Key, Modifiers, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use ledger_app::session::PX_PER_MM;
use ledger_app::{FilePicker, LedgerApp, NewTable, Session};
use ledger_model::{Borders, HAlign, Merge, Shading, Table, TableId, TableKind, TableStyle, sample};

fn with_table(cols: usize, header_rows: u32) -> (Session, TableId) {
    let mut s = Session::default();
    let spec = NewTable { name: "Annex".into(), kind: TableKind::Computational, rows: 4, cols, header_rows };
    let block = s.insert_table(None, &spec).unwrap();
    let id = s.table_of_block(block).unwrap();
    (s, id)
}

fn t(s: &Session, id: TableId) -> &Table {
    &s.doc.tables[&id]
}

#[test]
fn weights_fit_and_alignment_are_one_undo_step_each() {
    let (mut s, id) = with_table(3, 1);
    let weights = |s: &Session| t(s, id).columns.iter().map(|c| c.weight).collect::<Vec<_>>();
    assert_eq!(weights(&s), vec![None, None, None], "fit to content is the default");

    assert!(s.set_column_weights(id, &[Some(500), Some(250), Some(250)]));
    assert_eq!(weights(&s), vec![Some(500), Some(250), Some(250)]);
    assert!(!s.set_column_weights(id, &[Some(500), Some(250), Some(250)]), "no change is no step");
    assert!(s.fit_columns(id));
    assert_eq!(weights(&s), vec![None, None, None]);
    s.undo();
    assert_eq!(weights(&s), vec![Some(500), Some(250), Some(250)]);
    s.undo();
    assert_eq!(weights(&s), vec![None, None, None]);

    let cols: Vec<_> = t(&s, id).columns[1..].iter().map(|c| c.id).collect();
    assert!(s.set_column_align(id, &cols, Some(HAlign::Center)));
    let aligns: Vec<_> = t(&s, id).columns.iter().map(|c| c.align).collect();
    assert_eq!(aligns, vec![None, Some(HAlign::Center), Some(HAlign::Center)]);
    s.undo();
    assert!(t(&s, id).columns.iter().all(|c| c.align.is_none()));
}

#[test]
fn style_is_clamped_and_one_step() {
    let (mut s, id) = with_table(3, 1);
    let style = TableStyle {
        font_pt: Some(3.0),
        borders: Borders::Rows,
        shading: Shading::Banded,
        unit: Some("  figures in million ".into()),
        ..TableStyle::default()
    };
    assert!(s.set_table_style(id, &style));
    let got = &t(&s, id).style;
    assert_eq!(got.font_pt, Some(TableStyle::MIN_FONT_PT), "font size has a 7 pt floor");
    assert_eq!(got.unit.as_deref(), Some("figures in million"));
    assert_eq!((got.borders, got.shading), (Borders::Rows, Shading::Banded));

    let cleared = TableStyle { unit: Some("   ".into()), ..got.clone() };
    assert!(s.set_table_style(id, &cleared));
    assert_eq!(t(&s, id).style.unit, None, "an empty caption is removed");
    s.undo();
    s.undo();
    assert_eq!(t(&s, id).style, TableStyle::default());
}

#[test]
fn only_header_cells_merge_and_merges_follow_ids() {
    let (mut s, id) = with_table(5, 2);
    let tb = t(&s, id).clone();
    let col = |i: usize| tb.columns[i].id;
    let (h0, body) = (tb.rows[0], tb.rows[2]);

    assert!(!s.merge_cells(id, &[body], &[col(1), col(2)]), "body rows do not merge");
    assert!(!s.merge_cells(id, &[h0], &[col(1)]), "one column is not a merge");
    assert!(s.merge_cells(id, &[h0], &[col(1), col(2), col(3)]));
    assert_eq!(t(&s, id).merged_spans(), vec![(0, 1, 3)]);
    // A merge over part of another replaces it.
    assert!(s.merge_cells(id, &[h0], &[col(3), col(4)]));
    assert_eq!(t(&s, id).merges, vec![Merge { row: h0, col: col(3), span: 2 }]);
    s.undo();
    assert_eq!(t(&s, id).merged_spans(), vec![(0, 1, 3)]);

    // Deleting a covered column shortens the merge; undo brings it back.
    assert!(s.delete_columns(id, &[col(4), col(3)]));
    assert_eq!(t(&s, id).merged_spans(), vec![(0, 1, 2)]);
    s.undo();
    assert_eq!(t(&s, id).merged_spans(), vec![(0, 1, 3)]);

    assert!(s.unmerge_cells(id, &[h0], &[col(2)]));
    assert!(t(&s, id).merges.is_empty());
    assert!(!s.unmerge_cells(id, &[h0], &[col(2)]), "nothing left to unmerge");
}

// ---- Window -----------------------------------------------------------

struct NoFiles;

impl FilePicker for NoFiles {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn harness() -> Harness<'static, LedgerApp> {
    let app = LedgerApp::new(Session::with_document(sample::document()), Box::new(NoFiles));
    let mut h =
        Harness::builder().with_size([1000.0, 1400.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    h
}

/// The rects of every table block, top to bottom, with the cells inside each.
fn tables(h: &Harness<'_, LedgerApp>) -> Vec<(Rect, Vec<Rect>)> {
    let cells: Vec<Rect> =
        h.query_all(by().predicate(|n| n.label().is_some_and(|l| l.starts_with("Cell ")))).map(|n| n.rect()).collect();
    let mut blocks: Vec<Rect> = h.query_all_by_label("Table block").map(|n| n.rect()).collect();
    blocks.sort_by(|a, b| a.top().total_cmp(&b.top()));
    blocks.into_iter().map(|b| (b, cells.iter().copied().filter(|c| b.expand(0.5).contains_rect(*c)).collect())).collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.6
}

#[test]
fn a_6_and_a_9_column_table_both_fill_the_text_width() {
    let h = harness();
    let text_width = h.state().session.doc.page.text_width_mm() * PX_PER_MM;
    let all = tables(&h);
    assert_eq!(all.len(), 3, "Deposits, Rates and Maturity");
    for (i, (block, cells)) in all.iter().enumerate() {
        assert!(close(block.width(), text_width), "table {i}: {} wide, text {text_width}", block.width());
        let left = cells.iter().map(|c| c.left()).fold(f32::MAX, f32::min);
        let right = cells.iter().map(|c| c.right()).fold(f32::MIN, f32::max);
        assert!(close(left, block.left()) && close(right, block.right()), "table {i}: cells {left}..{right}");
    }
    // Fit to content: six columns of different widths, not equal shares.
    let mut cols: Vec<(f32, f32)> = all[1].1.iter().map(|c| (c.left(), c.width())).collect();
    cols.sort_by(|a, b| a.0.total_cmp(&b.0));
    cols.dedup_by(|a, b| close(a.0, b.0));
    assert_eq!(cols.len(), 6, "six columns");
    let (min, max) = cols.iter().fold((f32::MAX, 0.0_f32), |(lo, hi), c| (lo.min(c.1), hi.max(c.1)));
    assert!(max > min * 1.3, "columns follow their content: {cols:?}");
    // The 9-column table's merged headers span four columns each.
    let maturity = &all[2].1;
    let widest = maturity.iter().map(|c| c.width()).fold(0.0, f32::max);
    assert!(widest > all[2].0.width() * 0.3, "a merged header cell spans four columns");
}

#[test]
fn dragging_a_border_sets_weights_that_keep_the_width_and_undo_reverts() {
    let mut h = harness();
    let deposits = |h: &Harness<'_, LedgerApp>| {
        h.state().session.doc.tables.values().find(|t| t.name == "Deposits").unwrap().clone()
    };
    let before: Vec<_> = deposits(&h).columns.iter().map(|c| c.weight).collect();
    let (block, _) = tables(&h)[0].clone();
    let handle = h.query_all_by_label("Resize column A").next().unwrap().rect().center();
    h.hover_at(handle);
    h.run();
    h.drag_at(handle);
    h.run();
    for step in 1..=4 {
        h.hover_at(handle + eframe::egui::vec2(10.0 * step as f32, 0.0));
        h.run();
    }
    h.drop_at(handle + eframe::egui::vec2(40.0, 0.0));
    h.run();

    let weights: Vec<u32> = deposits(&h).columns.iter().map(|c| c.weight.expect("every column has a weight")).collect();
    assert!((998..=1002).contains(&weights.iter().sum::<u32>()), "{weights:?}");
    let (after, cells) = tables(&h)[0].clone();
    assert!(close(after.width(), block.width()), "the table still fills the width");
    let a1 = cells.iter().map(|c| c.left()).fold(f32::MAX, f32::min);
    assert!(close(handle.x + 40.0 - a1, weights[0] as f32 / 1000.0 * after.width()), "border moved 40 px");

    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(deposits(&h).columns.iter().map(|c| c.weight).collect::<Vec<_>>(), before, "one undo step");
}

#[test]
fn unmerge_from_the_table_menu_and_undo() {
    let mut h = harness();
    let merges = |h: &Harness<'_, LedgerApp>| {
        h.state().session.doc.tables.values().find(|t| t.name == "Maturity").unwrap().merges.len()
    };
    assert_eq!(merges(&h), 2);
    // The third "Cell B1" is Maturity's "Outflow" header (merged over B1:E1).
    h.query_all_by_label("Cell B1").nth(2).unwrap().click();
    h.run();
    h.get_by_label("Table").click();
    h.run();
    h.get_by_label("Unmerge cells").click();
    h.run();
    assert_eq!(merges(&h), 1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(merges(&h), 2);
}
