//! Modal dialogs: page setup, unsaved changes, insert table, table properties, table style.

use eframe::egui::{self, Button, ComboBox, DragValue, Key, Ui};
use ledger_model::{Borders, PageSetup, Shading, TableId, TableKind, TableStyle};

use crate::app::{Action, LedgerApp, Next};
use crate::format_dialog::FormatDraft;
use crate::session::{Caret, Session};
use crate::table_edit::{MAX_NEW_COLS, MAX_NEW_ROWS, NewTable, TableProps};

pub(crate) enum Dialog {
    PageSetup(crate::page_setup_ui::PageDraft),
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
    /// File > New period, then the issues or changes list (P9-S7).
    Roll(crate::roll_ui::RollDraft),
    List(crate::roll_ui::ListDraft),
    /// What an import changed or left out (P12-S1).
    ImportReport(Vec<String>),
    /// What a refresh did (P12-S3).
    Report { title: &'static str, lines: Vec<String> },
    /// Table Design > Link to file (P12-S3).
    LinkFile(crate::refresh_ui::LinkDraft),
    /// Which sheets and rows of a workbook to import (P12-S2).
    ImportSheets(crate::import_ui::SheetDraft),
    /// Find and replace; New from template (P9-S9).
    Find(crate::find_ui::FindDraft),
    Template(crate::find_ui::TemplateDraft),
    /// Font and Paragraph (P9-S10).
    Font(crate::format_ui::FontDraft),
    Para(crate::format_ui::ParaDraft),
    /// Insert > Link, Symbol, Shape (P9-S11), shown by `insert_ui`.
    Link(crate::insert_ui::LinkDraft),
    Symbol(crate::insert_ui::SymbolDraft),
    Shape(crate::insert_ui::ShapeDraft),
    /// References > Names (P11-S6).
    Names(crate::names_ui::NamesDraft),
    /// Table Design > Conditional format (P11-S7).
    Rules(crate::rules_ui::RulesDraft),
    /// View > Non-printing tables (P11-S9).
    Unprinted,
    /// Table Design > Borders…, Fill colour… (P9-S12), shown by `cells_ui`.
    Borders(crate::cells_ui::BordersDraft),
    /// File > PDF options… (P10-S2), shown by `pdf_ui`.
    PdfOptions(ledger_layout::PdfSettings),
    Fill(crate::cells_ui::FillDraft),
    /// A newer version is available, or the answer to "Check for updates" (P17-S2).
    Update(crate::update_ui::Offer),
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
        if self.dialog.is_none()
            && let Some(r) = self.session.open_report.take()
        {
            self.show_refresh(r);
        }
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let mut close = false;
        match dialog {
            Dialog::Link(_) | Dialog::Symbol(_) | Dialog::Shape(_) => {
                if let Some(d) = self.dialog.take() {
                    self.dialog = self.insert_dialog(ctx, d);
                }
                return;
            }
            Dialog::ImportSheets(_) => {
                if let Some(Dialog::ImportSheets(d)) = self.dialog.take() {
                    self.dialog = self.sheets_dialog(ctx, d);
                }
                return;
            }
            Dialog::Unprinted => {
                self.dialog = self.unprinted_dialog(ctx);
                return;
            }
            Dialog::Rules(_) => {
                if let Some(d) = self.dialog.take() {
                    self.dialog = self.rules_dialog(ctx, d);
                }
                return;
            }
            Dialog::Names(_) => {
                if let Some(d) = self.dialog.take() {
                    self.dialog = self.names_dialog(ctx, d);
                }
                return;
            }
            Dialog::PdfOptions(_) => {
                if let Some(Dialog::PdfOptions(d)) = self.dialog.take() {
                    self.dialog = self.pdf_dialog(ctx, d);
                }
                return;
            }
            Dialog::Update(_) => {
                if let Some(Dialog::Update(d)) = self.dialog.take() {
                    self.dialog = self.update_dialog(ctx, d);
                }
                return;
            }
            Dialog::Borders(_) | Dialog::Fill(_) => {
                if let Some(d) = self.dialog.take() {
                    self.dialog = self.cells_dialog(ctx, d);
                }
                return;
            }
            Dialog::PageSetup(draft) => {
                let mut apply = false;
                let title = if draft.section.is_some() { "Section setup" } else { "Page setup" };
                crate::modal::show(ctx, "page_setup", title, |ui| {
                    crate::page_setup_ui::form(ui, draft, &mut *self.picker);
                    let problem = (!draft.page.is_valid())
                        .then(|| format!("The text area must be at least {} mm each way.", PageSetup::MIN_TEXT_MM));
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply {
                    let change = draft.change();
                    self.session.change_page(change);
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
            Dialog::Font(draft) => {
                let mut apply = false;
                let problem = draft.problem();
                crate::modal::show(ctx, "font", "Font", |ui| {
                    crate::format_ui::font_form(ui, draft);
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply {
                    let d = draft.clone();
                    self.apply_font(&d);
                }
            }
            Dialog::Para(draft) => {
                let mut apply = false;
                let problem = draft.format().err();
                crate::modal::show(ctx, "paragraph", "Paragraph", |ui| {
                    crate::format_ui::para_form(ui, draft);
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply && let Ok(f) = draft.format() {
                    self.apply_para(f);
                }
            }
            Dialog::Find(draft) => {
                let mut ask = None;
                crate::modal::show(ctx, "find", "Find and replace", |ui| {
                    ask = crate::find_ui::find_form(ui, draft);
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
                if let Some(a) = ask {
                    let mut d = std::mem::take(draft);
                    let go = matches!(a, crate::find_ui::FindAsk::GoTo(_));
                    self.find_ask(&mut d, a);
                    if go {
                        close = true;
                    } else {
                        self.dialog = Some(Dialog::Find(d));
                    }
                }
            }
            Dialog::Template(draft) => {
                let (mut apply, mut file) = (false, false);
                let chosen = draft.chosen;
                crate::modal::show(ctx, "template", "New from template", |ui| {
                    crate::find_ui::template_form(ui, draft);
                    if ui.button("From a template file…").clicked() {
                        file = true;
                    }
                    ok_cancel(ui, None, &mut apply, &mut close);
                });
                if file {
                    self.dialog = None;
                    self.new_from_template_file();
                    return;
                }
                if apply {
                    self.new_from_template(chosen);
                }
            }
            Dialog::Roll(draft) => {
                let mut apply = false;
                let problem = ledger_model::dates::parse(&draft.opts.report_date)
                    .is_none()
                    .then(|| "Write the report date as YYYY-MM-DD.".to_string());
                crate::modal::show(ctx, "new_period", "New period", |ui| {
                    crate::roll_ui::roll_form(ui, draft);
                    ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply {
                    let d = crate::roll_ui::RollDraft { opts: draft.opts.clone() };
                    if let Some(list) = self.apply_new_period(&d) {
                        self.dialog = Some(Dialog::List(list));
                        return;
                    }
                }
            }
            Dialog::List(draft) => {
                let mut go = None;
                let mut export = None;
                let title = match (draft.compare, draft.export) {
                    (true, _) => "Changes since last month",
                    (false, Some(_)) => "Before you export",
                    (false, None) => "Roll-forward checklist",
                };
                crate::modal::show(ctx, "roll_list", title, |ui| {
                    go = crate::roll_ui::list_form(ui, draft);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if let Some(a) = draft.export
                            && ui.button("Export anyway").clicked()
                        {
                            export = Some(a);
                        }
                        if ui.button(if draft.export.is_some() { "Cancel" } else { "Close" }).clicked() {
                            close = true;
                        }
                    });
                });
                if let Some(a) = export {
                    self.dialog = None;
                    self.export_now(a);
                    return;
                }
                if let Some(b) = go {
                    self.go_to_listed(b);
                    close = true;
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
            Dialog::ImportReport(lines) => {
                close = crate::import_ui::report(ctx, "Import report", "Imported. These things changed or were left out:", lines);
            }
            Dialog::Report { title, lines } => close = crate::import_ui::report(ctx, title, "", lines),
            Dialog::LinkFile(_) => {
                if let Some(Dialog::LinkFile(d)) = self.dialog.take() {
                    self.dialog = self.link_file_dialog(ctx, d);
                }
                return;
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
pub(crate) fn ok_cancel(ui: &mut Ui, problem: Option<String>, apply: &mut bool, close: &mut bool) {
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
            ui.checkbox(&mut style.footing, "Footing check: the totals row must equal the rounded numbers above it");
        });
        ui.end_row();
        let label = ui.label("Display unit");
        crate::checks_ui::unit_pick(ui, "table_unit", &mut style.display_unit, "As the document").labelled_by(label.id);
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

