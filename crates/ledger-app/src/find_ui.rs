//! Find and replace, and New from template, in the app (P9-S9).

use eframe::egui::{self, RadioButton, ScrollArea, Ui};
use ledger_model::BlockId;

use crate::app::LedgerApp;
use crate::session::FindHit;

#[derive(Default)]
pub struct FindDraft {
    pub find: String,
    pub with: String,
    pub case: bool,
    pub hits: Vec<FindHit>,
    /// What the last Replace all did.
    pub done: Option<usize>,
}

/// What the Find and replace dialog asks for.
pub enum FindAsk {
    Search,
    ReplaceAll,
    GoTo(BlockId),
}

pub fn find_form(ui: &mut Ui, d: &mut FindDraft) -> Option<FindAsk> {
    let mut ask = None;
    egui::Grid::new("find_grid").num_columns(2).show(ui, |ui| {
        let l = ui.label("Find");
        if ui.text_edit_singleline(&mut d.find).labelled_by(l.id).changed() {
            ask = Some(FindAsk::Search);
        }
        ui.end_row();
        let l = ui.label("Replace with");
        ui.text_edit_singleline(&mut d.with).labelled_by(l.id);
        ui.end_row();
    });
    if ui.checkbox(&mut d.case, "Match case").changed() {
        ask = Some(FindAsk::Search);
    }
    let total: usize = d.hits.iter().map(|h| h.count).sum();
    ui.label(match (total, d.done) {
        (_, Some(n)) => format!("Replaced {n}."),
        (0, _) if !d.find.is_empty() => "Not found. Calculated values and formulas are not searched.".into(),
        (0, _) => String::new(),
        (n, _) => format!("{n} found in {} places.", d.hits.len()),
    });
    ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
        for h in &d.hits {
            ui.horizontal(|ui| {
                if ui.button("Go to").on_hover_text(h.place.clone()).clicked() {
                    ask = Some(FindAsk::GoTo(h.block));
                }
                ui.label(format!("{} ({})", h.place, h.count));
            });
        }
    });
    ui.separator();
    if ui.add_enabled(total > 0, egui::Button::new("Replace all")).clicked() {
        ask = Some(FindAsk::ReplaceAll);
    }
    ask
}

/// New from template: the built-in templates, or a file.
#[derive(Default)]
pub struct TemplateDraft {
    pub chosen: usize,
}

pub fn template_form(ui: &mut Ui, d: &mut TemplateDraft) {
    for (i, (name, _)) in ledger_model::templates::BUILT_IN.iter().enumerate() {
        if ui.add(RadioButton::new(d.chosen == i, *name)).clicked() {
            d.chosen = i;
        }
    }
}

impl LedgerApp {
    pub(crate) fn find_ask(&mut self, d: &mut FindDraft, ask: FindAsk) {
        match ask {
            FindAsk::Search => {
                d.hits = self.session.find(&d.find, d.case);
                d.done = None;
            }
            FindAsk::ReplaceAll => {
                d.done = Some(self.session.replace_all(&d.find, &d.with, d.case));
                d.hits = self.session.find(&d.find, d.case);
            }
            FindAsk::GoTo(b) => self.go_to_listed(b),
        }
    }

    /// Start a new document from built-in template `i`.
    pub(crate) fn new_from_template(&mut self, i: usize) {
        if let Some((_, make)) = ledger_model::templates::BUILT_IN.get(i) {
            self.session.replace_with(make());
            self.editor = crate::doc_view::EditorState::default();
        }
    }

    pub(crate) fn new_from_template_file(&mut self) {
        if let Some(path) = self.picker.pick_template()
            && self.session.new_from_template_file(&path)
        {
            self.editor = crate::doc_view::EditorState::default();
        }
    }

    pub(crate) fn save_template(&mut self) {
        let name = format!("{}.ldgt", self.session.doc.meta.title.trim());
        if let Some(path) = self.picker.pick_template_save(&name) {
            self.session.save_template(&path);
        }
    }
}
