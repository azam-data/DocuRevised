//! The page setup dialog (P4-S3, extended in P9-S6): paper, orientation and
//! margins; header and footer in three parts with fields; page number style;
//! watermark; logo; report date. The same dialog edits a section break's setup,
//! with a page number restart.

use eframe::egui::{self, Color32, ComboBox, DragValue, RichText, Ui};
use ledger_model::{BlockId, PageNumbers, PageSetup, Paper};

use crate::app::{FilePicker, LedgerApp};
use crate::session::{PageChange, Session};

/// What the dialog edits.
#[derive(Debug, Clone, PartialEq)]
pub struct PageDraft {
    pub section: Option<BlockId>,
    pub page: PageSetup,
    pub restart: bool,
    pub restart_at: u32,
    pub report_date: String,
    pub logo: Option<Vec<u8>>,
}

impl PageDraft {
    /// The document's own setup.
    pub fn document(s: &Session) -> Self {
        Self {
            section: None,
            page: s.doc.page.clone(),
            restart: false,
            restart_at: 1,
            report_date: s.doc.meta.report_date.clone().unwrap_or_default(),
            logo: None,
        }
    }

    /// A section break's setup.
    pub fn section(s: &Session, id: BlockId) -> Option<Self> {
        let i = s.doc.block_index(id)?;
        let ledger_model::BlockKind::SectionBreak { page, restart_at } = &s.doc.blocks[i].kind else { return None };
        Some(Self {
            section: Some(id),
            page: (**page).clone(),
            restart: restart_at.is_some(),
            restart_at: restart_at.unwrap_or(1),
            ..Self::document(s)
        })
    }

    pub fn change(&self) -> PageChange {
        PageChange {
            section: self.section,
            page: self.page.clone(),
            restart_at: self.restart.then_some(self.restart_at),
            report_date: self.report_date.clone(),
            logo: self.logo.clone(),
        }
    }
}

const FIELDS: [(&str, &str); 4] = [("Title", "{title}"), ("Date", "{date}"), ("Page", "{page}"), ("Pages", "{pages}")];

/// A header or footer part: a text box and buttons that add a field.
fn part(ui: &mut Ui, label: &str, text: &mut String) {
    let l = ui.label(label);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(text).desired_width(200.0)).labelled_by(l.id);
        for (name, token) in FIELDS {
            if ui.small_button(name).on_hover_text(format!("Add the {} field", name.to_lowercase())).clicked() {
                text.push_str(token);
            }
        }
    });
    ui.end_row();
}

/// The dialog's fields.
pub fn form(ui: &mut Ui, d: &mut PageDraft, picker: &mut dyn FilePicker) {
    {
        page_form(ui, &mut d.page);
        ui.separator();
        egui::Grid::new("page_more_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            let r = &mut d.page.running;
            part(ui, "Header centre", &mut r.header_center);
            part(ui, "Header right", &mut r.header_right);
            part(ui, "Footer centre", &mut r.footer_center);
            part(ui, "Footer right", &mut r.footer_right);
            let l = ui.label("Page numbers");
            ComboBox::from_id_salt("page_numbers")
                .selected_text(r.numbers.name())
                .show_ui(ui, |ui| {
                    for n in PageNumbers::ALL {
                        ui.selectable_value(&mut r.numbers, n, n.name());
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            ui.label("Logo");
            ui.horizontal(|ui| {
                let has = d.logo.is_some() || d.page.running.logo.is_some();
                ui.label(if has { "A picture at the left of the header" } else { "None" });
                if ui.button("Choose…").clicked()
                    && let Some(bytes) = picker.pick_image().and_then(|p| std::fs::read(p).ok())
                {
                    d.logo = Some(bytes);
                }
                if has && ui.button("Remove").clicked() {
                    d.logo = None;
                    d.page.running.logo = None;
                }
            });
            ui.end_row();
            let l = ui.label("Watermark");
            ui.add(egui::TextEdit::singleline(&mut d.page.watermark).hint_text("DRAFT, Confidential").desired_width(200.0))
                .labelled_by(l.id);
            ui.end_row();
            if d.section.is_some() {
                ui.label("");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut d.restart, "Restart page numbers at");
                    ui.add_enabled(d.restart, DragValue::new(&mut d.restart_at).range(1..=9999));
                });
                ui.end_row();
            } else {
                let l = ui.label("Report date");
                ui.add(egui::TextEdit::singleline(&mut d.report_date).hint_text("YYYY-MM-DD").desired_width(120.0))
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    }
}

impl LedgerApp {
    /// Section setup of the selected section break, else the document's page setup.
    pub(crate) fn page_setup_dialog(&mut self) {
        let section = self.editor.current.and_then(|c| PageDraft::section(&self.session, c.block()));
        let draft = section.unwrap_or_else(|| PageDraft::document(&self.session));
        self.dialog = Some(crate::dialogs::Dialog::PageSetup(draft));
    }

    /// Insert > Section break after the current block.
    pub(crate) fn insert_section_break(&mut self) {
        let after = self.editor.current.map(|c| c.block());
        if let Some(id) = self.session.insert_section_break(after) {
            self.editor.focus = Some(crate::session::Caret::Block(id));
        }
    }
}

/// Paper, orientation, margins and the P4-S3 header and footer.
fn page_form(ui: &mut Ui, page: &mut PageSetup) {
    egui::Grid::new("page_setup_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let label = ui.label("Paper");
        ComboBox::from_id_salt("paper")
            .selected_text(match page.paper {
                Paper::A4 => "A4 (210 × 297 mm)",
                Paper::Letter => "Letter (8.5 × 11 in)",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut page.paper, Paper::A4, "A4 (210 × 297 mm)");
                ui.selectable_value(&mut page.paper, Paper::Letter, "Letter (8.5 × 11 in)");
            })
            .response
            .labelled_by(label.id);
        ui.end_row();

        ui.label("Orientation");
        ui.horizontal(|ui| {
            ui.radio_value(&mut page.landscape, false, "Portrait");
            ui.radio_value(&mut page.landscape, true, "Landscape");
        });
        ui.end_row();

        let m = &mut page.margins;
        for (label, v) in [
            ("Top margin", &mut m.top_mm),
            ("Bottom margin", &mut m.bottom_mm),
            ("Left margin", &mut m.left_mm),
            ("Right margin", &mut m.right_mm),
        ] {
            ui.label(label);
            ui.add(DragValue::new(v).range(0.0..=100.0).speed(0.5).suffix(" mm"));
            ui.end_row();
        }

        ui.label("Text width");
        ui.label(RichText::new(format!("{:.1} mm", page.text_width_mm())).color(Color32::GRAY));
        ui.end_row();

        let r = &mut page.running;
        let l = ui.label("Header text");
        ui.add(egui::TextEdit::singleline(&mut r.header).desired_width(260.0)).labelled_by(l.id);
        ui.end_row();
        let l = ui.label("Footer text");
        ui.add(egui::TextEdit::singleline(&mut r.footer).desired_width(260.0)).labelled_by(l.id);
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut r.page_numbers, "Page numbers (Page x of y)");
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut r.first_page_different, "No header on first page");
        ui.end_row();
    });
}
