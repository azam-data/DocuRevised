//! Data view (P11-S10): the sheet view over every table, with sheet tabs along
//! the bottom. Tables made here are not on the page until placed.

use eframe::egui::{self, Button, Color32, RichText, Ui};
use ledger_model::{BlockId, Rgb, TableId};

use crate::session::Session;
use crate::sheet_view::SheetView;

const COLORS: [(&str, Option<Rgb>); 5] = [
    ("No colour", None),
    ("Red", Some(Rgb(0xC0, 0x39, 0x2B))),
    ("Amber", Some(Rgb(0xB9, 0x77, 0x0E))),
    ("Green", Some(Rgb(0x1E, 0x84, 0x49))),
    ("Blue", Some(Rgb(0x1F, 0x61, 0x8D))),
];

/// What a button of the data view asks of the window (P12-S7).
#[derive(Clone, Copy)]
pub(crate) enum Request {
    NewFromFile,
    Link,
    Refresh,
}

/// What a data view knows beyond the sheet itself.
#[derive(Default)]
pub(crate) struct Tabs {
    /// The name being typed for the shown table.
    name: String,
    named: Option<TableId>,
    /// Delete was asked for a table others use.
    confirm: Option<TableId>,
    /// Where "Place on page" puts a table.
    pub(crate) place_after: Option<BlockId>,
    pub(crate) request: Option<Request>,
}

/// The tab strip and the actions on the shown tab. Returns the tab to show.
pub(crate) fn tabs(ui: &mut Ui, session: &mut Session, view: &mut SheetView, state: &mut Tabs) -> Option<TableId> {
    let shown = view.table();
    let mut go = None;
    let writable = !session.is_read_only();
    let ids = session.tabs();
    ui.horizontal_wrapped(|ui| {
        for &id in &ids {
            let Some(t) = session.doc.tables.get(&id) else { continue };
            let place = if !session.is_placed(id) {
                "data only"
            } else if session.doc.unprinted.contains(&id) {
                "not printed"
            } else {
                "on page"
            };
            let mut text = RichText::new(format!("{} ({place})", t.name));
            if let Some(c) = session.doc.tab_colors.get(&id) {
                text = text.color(Color32::from_rgb(c.0, c.1, c.2));
            }
            if ui.selectable_label(id == shown, text).clicked() {
                go = Some(id);
            }
        }
        if ui.add_enabled(writable, Button::new("+ New table")).clicked() {
            go = session.new_data_table();
        }
        if ui.add_enabled(writable, Button::new("New table from file…")).clicked() {
            state.request = Some(Request::NewFromFile);
        }
        if ui.add_enabled(writable && !session.doc.sources.is_empty(), Button::new("Refresh all")).clicked() {
            state.request = Some(Request::Refresh);
        }
    });
    if !writable || !session.doc.tables.contains_key(&shown) {
        return go;
    }
    if state.named != Some(shown) {
        state.name = session.doc.tables[&shown].name.clone();
        state.named = Some(shown);
        state.confirm = None;
    }
    ui.horizontal(|ui| {
        let label = ui.label("Tab name");
        let edit = ui.add(egui::TextEdit::singleline(&mut state.name).desired_width(130.0)).labelled_by(label.id);
        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.button("Rename tab").clicked() || entered {
            session.rename_table(shown, state.name.trim());
            state.named = None;
        }
        ui.menu_button("Tab colour", |ui| {
            for (name, color) in COLORS {
                if ui.button(name).clicked() {
                    session.color_tab(shown, color);
                    ui.close();
                }
            }
        });
        if ui.button("Move left").clicked() {
            session.move_tab(shown, false);
        }
        if ui.button("Move right").clicked() {
            session.move_tab(shown, true);
        }
        if ui.add_enabled(!session.is_placed(shown), Button::new("Place on page")).clicked() {
            state.place_after = session.place_table(shown, state.place_after).or(state.place_after);
        }
        if ui.button("Link to file…").clicked() {
            state.request = Some(Request::Link);
        }
        if ui.button("Delete table").clicked() {
            if session.users_of(shown).is_empty() {
                session.delete_table(shown);
            } else {
                state.confirm = Some(shown);
            }
        }
    });
    if let Some(status) = session.link_status(shown) {
        ui.label(status);
    }
    if state.confirm == Some(shown) {
        ui.horizontal(|ui| {
            ui.colored_label(ui.visuals().warn_fg_color, format!("Used by {}.", session.users_of(shown).join(", ")));
            if ui.button("Delete anyway").clicked() {
                session.delete_table(shown);
                state.confirm = None;
            }
            if ui.button("Keep it").clicked() {
                state.confirm = None;
            }
        });
    }
    go
}
