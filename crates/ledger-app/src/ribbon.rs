//! The ribbon (P8-S9, S10): tabs, groups of buttons read from the command
//! registry, the Quick Access Toolbar, backstage File tab, minimise,
//! contextual Table and Chart tabs, command search and KeyTips.

use eframe::egui::{self, Align2, Button, Color32, FontId, Key, Rect, RichText, Role, Ui, WidgetInfo};

use crate::app::{Action, LedgerApp};
use crate::commands::{self, Cmd, State, Tab};

/// Below this width groups collapse to icons.
const NARROW: f32 = 1000.0;

/// Where the Alt key sequence has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyTips {
    #[default]
    Off,
    /// Letters on the tabs.
    Tabs,
    /// Letters on the buttons of one tab.
    Buttons(Tab),
}

#[derive(Debug, Clone, Default)]
pub struct Ribbon {
    pub tab: Tab,
    pub minimised: bool,
    /// A tab was clicked while minimised: show its body until something runs.
    peek: bool,
    pub search: String,
    pub keytips: KeyTips,
    alt_down: bool,
    alt_used: bool,
}

impl Ribbon {
    pub fn select(&mut self, tab: Tab) {
        self.tab = tab;
        self.peek = self.minimised;
    }
}

struct Look<'a> {
    state: &'a State,
    compact: bool,
    /// Key tip letters for the buttons on show, when they are on.
    tips: Vec<(char, Action)>,
}

fn badge(ui: &Ui, rect: Rect, letter: char) {
    let p = ui.painter();
    let at = rect.center_bottom();
    let r = Rect::from_center_size(at, egui::vec2(16.0, 14.0));
    p.rect_filled(r, 3.0, Color32::from_rgb(40, 40, 40));
    p.text(r.center(), Align2::CENTER_CENTER, letter, FontId::proportional(11.0), Color32::WHITE);
}

fn button(ui: &mut Ui, c: &Cmd, look: &Look, selected: bool, tip: &str, actions: &mut Vec<Action>) {
    let enabled = look.state.enabled(c.action);
    let label = if look.compact { c.icon } else { c.name };
    let resp = ui.add_enabled(enabled, Button::selectable(selected, label));
    if look.compact {
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, c.name));
    }
    if let Some((letter, _)) = look.tips.iter().find(|(_, a)| *a == c.action) {
        badge(ui, resp.rect, *letter);
    }
    let hover = if tip.is_empty() { c.name.to_string() } else { format!("{} ({tip})", c.name) };
    if resp.on_hover_text(hover).clicked() {
        actions.push(c.action);
    }
}

impl LedgerApp {
    /// Alt then a tab letter then a button letter. Returns the actions it ran.
    fn key_tips(&mut self, ctx: &egui::Context, r: &mut Ribbon, state: &State, all: &[Cmd], shown: &[Tab], actions: &mut Vec<Action>) {
        let (alt, keys): (bool, Vec<Key>) = ctx.input(|i| {
            let keys = i.events.iter().filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, repeat: false, .. } => Some(*key),
                _ => None,
            });
            (i.modifiers.alt, keys.collect())
        });
        if alt && !r.alt_down {
            (r.alt_down, r.alt_used) = (true, false);
        }
        if alt && !keys.is_empty() {
            r.alt_used = true;
        }
        if !alt && r.alt_down {
            r.alt_down = false;
            if !r.alt_used {
                r.keytips = if r.keytips == KeyTips::Off { KeyTips::Tabs } else { KeyTips::Off };
            }
            return;
        }
        if r.keytips == KeyTips::Off || self.dialog.is_some() {
            return;
        }
        // The keys belong to the tips now: nothing reaches the page.
        let consumed = ctx.input_mut(|i| {
            let any = i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_)));
            i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)));
            any
        });
        if !consumed {
            return;
        }
        for key in keys {
            if key == Key::Escape {
                r.keytips = if matches!(r.keytips, KeyTips::Buttons(_)) { KeyTips::Tabs } else { KeyTips::Off };
                continue;
            }
            match r.keytips {
                KeyTips::Tabs => {
                    if let Some(t) = shown.iter().find(|t| Key::from_name(&t.key_tip().to_string()) == Some(key)) {
                        r.select(*t);
                        r.keytips = KeyTips::Buttons(*t);
                    }
                }
                KeyTips::Buttons(t) => {
                    let cmds: Vec<Cmd> = all.iter().copied().filter(|c| c.tab == t).collect();
                    let hit = commands::key_tips(&cmds).into_iter().find(|(l, _)| Key::from_name(&l.to_string()) == Some(key));
                    if let Some((_, a)) = hit
                        && state.enabled(a)
                    {
                        actions.push(a);
                        r.keytips = KeyTips::Off;
                    }
                }
                KeyTips::Off => {}
            }
        }
    }

    /// The ribbon panel. Replaces the menu bar and toolbar in page mode.
    pub(crate) fn ribbon(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let state = self.command_state();
        let all = commands::all();
        let ctx = ui.ctx().clone();
        let tip = |a: Action| Self::shortcut_text(&ctx, a);
        let compact = ui.available_width() < NARROW;
        let shown = Tab::shown(&state);
        let mut r = self.ribbon.clone();
        if !shown.contains(&r.tab) {
            r.select(Tab::Home);
        }
        self.key_tips(&ctx, &mut r, &state, &all, &shown, actions);
        let tab_tips = r.keytips == KeyTips::Tabs;
        let tips = match r.keytips {
            KeyTips::Buttons(t) => commands::key_tips(&all.iter().copied().filter(|c| c.tab == t).collect::<Vec<_>>()),
            _ => vec![],
        };
        let look = Look { state: &state, compact, tips };

        ui.horizontal(|ui| {
            // Quick Access Toolbar.
            for a in [Action::Save, Action::Undo, Action::Redo] {
                if a == Action::Save && r.tab == Tab::File {
                    continue;
                }
                if let Some(c) = commands::find(a) {
                    button(ui, &c, &Look { tips: vec![], state: &state, compact: false }, false, &tip(a), actions);
                }
            }
            ui.separator();
            for t in &shown {
                let text = if t.contextual() {
                    RichText::new(t.name()).color(ui.visuals().hyperlink_color)
                } else {
                    RichText::new(t.name())
                };
                let resp = ui.selectable_label(r.tab == *t, text);
                if tab_tips {
                    badge(ui, resp.rect, t.key_tip());
                }
                if resp.clicked() {
                    r.select(*t);
                }
            }
            ui.separator();
            let box_label = ui.label("Search commands");
            let edit = egui::TextEdit::singleline(&mut r.search).desired_width(150.0).hint_text("Search commands");
            let found = ui.add(edit).labelled_by(box_label.id);
            if found.lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter))
                && let Some(c) = commands::search(&r.search, &state).into_iter().find(|c| state.enabled(c.action))
            {
                actions.push(c.action);
                r.search.clear();
            }
            if found.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                r.search.clear();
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

        if !r.search.is_empty() {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let hits = commands::search(&r.search, &state);
                if hits.is_empty() {
                    ui.label("No command matches.");
                }
                for c in hits.iter().take(12) {
                    button(ui, c, &Look { tips: vec![], state: &state, compact: false }, false, &tip(c.action), actions);
                }
            });
        } else if !r.minimised || r.peek || r.tab == Tab::File {
            ui.separator();
            // Groups keep their width and scroll sideways when the tab holds more
            // than the window: squeezed, they would wrap into a tall column.
            egui::ScrollArea::horizontal().id_salt("ribbon_body").show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    if r.tab == Tab::File {
                        self.backstage(ui, &all, &look, actions);
                    } else {
                        self.tab_body(ui, r.tab, &all, &look, actions);
                    }
                });
            });
        }
        if !actions.is_empty() {
            r.peek = false;
            if !r.search.is_empty() {
                r.search.clear();
            }
        }
        self.ribbon = r;
    }

    fn tab_body(&mut self, ui: &mut Ui, tab: Tab, all: &[Cmd], look: &Look, actions: &mut Vec<Action>) {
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
                // A big group wraps into rows 420 wide; a small one keeps one row.
                let wide = items.len() > 6 && !look.compact;
                if wide {
                    ui.set_max_width(420.0);
                } else {
                    ui.set_min_width(ui.available_width().min(40.0 * items.len() as f32));
                }
                let row = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui)| {
                    if wide { ui.horizontal_wrapped(|ui| f(ui)) } else { ui.horizontal(|ui| f(ui)) }
                };
                row(ui, &mut |ui: &mut Ui| {
                    for c in &items {
                        let on = c.action == Action::ShowFormulas && self.session.show_formulas
                            || c.action == Action::More(crate::more_actions::More::Look(crate::appearance::LookCmd::HighContrast))
                                && self.look.high_contrast
                            || c.action == Action::More(crate::more_actions::More::Spell(crate::spell_ui::SpellCmd::Language(self.session.doc.language)));
                        button(ui, c, look, on, &Self::shortcut_text(&ctx, c.action), actions);
                    }
                    if tab == Tab::View && g == "Zoom" {
                        self.view_extras(ui);
                    }
                });
                ui.label(RichText::new(g).small().weak());
            });
            ui.separator();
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

    fn backstage(&mut self, ui: &mut Ui, all: &[Cmd], look: &Look, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        for g in ["Document", "Save", "Export", "Import", "Help", "Exit"] {
            ui.vertical(|ui| {
                for c in all.iter().filter(|c| c.tab == Tab::File && c.group == g) {
                    let on = c.action == Action::More(crate::more_actions::More::Help(crate::update_ui::HelpCmd::AtStart))
                        && self.updates.at_start();
                    button(ui, c, look, on, &Self::shortcut_text(&ctx, c.action), actions);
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
