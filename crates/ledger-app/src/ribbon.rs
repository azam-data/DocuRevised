//! The ribbon (P8-S9): tabs, groups of buttons read from the command
//! registry, the Quick Access Toolbar, backstage File tab, minimise.

use eframe::egui::{self, Button, RichText, Ui, Role, WidgetInfo};

use crate::app::{Action, LedgerApp};
use crate::commands::{self, Cmd, State, Tab};

/// Below this width groups collapse to icons.
const NARROW: f32 = 1000.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct Ribbon {
    pub tab: Tab,
    pub minimised: bool,
    /// A tab was clicked while minimised: show its body until something runs.
    peek: bool,
}

impl Ribbon {
    pub fn select(&mut self, tab: Tab) {
        self.tab = tab;
        self.peek = self.minimised;
    }
}

fn button(ui: &mut Ui, c: &Cmd, state: &State, selected: bool, compact: bool, tip: &str, actions: &mut Vec<Action>) {
    let enabled = state.enabled(c.action);
    let label = if compact { c.icon } else { c.name };
    let resp = ui.add_enabled(enabled, Button::selectable(selected, label));
    if compact {
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, c.name));
    }
    let hover = if tip.is_empty() { c.name.to_string() } else { format!("{} ({tip})", c.name) };
    if resp.on_hover_text(hover).clicked() {
        actions.push(c.action);
    }
}

impl LedgerApp {
    /// The ribbon panel. Replaces the menu bar and toolbar in page mode.
    pub(crate) fn ribbon(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let state = self.command_state();
        let all = commands::all();
        let ctx = ui.ctx().clone();
        let tip = |a: Action| Self::shortcut_text(&ctx, a);
        let compact = ui.available_width() < NARROW;
        let mut r = self.ribbon;

        ui.horizontal(|ui| {
            // Quick Access Toolbar.
            for a in [Action::Save, Action::Undo, Action::Redo] {
                if a == Action::Save && r.tab == Tab::File {
                    continue;
                }
                if let Some(c) = commands::find(a) {
                    button(ui, &c, &state, false, false, &tip(a), actions);
                }
            }
            ui.separator();
            for t in Tab::ALL {
                if ui.selectable_label(r.tab == t, t.name()).clicked() {
                    r.select(t);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (label, name) = if r.minimised { ("v", "Expand the ribbon") } else { ("^", "Minimise the ribbon") };
                let resp = ui.small_button(label).on_hover_text(name);
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                if resp.clicked() {
                    r.minimised = !r.minimised;
                    r.peek = false;
                }
            });
        });

        if !r.minimised || r.peek || r.tab == Tab::File {
            ui.separator();
            ui.horizontal_top(|ui| {
                if r.tab == Tab::File {
                    self.backstage(ui, &all, &state, &mut *actions);
                } else {
                    self.tab_body(ui, r.tab, &all, &state, compact, actions);
                }
            });
        }
        if !actions.is_empty() {
            r.peek = false;
        }
        self.ribbon = r;
    }

    fn tab_body(&mut self, ui: &mut Ui, tab: Tab, all: &[Cmd], state: &State, compact: bool, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        let mut groups: Vec<&'static str> = vec![];
        for c in all.iter().filter(|c| c.tab == tab && c.group != "Undo") {
            if !groups.contains(&c.group) {
                groups.push(c.group);
            }
        }
        for g in groups {
            ui.vertical(|ui| {
                let items: Vec<&Cmd> = all.iter().filter(|c| c.tab == tab && c.group == g).collect();
                if items.len() > 6 && !compact {
                    ui.set_max_width(420.0);
                }
                ui.horizontal_wrapped(|ui| {
                    for c in items {
                        let on = c.action == Action::ShowFormulas && self.session.show_formulas;
                        button(ui, c, state, on, compact, &Self::shortcut_text(&ctx, c.action), actions);
                    }
                    if tab == Tab::View && g == "Zoom" {
                        self.view_extras(ui);
                    }
                });
                ui.label(RichText::new(g).small().weak());
            });
            ui.separator();
        }
        if tab == Tab::Review {
            ui.label("Comments and tracked changes arrive in a later phase.");
        }
    }

    fn view_extras(&mut self, ui: &mut Ui) {
        use crate::preview::ZoomMode;
        for (label, mode) in [("Fit page width", ZoomMode::FitWidth), ("Show two pages", ZoomMode::TwoPages)] {
            if ui.selectable_label(self.preview.zoom_mode() == mode, label).clicked() {
                self.preview.set_zoom_mode(mode);
            }
        }
        let paged = self.preview.page_mode();
        if ui.selectable_label(!paged, "Classic block column").clicked() {
            self.preview.set_page_mode(!paged);
        }
    }

    fn backstage(&mut self, ui: &mut Ui, all: &[Cmd], state: &State, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        for g in ["Document", "Save", "Export", "Import", "Exit"] {
            ui.vertical(|ui| {
                for c in all.iter().filter(|c| c.tab == Tab::File && c.group == g) {
                    button(ui, c, state, false, false, &Self::shortcut_text(&ctx, c.action), actions);
                }
                if g == "Document" {
                    crate::autosave::recent_menu(ui, self.autosave.as_ref().map(|a| &a.recent), actions);
                }
                ui.label(RichText::new(g).small().weak());
            });
            ui.separator();
        }
    }
}
