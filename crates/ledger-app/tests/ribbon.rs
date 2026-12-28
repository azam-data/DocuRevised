//! P8-S9: the ribbon reads the command registry.
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ledger_app::commands::{self, Tab};
use ledger_app::{FilePicker, LedgerApp, Session};
use eframe::egui;
use ledger_app::ribbon::KeyTips;
use ledger_model::{BlockKind, DocPos, DocRange, sample};

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn harness(width: f32) -> Harness<'static, LedgerApp> {
    let mut app = LedgerApp::new(Session::with_document(sample::document()), Box::new(NoPicker));
    app.set_page_mode(true);
    let mut h = Harness::builder().with_size([width, 700.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.step();
    h
}

fn click(h: &mut Harness<'_, LedgerApp>, label: &str) {
    h.get_by_label(label).click();
    h.step();
    h.step();
}

#[test]
fn tabs_show_their_groups() {
    let mut h = harness(1400.0);
    assert!(h.query_by_label("Bold").is_some(), "Home is first");
    assert!(h.query_by_label("Page setup…").is_none());
    click(&mut h, "Layout");
    assert!(h.query_by_label("Page setup…").is_some());
    assert!(h.query_by_label("Bold").is_none());
    click(&mut h, "Insert");
    assert!(h.query_by_label("Table…").is_some());
    click(&mut h, "View");
    click(&mut h, "Classic block column");
    assert!(!h.state().preview.page_mode());
}

#[test]
fn backstage_has_files_and_exports() {
    let mut h = harness(1400.0);
    click(&mut h, "File");
    for name in ["New", "Open…", "Save As…", "Export PDF…", "Export Excel…", "Export Word…", "Export text…", "Export Markdown…"] {
        assert!(h.query_by_label(name).is_some(), "{name} missing");
    }
    assert_eq!(h.state().ribbon_tab(), Tab::File);
}

#[test]
fn ribbon_minimises_and_expands() {
    let mut h = harness(1400.0);
    click(&mut h, "Minimise the ribbon");
    assert!(h.query_by_label("Bold").is_none());
    click(&mut h, "Expand the ribbon");
    assert!(h.query_by_label("Bold").is_some());
}

#[test]
fn narrow_window_keeps_accessible_names() {
    let h = harness(700.0);
    assert!(h.query_by_label("Bold").is_some(), "icon buttons keep their names");
}

#[test]
fn quick_access_toolbar_undo_follows_history() {
    let mut h = harness(1400.0);
    assert!(h.get_by_label("Undo").accesskit_node().is_disabled());
    let first = h.state().session.doc.blocks[0].id;
    h.state_mut().session.delete_block(first);
    h.step();
    h.step();
    assert!(!h.get_by_label("Undo").accesskit_node().is_disabled());
}

#[test]
fn registry_covers_every_ribbon_tab() {
    let all = commands::all();
    for t in [Tab::File, Tab::Home, Tab::Insert, Tab::Layout, Tab::References, Tab::View] {
        assert!(all.iter().any(|c| c.tab == t), "{t:?} is empty");
    }
}

fn select_block(h: &mut Harness<'_, LedgerApp>, pred: impl Fn(&BlockKind) -> bool) {
    let id = h.state().session.doc.blocks.iter().find(|b| pred(&b.kind)).expect("block").id;
    h.state_mut().preview.set_selection(Some(DocRange::new(DocPos::new(id, 0), DocPos::new(id, 1))));
    h.step();
    h.step();
}

#[test]
fn chart_and_table_tabs_appear_with_the_selection() {
    let mut h = harness(1400.0);
    settle(&mut h);
    assert!(h.query_by_label("Chart Design").is_none() && h.query_by_label("Table Layout").is_none());
    select_block(&mut h, |k| matches!(k, BlockKind::Chart { .. }));
    click(&mut h, "Chart Design");
    assert!(h.query_by_label("Chart properties…").is_some());
    click(&mut h, "Chart Format");
    assert!(h.query_by_label("Put with the chart below, side by side").is_some());
    select_block(&mut h, |k| matches!(k, BlockKind::Table { .. }));
    assert!(h.query_by_label("Chart Design").is_none(), "the chart tabs go with the chart");
    click(&mut h, "Table Layout");
    assert!(h.query_by_label("Insert row above").is_some());
    click(&mut h, "Table Design");
    assert!(h.query_by_label("Table style…").is_some());
}

fn type_in_search(h: &mut Harness<'_, LedgerApp>, text: &str) {
    let b = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Search commands");
    b.click();
    h.step();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Search commands").type_text(text);
    h.step();
    h.step();
}

#[test]
fn search_runs_the_best_match_on_enter() {
    let mut h = harness(1400.0);
    let first = h.state().session.doc.blocks[0].id;
    h.state_mut().session.delete_block(first);
    h.step();
    let n = h.state().session.doc.blocks.len();
    type_in_search(&mut h, "undo");
    assert!(h.query_by_label("No command matches.").is_none(), "results show");
    h.key_press(egui::Key::Enter);
    h.step();
    h.step();
    assert_eq!(h.state().session.doc.blocks.len(), n + 1, "Undo ran");
    assert!(h.state().ribbon_search().is_empty());
}

#[test]
fn key_tips_reach_every_command_from_the_keyboard() {
    let mut h = harness(1400.0);
    let first = h.state().session.doc.blocks[0].id;
    h.state_mut().session.delete_block(first);
    h.step();
    let n = h.state().session.doc.blocks.len();
    h.state_mut().start_key_tips();
    h.step();
    h.key_press(egui::Key::H);
    h.step();
    assert_eq!(h.state().ribbon_keytips(), KeyTips::Buttons(Tab::Home));
    let home: Vec<_> = commands::all().into_iter().filter(|c| c.tab == Tab::Home).collect();
    let (letter, _) = commands::key_tips(&home).into_iter().find(|(_, a)| *a == ledger_app::app::Action::Undo).unwrap();
    h.key_press(egui::Key::from_name(&letter.to_string()).unwrap());
    h.step();
    h.step();
    assert_eq!(h.state().session.doc.blocks.len(), n + 1, "Alt, H, then the Undo tip");
    assert_eq!(h.state().ribbon_keytips(), KeyTips::Off);
    // Escape backs out one level.
    h.state_mut().start_key_tips();
    h.step();
    h.key_press(egui::Key::W);
    h.step();
    h.key_press(egui::Key::Escape);
    h.step();
    assert_eq!(h.state().ribbon_keytips(), KeyTips::Tabs);
    h.key_press(egui::Key::Escape);
    h.step();
    assert_eq!(h.state().ribbon_keytips(), KeyTips::Off);
}

fn settle(h: &mut Harness<'_, LedgerApp>) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while h.state().preview.page_count() == 0 || !h.state().preview.is_current() {
        assert!(std::time::Instant::now() < end, "never caught up");
        std::thread::sleep(std::time::Duration::from_millis(30));
        h.step();
    }
    h.step();
    h.step();
}

#[test]
fn new_period_rolls_forward_and_shows_the_checklist() {
    let mut doc = sample::document();
    doc.meta.report_date = Some("2026-11-30".into());
    let mut app = LedgerApp::new(Session::with_document(doc), Box::new(NoPicker));
    app.set_page_mode(true);
    let mut h = Harness::builder().with_size([1400.0, 700.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.step();
    click(&mut h, "File");
    click(&mut h, "New period from this file…");
    h.step();
    assert!(h.query_by_label("Report date (YYYY-MM-DD)").is_some(), "dialog open");
    click(&mut h, "OK");
    assert_eq!(h.state().session.doc.meta.report_date.as_deref(), Some("2026-12-31"), "the next month end, as suggested");
    h.step();
    assert!(h.query_by_label("Close").is_some(), "the checklist is open");
    click(&mut h, "Close");
    assert!(h.query_by_label("Close").is_none());
}

#[test]
fn export_lists_failing_checks_first() {
    let mut doc = sample::document();
    let t = doc.tables.values_mut().find(|t| t.kind == ledger_model::TableKind::Computational).unwrap();
    let cell = t.cells.values_mut().find(|c| matches!(c.input, ledger_model::CellInput::Number(n) if n != 0.0)).unwrap();
    cell.check = true;
    let mut app = LedgerApp::new(Session::with_document(doc), Box::new(NoPicker));
    app.set_page_mode(true);
    let mut h = Harness::builder().with_size([1400.0, 700.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.step();
    click(&mut h, "File");
    click(&mut h, "Export PDF…");
    h.step();
    assert!(h.query_by_label("Export anyway").is_some(), "warnings first");
    click(&mut h, "Cancel");
    assert!(h.query_by_label("Export anyway").is_none());
}

#[test]
fn new_from_template_and_find_dialogs() {
    let mut h = harness(1400.0);
    click(&mut h, "File");
    click(&mut h, "New from template…");
    h.step();
    click(&mut h, "OK");
    assert_eq!(h.state().session.doc.meta.title, "Monthly board memo");
    click(&mut h, "Home");
    click(&mut h, "Find and replace…");
    h.step();
    h.get_by_label("Find").click();
    h.step();
    h.get_by_label("Find").type_text("Board");
    h.step();
    h.step();
    assert!(h.query_by_label("Replace all").is_some());
    h.get_by_label("Replace with").focus();
    h.step();
    h.get_by_label("Replace with").type_text("Council");
    h.step();
    h.step();
    click(&mut h, "Replace all");
    assert!(h.state().session.find("Board", true).is_empty());
    assert!(!h.state().session.find("Council", true).is_empty(), "replaced, not deleted");
}

#[test]
fn pdf_options_dialog_opens_and_refuses_a_bad_range() {
    let mut h = harness(1400.0);
    click(&mut h, "File");
    click(&mut h, "Export PDF with options…");
    h.step();
    assert!(h.query_by_label("Accessible (PDF/UA-1)").is_some());
    let pages = "Pages (empty for all), for example 1-3, 5";
    h.get_by_label(pages).click();
    h.step();
    h.get_by_label(pages).type_text("x");
    h.step();
    h.step();
    assert!(h.query_by_label_contains("Pages must look like").is_some());
    click(&mut h, "Cancel");
    assert!(h.query_by_label("Accessible (PDF/UA-1)").is_none());
}
