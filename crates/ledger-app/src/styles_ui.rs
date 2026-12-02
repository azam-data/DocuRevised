//! Format > Styles (P9-S1): pick a style, change its look; OK applies the whole
//! sheet as one undo step, and every paragraph in that style follows.

use eframe::egui::{self, ComboBox, DragValue, Ui};
use ledger_model::{Alignment, CharStyleName, FontFamily, NORMAL, Rgb, StyleSheet};

/// What the list on the left selects.
#[derive(Debug, Clone, PartialEq)]
pub enum Picked {
    Para(String),
    Char(CharStyleName),
}

pub struct StylesDraft {
    pub sheet: StyleSheet,
    pub picked: Picked,
    /// The colour field's text while it is typed.
    color: String,
}

impl StylesDraft {
    pub fn new(sheet: &StyleSheet, current: Option<String>) -> Self {
        let name = current.unwrap_or_else(|| NORMAL.to_string());
        let color = sheet.para(&name).color.hex();
        Self { sheet: sheet.clone(), picked: Picked::Para(name), color }
    }

    fn pick(&mut self, p: Picked) {
        self.color = match &p {
            Picked::Para(n) => self.sheet.para(n).color.hex(),
            Picked::Char(c) => self.sheet.char(*c).color.map(Rgb::hex).unwrap_or_default(),
        };
        self.picked = p;
    }

    /// A problem that keeps OK disabled.
    pub fn problem(&self) -> Option<String> {
        let ok = self.color.trim().is_empty() && matches!(self.picked, Picked::Char(_)) || Rgb::parse(&self.color).is_some();
        (!ok).then(|| "Colour must be six hex digits, such as 1F3864.".to_string())
    }
}

fn font_pick(ui: &mut Ui, font: &mut FontFamily) {
    let l = ui.label("Font");
    ComboBox::from_id_salt("style_font")
        .selected_text(font.name())
        .show_ui(ui, |ui| {
            for f in FontFamily::ALL {
                ui.selectable_value(font, f, f.name());
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
}

fn color_field(ui: &mut Ui, text: &mut String) -> Option<Rgb> {
    let l = ui.label("Colour (hex)");
    ui.add(egui::TextEdit::singleline(text).desired_width(80.0)).labelled_by(l.id);
    ui.end_row();
    Rgb::parse(text)
}

pub fn form(ui: &mut Ui, d: &mut StylesDraft) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.label("Paragraph styles");
            for name in d.sheet.names() {
                let on = d.picked == Picked::Para(name.clone());
                if ui.selectable_label(on, &name).clicked() {
                    d.pick(Picked::Para(name));
                }
            }
            ui.separator();
            ui.label("Character styles");
            for c in CharStyleName::ALL {
                if ui.selectable_label(d.picked == Picked::Char(c), c.name()).clicked() {
                    d.pick(Picked::Char(c));
                }
            }
        });
        ui.separator();
        egui::Grid::new("style_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| match d.picked.clone() {
            Picked::Para(name) => {
                let mut s = d.sheet.para(&name);
                font_pick(ui, &mut s.font);
                let l = ui.label("Size");
                ui.add(DragValue::new(&mut s.size_pt).range(5.0..=96.0).speed(0.25).suffix(" pt")).labelled_by(l.id);
                ui.end_row();
                if let Some(c) = color_field(ui, &mut d.color) {
                    s.color = c;
                }
                ui.label("");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.bold, "Bold");
                    ui.checkbox(&mut s.italic, "Italic");
                });
                ui.end_row();
                for (label, v, max) in [
                    ("Space before", &mut s.space_before_pt, 72.0),
                    ("Space after", &mut s.space_after_pt, 72.0),
                ] {
                    let l = ui.label(label);
                    ui.add(DragValue::new(v).range(0.0..=max).speed(0.5).suffix(" pt")).labelled_by(l.id);
                    ui.end_row();
                }
                if name != NORMAL {
                    let l = ui.label("Left indent");
                    ui.add(DragValue::new(&mut s.indent_mm).range(0.0..=80.0).speed(0.5).suffix(" mm")).labelled_by(l.id);
                    ui.end_row();
                }
                let l = ui.label("First line indent");
                ui.add(DragValue::new(&mut s.first_line_mm).range(0.0..=40.0).speed(0.5).suffix(" mm")).labelled_by(l.id);
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut s.keep_with_next, "Keep with next");
                ui.end_row();
                if name != NORMAL {
                    let l = ui.label("Alignment");
                    let shown = match s.align {
                        None => "As the paragraph",
                        Some(Alignment::Left) => "Left",
                        Some(Alignment::Center) => "Centre",
                        Some(Alignment::Right) => "Right",
                        Some(Alignment::Justify) => "Justify",
                    };
                    ComboBox::from_id_salt("style_align")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut s.align, None, "As the paragraph");
                            ui.selectable_value(&mut s.align, Some(Alignment::Left), "Left");
                            ui.selectable_value(&mut s.align, Some(Alignment::Center), "Centre");
                            ui.selectable_value(&mut s.align, Some(Alignment::Right), "Right");
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                }
                d.sheet.paragraph.insert(name, s);
            }
            Picked::Char(c) => {
                let mut s = d.sheet.char(c);
                ui.label("");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.bold, "Bold");
                    ui.checkbox(&mut s.italic, "Italic");
                });
                ui.end_row();
                s.color = color_field(ui, &mut d.color);
                d.sheet.character.insert(c, s);
            }
        });
    });
    ui.label(egui::RichText::new("Every paragraph in a style changes with it.").weak());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_colour_keeps_ok_disabled() {
        let mut d = StylesDraft::new(&StyleSheet::default(), Some("Title".into()));
        assert!(d.problem().is_none());
        d.color = "red".into();
        assert!(d.problem().is_some());
        d.pick(Picked::Char(CharStyleName::Strong));
        assert!(d.problem().is_none(), "no colour is fine for a character style");
    }
}
