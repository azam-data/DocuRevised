//! Modal dialogs: page setup, unsaved changes, insert table, table properties, table style.

use eframe::egui::{self, Button, Color32, ComboBox, DragValue, Key, RichText, Ui};
use ledger_model::{Borders, PageSetup, Paper, Shading, TableId, TableKind, TableStyle};

use crate::app::{Action, LedgerApp, Next};
use crate::format_dialog::FormatDraft;
use crate::session::{Caret, Session};
use crate::table_edit::{MAX_NEW_COLS, MAX_NEW_ROWS, NewTable, TableProps};

pub(crate) enum Dialog {
    PageSetup(PageSetup),
    UnsavedChanges(Next),
    InsertTable(NewTable),
    TableProps(TableId, TableProps),
    TableStyle(TableId, TableStyle),
    NumberFormat(FormatDraft),
    Chart(crate::chart_dialog::ChartDraft),
    /// Recovery files found at start-up, newest first.
    Recovery(Vec<crate::recovery::Found>),
    /// A file that is damaged, with a readable backup: offer to open the backup.
    OpenBackup(std::path::PathBuf),
    /// Another Ledger window has this file open (path, who).
    InUse(std::path::PathBuf, String),
    /// Format > Styles (P9-S1).
    Styles(crate::styles_ui::StylesDraft),
    /// Picture properties (P9-S3).
    Picture(crate::images_ui::PictureDraft),
    /// Insert > Cross-reference (P9-S4).
    CrossRef(crate::captions_ui::CrossRefDraft),
    /// Insert or edit a footnote (P9-S5).
    Footnote(crate::captions_ui::NoteDraft),
}

impl Dialog {
    pub(crate) fn insert_table(session: &Session) -> Self {
        Dialog::InsertTable(NewTable {
            name: session.suggest_table_name(),
            kind: TableKind::Computational,
            rows: 4,
            cols: 3,
            header_rows: 1,
        })
    }
}

impl LedgerApp {
    /// Open Table properties or Table style for the current table.
    pub(crate) fn table_dialog(&mut self, action: Action) {
        let table = self.editor.current.and_then(|c| self.session.table_of_block(c.block()));
        let Some(t) = table.and_then(|t| self.session.doc.tables.get(&t)).filter(|_| !self.session.is_read_only())
        else {
            return;
        };
        self.dialog = match action {
            Action::TableStyle => Some(Dialog::TableStyle(t.id, t.style.clone())),
            _ => self.session.table_props(t.id).map(|p| Dialog::TableProps(t.id, p)),
        };
    }

    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let mut close = false;
        match dialog {
            Dialog::PageSetup(draft) => {
                let mut apply = false;
                crate::modal::show(ctx, "page_setup", "Page setup", |ui| {
                    page_setup_form(ui, draft);
                    let valid = draft.is_valid();
                    if !valid {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            format!("The text area must be at least {} mm each way.", PageSetup::MIN_TEXT_MM),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(valid, Button::new("OK")).clicked() {
                            apply = true;
                            close = true;
                        }
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                    });
                });
                if apply {
                    let page = draft.clone();
                    self.session.set_page(page);
                }
            }
            Dialog::Styles(draft) => {
                let mut apply = false;
                let problem = draft.problem();
                crate::modal::show(ctx, "styles", "Styles", |ui| {
                    crate::styles_ui::form(ui, draft);
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply {
                    let sheet = draft.sheet.clone();
                    self.session.set_styles(sheet);
                }
            }
            Dialog::Picture(draft) => {
                let mut apply = false;
                crate::modal::show(ctx, "picture", "Picture properties", |ui| {
                    crate::images_ui::form(ui, &mut draft.spec);
                    ok_cancel(ui, None, &mut apply, &mut close);
                });
                if apply {
                    let (block, spec) = (draft.block, draft.spec.clone());
                    self.session.set_image(block, spec);
                    self.editor.focus = Some(Caret::Block(block));
                }
            }
            Dialog::CrossRef(draft) => {
                let mut apply = false;
                let problem = draft.chosen.is_none().then(|| "Choose a heading or caption.".to_string());
                crate::modal::show(ctx, "cross_ref", "Cross-reference", |ui| {
                    crate::captions_ui::form(ui, draft);
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply && let Some(i) = draft.chosen {
                    let (target, page) = (draft.targets[i].0, draft.page);
                    self.insert_cross_ref(target, page);
                }
            }
            Dialog::Footnote(draft) => {
                let mut apply = false;
                let title = if draft.at.is_some() { "Edit footnote" } else { "Insert footnote" };
                crate::modal::show(ctx, "footnote", title, |ui| {
                    let l = ui.label("Footnote text");
                    ui.add(egui::TextEdit::multiline(&mut draft.text).desired_rows(3).desired_width(360.0)).labelled_by(l.id);
                    ok_cancel(ui, None, &mut apply, &mut close);
                });
                if apply {
                    let d = std::mem::take(draft);
                    self.apply_footnote(d);
                }
            }
            Dialog::InsertTable(spec) => {
                let mut apply = false;
                let problem = self.session.table_name_problem(&spec.name, None);
                crate::modal::show(ctx, "insert_table", "Insert table", |ui| {
                    insert_table_form(ui, spec);
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply {
                    let after = self.editor.current.map(|c| c.block());
                    if let Some(block) = self.session.insert_table(after, spec) {
                        self.editor.focus = Some(Caret::Block(block));
                    }
                }
            }
            Dialog::TableProps(id, props) => {
                let mut apply = false;
                let id = *id;
                let problem = self.session.table_name_problem(&props.name, Some(id));
                let was = self.session.table_props(id).map(|p| p.kind);
                crate::modal::show(ctx, "table_props", "Table properties", |ui| {
                    table_props_form(ui, props);
                    if was == Some(TableKind::Computational) && props.kind == TableKind::Presentation {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            "Every cell keeps its content as plain text: numbers and formulas stop calculating.",
                        );
                    }
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply {
                    self.session.set_table_props(id, props);
                    if let Some(c) = self.editor.current {
                        self.editor.focus = Some(c);
                    }
                }
            }
            Dialog::TableStyle(id, style) => {
                let mut apply = false;
                crate::modal::show(ctx, "table_style", "Table style", |ui| {
                    table_style_form(ui, style);
                    ok_cancel(ui, None, &mut apply, &mut close);
                });
                if apply {
                    self.session.set_table_style(*id, style);
                    if let Some(c) = self.editor.current {
                        self.editor.focus = Some(c);
                    }
                }
            }
            Dialog::NumberFormat(draft) => {
                let mut apply = false;
                let problem = draft.problem();
                crate::modal::show(ctx, "number_format", "Number format", |ui| {
                    draft.form(ui);
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply {
                    let code = Some(draft.code.as_str());
                    self.session.set_number_format(draft.table, &draft.rows, &draft.cols, draft.scope, code);
                    if let Some(c) = self.editor.current {
                        self.editor.focus = Some(c);
                    }
                }
            }
            Dialog::Chart(draft) => {
                if crate::chart_dialog::show(ctx, draft, &self.session, &mut close) {
                    self.session.set_chart(draft.spec.clone());
                }
            }
            Dialog::Recovery(list) => {
                let Some(found) = list.first() else {
                    self.dialog = None;
                    return;
                };
                if let Some(choice) = crate::recovery_dialog::show(ctx, found, list.len() - 1) {
                    let found = list.remove(0);
                    let rest = list.is_empty();
                    self.recovery_choice(found, choice);
                    if rest || choice != crate::recovery_dialog::Choice::Discard {
                        self.dialog = None;
                    }
                    return;
                }
            }
            Dialog::InUse(path, who) => {
                let (path, who) = (path.clone(), who.clone());
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let mut choice = None;
                crate::modal::show(ctx, "in_use", "File is already open", |ui| {
                    ui.label(format!("{name} is open in another Ledger window ({who})."));
                    ui.label("Changing it in two places can lose work.");
                    ui.horizontal(|ui| {
                        if ui.button("Open read-only").clicked() {
                            choice = Some(true);
                        }
                        if ui.button("Open anyway").clicked() {
                            choice = Some(false);
                        }
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                    });
                });
                if let Some(read_only) = choice {
                    self.dialog = None;
                    if let Err(e) = self.session.open_anyway(&path, read_only) {
                        self.session.notice = Some(crate::session::Notice::Error(format!("Could not open: {e}")));
                    }
                    return;
                }
            }
            Dialog::OpenBackup(path) => {
                let path = path.clone();
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let age = std::fs::metadata(crate::session::backup_of(&path))
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .map(|d| crate::recovery::ago(d.as_secs()));
                let mut open = false;
                crate::modal::show(ctx, "open_backup", "This file is damaged", |ui| {
                    ui.label(format!("{name} cannot be read."));
                    match &age {
                        Some(a) => ui.label(format!("A backup of the previous version was saved {a}.")),
                        None => ui.label("A backup of the previous version exists."),
                    };
                    ui.horizontal(|ui| {
                        open = ui.button("Open backup").clicked();
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                    });
                });
                if open {
                    self.dialog = None;
                    if let Err(e) = self.session.open_backup(&path) {
                        self.session.notice = Some(crate::session::Notice::Error(format!("Could not open the backup: {e}")));
                    }
                    return;
                }
            }
            Dialog::UnsavedChanges(next) => {
                let next = *next;
                let mut choice = None;
                crate::modal::show(ctx, "unsaved", "Save changes?", |ui| {
                    ui.label("This document has changes that are not saved.");
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            choice = Some(true);
                        }
                        if ui.button("Don't save").clicked() {
                            choice = Some(false);
                        }
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                    });
                });
                if let Some(save) = choice {
                    self.dialog = None;
                    if !save || self.save(false) {
                        self.continue_with(ctx, next);
                    }
                    return;
                }
            }
        }
        if close {
            self.dialog = None;
        }
    }
}

/// OK (disabled while `problem` is shown) and Cancel; Escape cancels.
fn ok_cancel(ui: &mut Ui, problem: Option<String>, apply: &mut bool, close: &mut bool) {
    if let Some(p) = &problem {
        ui.colored_label(ui.visuals().error_fg_color, p);
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(problem.is_none(), Button::new("OK")).clicked() {
            *apply = true;
            *close = true;
        }
        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
            *close = true;
        }
    });
}

fn name_and_kind(ui: &mut Ui, name: &mut String, kind: &mut TableKind) {
    let label = ui.label("Table name");
    ui.add(egui::TextEdit::singleline(name).desired_width(220.0)).labelled_by(label.id);
    ui.end_row();
    ui.label("Kind");
    ui.vertical(|ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.radio_value(kind, TableKind::Computational, "Computational")
            .on_hover_text("A live spreadsheet: numbers and formulas");
        ui.radio_value(kind, TableKind::Presentation, "Presentation")
            .on_hover_text("A plain table of text, like a word processor's");
    });
    ui.end_row();
}

fn insert_table_form(ui: &mut Ui, spec: &mut NewTable) {
    egui::Grid::new("insert_table_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        name_and_kind(ui, &mut spec.name, &mut spec.kind);
        let label = ui.label("Rows");
        ui.add(DragValue::new(&mut spec.rows).range(1..=MAX_NEW_ROWS)).labelled_by(label.id);
        ui.end_row();
        let label = ui.label("Columns");
        ui.add(DragValue::new(&mut spec.cols).range(1..=MAX_NEW_COLS)).labelled_by(label.id);
        ui.end_row();
        let label = ui.label("Header rows");
        ui.add(DragValue::new(&mut spec.header_rows).range(0..=spec.rows as u32)).labelled_by(label.id);
        ui.end_row();
    });
}

fn table_props_form(ui: &mut Ui, props: &mut TableProps) {
    egui::Grid::new("table_props_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        name_and_kind(ui, &mut props.name, &mut props.kind);
        let label = ui.label("Header rows");
        ui.add(DragValue::new(&mut props.header_rows).range(0..=20)).labelled_by(label.id);
        ui.end_row();
    });
}

fn table_style_form(ui: &mut Ui, style: &mut TableStyle) {
    egui::Grid::new("table_style_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Font size");
        ui.horizontal(|ui| {
            let mut auto = style.font_pt.is_none();
            if ui.checkbox(&mut auto, "Automatic").changed() {
                style.font_pt = if auto { None } else { Some(10.0) };
            }
            if let Some(pt) = &mut style.font_pt {
                let range = TableStyle::MIN_FONT_PT..=TableStyle::MAX_FONT_PT;
                ui.add(DragValue::new(pt).range(range).speed(0.25).suffix(" pt"));
            }
        });
        ui.end_row();
        let label = ui.label("Borders");
        let borders = [
            (Borders::Grid, "Grid"),
            (Borders::Rows, "Rows only"),
            (Borders::Outline, "Outline"),
            (Borders::None, "None"),
        ];
        pick(ui, "borders", &mut style.borders, &borders).labelled_by(label.id);
        ui.end_row();
        let label = ui.label("Shading");
        let shading = [(Shading::Header, "Header rows"), (Shading::Banded, "Header and banded rows"), (Shading::None, "None")];
        pick(ui, "shading", &mut style.shading, &shading).labelled_by(label.id);
        ui.end_row();
        ui.label("Totals");
        ui.vertical(|ui| {
            ui.checkbox(&mut style.total_row, "Last row is a totals row (shaded, bold)");
            ui.checkbox(&mut style.total_col, "Last column is a totals column (shaded, bold)");
        });
        ui.end_row();
        let label = ui.label("Unit caption");
        let mut unit = style.unit.clone().unwrap_or_default();
        let resp = ui.add(egui::TextEdit::singleline(&mut unit).hint_text("figures in million")).labelled_by(label.id);
        if resp.changed() {
            style.unit = Some(unit);
        }
        ui.end_row();
    });
}

/// A drop-down of fixed choices.
fn pick<T: PartialEq + Copy>(ui: &mut Ui, id: &str, value: &mut T, choices: &[(T, &str)]) -> egui::Response {
    let shown = choices.iter().find(|(v, _)| v == value).map_or("", |(_, l)| l);
    ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (v, l) in choices {
                ui.selectable_value(value, *v, *l);
            }
        })
        .response
}

/// The fields of the page setup dialog.
fn page_setup_form(ui: &mut Ui, page: &mut PageSetup) {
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
