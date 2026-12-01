//! P8-S9: the ribbon reads the command registry.
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ledger_app::commands::{self, Tab};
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
    for name in ["New", "Open…", "Save As…", "Export PDF…", "Export Excel…", "Export Word…", "Export text…"] {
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
