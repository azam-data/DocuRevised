//! Accessibility (P16-S1): every control a screen reader can reach has a name,
//! on every ribbon tab, in the classic menus and in the dialogs.

use std::path::PathBuf;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::sample;

struct NoFiles;

impl FilePicker for NoFiles {
    fn pick_open(&mut self) -> Option<PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<PathBuf> {
        None
    }
    fn pick_latex_save(&mut self, _: &str) -> Option<PathBuf> {
        None
    }
}

fn harness(page: bool) -> Harness<'static, LedgerApp> {
    let mut app = LedgerApp::new(Session::with_document(sample::document()), Box::new(NoFiles));
    app.set_page_mode(page);
    let mut h = Harness::builder().with_size([1600.0, 1000.0]).build_ui_state(|ui, a: &mut LedgerApp| a.show(ui), app);
    h.run_steps(4);
    h
}

/// Controls with no name, described well enough to find them.
fn unnamed(h: &Harness<'_, LedgerApp>, place: &str) -> Vec<String> {
    const CONTROLS: [&str; 10] = [
        "Button", "CheckBox", "RadioButton", "ComboBox", "Slider", "SpinButton", "TextInput", "MultilineTextInput",
        "Link", "ColorWell",
    ];
    h.query_all(by().predicate(|n| {
        CONTROLS.contains(&format!("{:?}", n.role()).as_str())
            && !n.is_hidden()
            && n.label().is_none_or(|l| l.trim().is_empty())
            && n.labelled_by().next().is_none()
    }))
    .map(|n| {
        let a = n.accesskit_node();
        format!("{place}: {:?} value={:?} at {:?}", a.role(), a.value(), a.bounding_box())
    })
    .collect()
}

#[test]
fn every_control_on_every_tab_has_a_name() {
    let mut h = harness(true);
    let mut bad = unnamed(&h, "start");
    for tab in ["File", "Home", "Insert", "Layout", "References", "Review", "View"] {
        h.get_by_label(tab).click();
        h.run_steps(3);
        bad.extend(unnamed(&h, tab));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_control_in_the_dialogs_has_a_name() {
    let mut bad = vec![];
    for (tab, command) in [
        ("Layout", "Page setup…"),
        ("Insert", "Table…"),
        ("Home", "Styles…"),
        ("Home", "Find and replace…"),
        ("Home", "Font…"),
        ("Home", "Paragraph…"),
        ("Insert", "Link…"),
        ("Insert", "Symbol…"),
        ("File", "Export PDF with options…"),
        ("References", "Names…"),
        ("View", "Non-printing tables…"),
        ("File", "New from template…"),
        ("File", "New period from this file…"),
        ("Insert", "Cross-reference…"),
        ("Insert", "Footnote…"),
        ("Review", "Compare with last month…"),
        ("Review", "Problems"),
        ("Review", "Changes pane"),
        ("View", "Data view"),
    ] {
        let mut app = LedgerApp::new(Session::with_document(sample::document()), Box::new(NoFiles));
        app.set_page_mode(true);
        let mut h = Harness::builder().with_size([1600.0, 1000.0]).build_ui_state(|ui, a: &mut LedgerApp| a.show(ui), app);
        h.run_steps(4);
        h.get_by_label(tab).click();
        h.run_steps(3);
        let search = h.state().ribbon_search().to_string();
        assert!(search.is_empty());
        let found = ledger_app::commands::all().into_iter().find(|c| c.name == command);
        let Some(c) = found else {
            bad.push(format!("no command {command}"));
            continue;
        };
        let ctx = h.ctx.clone();
        h.state_mut().run(&ctx, c.action);
        h.run_steps(3);
        bad.extend(unnamed(&h, command));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_classic_menus_and_toolbar_have_names() {
    let h = harness(false);
    let bad = unnamed(&h, "classic");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn interface_size_and_contrast_from_the_view_tab() {
    let mut h = harness(true);
    // Wide enough that the View tab does not scroll.
    h.set_size([3000.0, 1000.0].into());
    h.run_steps(3);
    h.get_by_label("View").click();
    h.run_steps(3);
    h.get_by_label("High contrast").click();
    h.run_steps(3);
    assert!(h.state().appearance().high_contrast);
    h.get_by_label("Larger interface").click();
    h.run_steps(3);
    assert_eq!(h.state().appearance().scale, 1.15);
    assert_eq!(h.ctx.zoom_factor(), 1.15);
    assert!(h.ctx.global_style().visuals.override_text_color.is_some());
}
