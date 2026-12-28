//! The window: menu bar, editor column, status bar and dialogs.

use eframe::egui::{self, Align, Button, Key, KeyboardShortcut, Layout, Modifiers, RichText, Ui};
use ledger_model::{Alignment, Paper};

use crate::dialogs::Dialog;
use crate::doc_view::EditorState;
use crate::fonts;
use crate::grid::{self, TableAction};
use crate::rich::{StyleProp, diff};
use crate::session::{BlockType, Caret, NeedsName, Notice, Session, TextBlock};

pub use crate::picker::{FilePicker, NativePicker};

/// Something the user asked for from the menu or the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    New,
    Open,
    OpenSample,
    Save,
    SaveAs,
    ExportPdf,
    ExportXlsx,
    ExportDocx,
    ExportText,
    ExportMarkdown,
    ImportXlsx,
    /// Open entry `n` of File > Recent files.
    OpenRecent(usize),
    Quit,
    Undo,
    Redo,
    PageSetup,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Bold,
    Italic,
    Underline,
    Paragraph,
    Heading1,
    Heading2,
    Heading3,
    AlignLeft,
    AlignCenter,
    AlignRight,
    Justify,
    PageBreak,
    ParagraphBelow,
    MoveBlockUp,
    MoveBlockDown,
    DeleteBlock,
    InsertTable,
    InsertField,
    TableProperties,
    TableStyle,
    NumberFormat,
    ShowFormulas,
    Table(TableAction),
    Chart(crate::chart_dialog::ChartAction),
    /// Commands from Phase 9 on (`more_actions.rs`).
    More(crate::more_actions::More),
}

/// What to do once unsaved changes are dealt with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    New,
    Open,
    OpenSample,
    OpenRecent(usize),
    /// File > Import Word document (P12-S1).
    ImportDocx,
    /// File > Import HTML template (P12-S5).
    ImportHtml,
    /// A file handed over by the system (P16-S3).
    OpenFile,
    Quit,
}

const CTRL_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

/// Ctrl+Tab. On macOS too: Cmd+Tab belongs to the app switcher.
const TAB_SWITCH: Modifiers = if cfg!(target_os = "macos") { Modifiers::CTRL } else { Modifiers::COMMAND };

const SHORTCUTS: [(Action, Modifiers, Key); 27] = [
    // Most specific first: Ctrl+Shift+S before Ctrl+S, Ctrl+Shift+Z before Ctrl+Z,
    // Ctrl+Alt+0 before Ctrl+0.
    (Action::Paragraph, CTRL_ALT, Key::Num0),
    (Action::Heading1, CTRL_ALT, Key::Num1),
    (Action::Heading2, CTRL_ALT, Key::Num2),
    (Action::Heading3, CTRL_ALT, Key::Num3),
    (Action::MoveBlockUp, Modifiers::ALT.plus(Modifiers::SHIFT), Key::ArrowUp),
    (Action::MoveBlockDown, Modifiers::ALT.plus(Modifiers::SHIFT), Key::ArrowDown),
    (Action::SaveAs, Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S),
    (Action::Redo, Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z),
    (Action::New, Modifiers::COMMAND, Key::N),
    (Action::Open, Modifiers::COMMAND, Key::O),
    (Action::Save, Modifiers::COMMAND, Key::S),
    (Action::Undo, Modifiers::COMMAND, Key::Z),
    (Action::Redo, Modifiers::COMMAND, Key::Y),
    (Action::ZoomIn, Modifiers::COMMAND, Key::Equals),
    (Action::ZoomIn, Modifiers::COMMAND, Key::Plus),
    (Action::ZoomOut, Modifiers::COMMAND, Key::Minus),
    (Action::ZoomReset, Modifiers::COMMAND, Key::Num0),
    (Action::Bold, Modifiers::COMMAND, Key::B),
    (Action::Italic, Modifiers::COMMAND, Key::I),
    (Action::Underline, Modifiers::COMMAND, Key::U),
    (Action::AlignLeft, Modifiers::COMMAND, Key::L),
    (Action::AlignCenter, Modifiers::COMMAND, Key::E),
    (Action::AlignRight, Modifiers::COMMAND, Key::R),
    (Action::Justify, Modifiers::COMMAND, Key::J),
    (Action::PageBreak, Modifiers::COMMAND, Key::Enter),
    (Action::More(crate::more_actions::More::Link), Modifiers::COMMAND, Key::K),
    (Action::More(crate::more_actions::More::DataView), TAB_SWITCH, Key::Tab),
];

pub struct LedgerApp {
    pub session: Session,
    pub editor: EditorState,
    pub(crate) picker: Box<dyn FilePicker>,
    fonts_installed: bool,
    pub(crate) dialog: Option<Dialog>,
    /// The last File > PDF options (P10-S2).
    pub(crate) pdf_options: ledger_layout::PdfSettings,
    /// The Problems panel and Trace view (P11-S5).
    pub(crate) problems: Option<crate::problems_ui::ProblemsPanel>,
    /// A table open full-window (P11-S8).
    pub(crate) sheet: Option<crate::sheet_view::SheetView>,
    /// The Comments pane (P18-S1).
    pub(crate) comments: crate::comments_ui::CommentsUi,
    pub(crate) reviewing: crate::review_ui::ReviewUi,
    /// Set once the user has agreed to close, so the close request is not stopped again.
    quitting: bool,
    last_title: String,
    pub preview: crate::preview::Preview,
    pub(crate) autosave: Option<crate::autosave::Autosave>,
    pub(crate) ribbon: crate::ribbon::Ribbon,
    pub(crate) look: crate::appearance::Appearance,
    pub(crate) incoming: crate::incoming::Incoming,
    pub(crate) updates: crate::update_ui::Updates,
}

impl LedgerApp {
    pub fn new(session: Session, picker: Box<dyn FilePicker>) -> Self {
        Self {
            session,
            editor: EditorState::default(),
            picker,
            fonts_installed: false,
            dialog: None,
            pdf_options: Default::default(),
            problems: None,
            sheet: None,
            comments: Default::default(),
            reviewing: Default::default(),
            quitting: false,
            last_title: String::new(),
            preview: Default::default(),
            autosave: None,
            ribbon: Default::default(),
            look: Default::default(),
            incoming: Default::default(),
            updates: Default::default(),
        }
    }

    /// Draw one frame. Called by eframe, and directly by the UI tests.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // Ctrl +/- zoom the document, not the whole interface.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        if !self.fonts_installed {
            fonts::install(&ctx);
            self.fonts_installed = true;
        }
        self.forget_missing_blocks();
        self.look.apply(&ctx);

        let mut actions = self.shortcuts(&ctx);
        self.handle_close_request(&ctx);

        if self.preview.page_mode() {
            egui::Panel::top("ribbon").show(ui, |ui| self.ribbon(ui, &mut actions));
        } else {
            egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui, &mut actions));
            egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui, &mut actions));
        }
        egui::Panel::top("formula_bar").show(ui, |ui| crate::formula_bar::show(ui, &mut self.session, &mut self.editor));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        self.preview.update(&ctx, &self.session);
        self.workspace(ui);

        if self.dialog.is_none() {
            if let Some(damaged) = self.session.damaged.take() {
                self.dialog = Some(Dialog::OpenBackup(damaged));
            } else if let Some((path, who)) = self.session.in_use.take() {
                self.dialog = Some(Dialog::InUse(path, who));
            }
        }
        self.open_incoming(&ctx);
        self.poll_updates();
        self.dialogs(&ctx);
        if let Some(auto) = &mut self.autosave {
            auto.tick(&ctx, &self.session);
        }
        for a in actions {
            self.run(&ctx, a);
        }

        let title = self.session.window_title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn shortcuts(&self, ctx: &egui::Context) -> Vec<Action> {
        if self.dialog.is_some() {
            return vec![];
        }
        ctx.input_mut(|i| {
            // With cells selected, Ctrl+D and Ctrl+R fill them.
            let grid_fill = self.editor.grid.as_ref().is_some_and(|g| g.editing.is_none());
            SHORTCUTS
                .iter()
                .filter(|(_, m, k)| !(grid_fill && *m == Modifiers::COMMAND && matches!(k, Key::D | Key::R)))
                .filter(|(_, m, k)| i.consume_shortcut(&KeyboardShortcut::new(*m, *k)))
                .map(|(a, _, _)| *a)
                .collect()
        })
    }

    pub(crate) fn shortcut_text(ctx: &egui::Context, action: Action) -> String {
        SHORTCUTS
            .iter()
            .find(|(a, _, _)| *a == action)
            .map(|(_, m, k)| ctx.format_shortcut(&KeyboardShortcut::new(*m, *k)))
            .unwrap_or_default()
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.session.is_dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::UnsavedChanges(Next::Quit));
        }
    }

    fn menu_bar(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        let item = |ui: &mut Ui, label: &str, action: Action, enabled: bool, actions: &mut Vec<Action>| {
            let shortcut = Self::shortcut_text(&ctx, action);
            let button =
                if shortcut.is_empty() { Button::new(label) } else { Button::new(label).shortcut_text(shortcut) };
            if ui.add_enabled(enabled, button).clicked() {
                actions.push(action);
                ui.close();
            }
        };
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                item(ui, "New", Action::New, true, actions);
                item(ui, "Open…", Action::Open, true, actions);
                item(ui, "Open sample document", Action::OpenSample, true, actions);
                crate::autosave::recent_menu(ui, self.autosave.as_ref().map(|a| &a.recent), actions);
                ui.separator();
                item(ui, "Save", Action::Save, true, actions);
                item(ui, "Save As…", Action::SaveAs, true, actions);
                item(ui, "Export PDF…", Action::ExportPdf, true, actions);
                item(ui, "Export Excel…", Action::ExportXlsx, true, actions);
                item(ui, "Export Word…", Action::ExportDocx, true, actions);
                item(ui, "Export text…", Action::ExportText, true, actions);
                item(ui, "Export Markdown…", Action::ExportMarkdown, true, actions);
                item(ui, "Export LaTeX…", Action::More(crate::more_actions::More::ExportLatex), true, actions);
                item(ui, "Import Excel sheets…", Action::ImportXlsx, !self.session.is_read_only(), actions);
                ui.separator();
                item(ui, "Quit", Action::Quit, true, actions);
            });
            let writable = !self.session.is_read_only();
            let on_page = writable && self.can_format();
            let on_block = writable && self.editor.current.is_some();
            let in_text = on_page || (on_block && matches!(self.editor.current, Some(Caret::Text { .. })));
            ui.menu_button("Edit", |ui| {
                item(ui, "Undo", Action::Undo, self.session.can_undo(), actions);
                item(ui, "Redo", Action::Redo, self.session.can_redo(), actions);
                ui.separator();
                item(ui, "Move block up", Action::MoveBlockUp, on_block, actions);
                item(ui, "Move block down", Action::MoveBlockDown, on_block, actions);
                item(ui, "Delete block", Action::DeleteBlock, on_block, actions);
            });
            ui.menu_button("Insert", |ui| {
                item(ui, "Paragraph below", Action::ParagraphBelow, writable, actions);
                item(ui, "Page break", Action::PageBreak, on_block, actions);
                item(ui, "Table…", Action::InsertTable, writable, actions);
                let can_field = writable && self.editor.grid.is_some() && (self.editor.last_text.is_some() || on_page);
                item(ui, "Field from selected cell", Action::InsertField, can_field, actions);
            });
            ui.menu_button("Chart", |ui| crate::chart_dialog::menu(ui, &self.session, &self.editor, actions));
            let in_grid = writable && self.editor.grid.is_some();
            ui.menu_button("Table", |ui| {
                for (label, action) in crate::table_style::MENU_ITEMS {
                    match action {
                        Some(a) => item(ui, label, Action::Table(a), in_grid, actions),
                        None => _ = ui.separator(),
                    }
                }
                ui.separator();
                let on_table = self.editor.current.and_then(|c| self.session.table_of_block(c.block())).is_some();
                item(ui, "Number format…", Action::NumberFormat, in_grid, actions);
                item(ui, "Table style…", Action::TableStyle, writable && on_table, actions);
                item(ui, "Table properties…", Action::TableProperties, writable && on_table, actions);
            });
            ui.menu_button("Format", |ui| {
                item(ui, "Bold", Action::Bold, in_text, actions);
                item(ui, "Italic", Action::Italic, in_text, actions);
                item(ui, "Underline", Action::Underline, in_text, actions);
                ui.separator();
                for (label, action, _) in BLOCK_TYPES {
                    item(ui, label, action, in_text, actions);
                }
                ui.separator();
                for (label, action, _) in ALIGNMENTS {
                    item(ui, label, action, in_text, actions);
                }
                ui.separator();
                item(ui, "Page setup…", Action::PageSetup, writable, actions);
            });
            ui.menu_button("View", |ui| {
                item(ui, "Zoom in", Action::ZoomIn, true, actions);
                item(ui, "Zoom out", Action::ZoomOut, true, actions);
                item(ui, "Actual size (100%)", Action::ZoomReset, true, actions);
                ui.separator();
                let paged = self.preview.page_mode();
                if ui.checkbox(&mut !paged, "Classic block column").clicked() {
                    self.preview.set_page_mode(!paged);
                    ui.close();
                }
                if !paged && ui.checkbox(&mut self.preview.open.clone(), "Page preview").clicked() {
                    self.preview.toggle();
                    ui.close();
                }
                if paged {
                    for (label, mode) in [("Fit width", crate::preview::ZoomMode::FitWidth), ("Two pages", crate::preview::ZoomMode::TwoPages)] {
                        if ui.checkbox(&mut (self.preview.zoom_mode() == mode), label).clicked() {
                            self.preview.set_zoom_mode(mode);
                            ui.close();
                        }
                    }
                }
                if ui.checkbox(&mut self.session.show_formulas.clone(), "Show formulas").clicked() {
                    actions.push(Action::ShowFormulas);
                    ui.close();
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let s = &self.session;
            let page = s.doc.page.clone();
            let paper = match page.paper {
                Paper::A4 => "A4",
                Paper::Letter => "Letter",
            };
            let orient = if page.landscape { "landscape" } else { "portrait" };
            ui.label(format!("{paper} {orient}, text width {:.0} mm", page.text_width_mm()));
            if s.is_read_only() {
                ui.label(RichText::new("Read-only").strong());
            }
            match &s.notice {
                Some(Notice::Info(m)) => {
                    ui.separator();
                    ui.label(m);
                }
                Some(Notice::Error(m)) => {
                    ui.separator();
                    ui.label(RichText::new(m).color(ui.visuals().error_fg_color));
                }
                None => {}
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut zoom = None;
                if ui.small_button("+").on_hover_text("Zoom in").clicked() {
                    zoom = Some(Action::ZoomIn);
                }
                let shown = if self.preview.page_mode() { self.preview.zoom() } else { self.session.zoom() };
                let pct = format!("{:.0}%", shown * 100.0);
                if ui.small_button(pct).on_hover_text("Actual size").clicked() {
                    zoom = Some(Action::ZoomReset);
                }
                if ui.small_button("−").on_hover_text("Zoom out").clicked() {
                    zoom = Some(Action::ZoomOut);
                }
                if let Some(a) = zoom {
                    self.run(ui.ctx(), a);
                }
            });
        });
    }

    /// Carry out an action. Public so tests can drive the app without clicking menus.
    pub fn run(&mut self, ctx: &egui::Context, action: Action) {
        if self.page_action(action) || self.export_guard(action) {
            return;
        }
        let dirty = self.session.is_dirty();
        let guarded = |next| if dirty { Err(next) } else { Ok(next) };
        match action {
            Action::New => self.guard(ctx, guarded(Next::New)),
            Action::Open => self.guard(ctx, guarded(Next::Open)),
            Action::OpenSample => self.guard(ctx, guarded(Next::OpenSample)),
            Action::OpenRecent(i) => self.guard(ctx, guarded(Next::OpenRecent(i))),
            Action::Quit => self.guard(ctx, guarded(Next::Quit)),
            Action::Save => {
                self.save(false);
            }
            Action::SaveAs => {
                self.save(true);
            }
            Action::ExportPdf => self.export_pdf(),
            Action::ExportXlsx => self.export_xlsx(),
            Action::ExportDocx => self.export_docx(),
            Action::ExportText => self.export_text(),
            Action::ExportMarkdown => self.export_markdown(),
            Action::ImportXlsx => {
                if let Some(path) = self.picker.pick_xlsx() {
                    self.choose_sheets(&path);
                }
            }
            Action::Undo => {
                let before = self.session.doc.blocks.clone();
                self.session.undo();
                self.refocus(&before);
            }
            Action::Redo => {
                let before = self.session.doc.blocks.clone();
                self.session.redo();
                self.refocus(&before);
            }
            Action::PageSetup => {
                if !self.session.is_read_only() {
                    self.page_setup_dialog();
                }
            }
            Action::InsertTable => {
                if !self.session.is_read_only() {
                    self.dialog = Some(Dialog::insert_table(&self.session));
                }
            }
            Action::InsertField => {
                if let Some(c) = crate::field::insert_at_caret(&mut self.session, &mut self.editor) {
                    self.editor.focus = Some(c);
                }
            }
            Action::TableProperties | Action::TableStyle => self.table_dialog(action),
            Action::NumberFormat => {
                if let Some(d) = grid::format_draft(&self.session, &self.editor) {
                    self.dialog = Some(Dialog::NumberFormat(d));
                }
            }
            Action::Chart(a) => crate::chart_dialog::run(self, a),
            Action::More(m) => self.more(ctx, m),
            Action::Table(a) => grid::table_action(&mut self.session, &mut self.editor, a),
            Action::ShowFormulas => self.session.show_formulas = !self.session.show_formulas,
            Action::ZoomIn => self.session.zoom_in(),
            Action::ZoomOut => self.session.zoom_out(),
            Action::ZoomReset => self.session.zoom_reset(),
            Action::Bold
            | Action::Italic
            | Action::Underline
            | Action::Paragraph
            | Action::Heading1
            | Action::Heading2
            | Action::Heading3
            | Action::AlignLeft
            | Action::AlignCenter
            | Action::AlignRight
            | Action::Justify
            | Action::PageBreak
            | Action::ParagraphBelow
            | Action::MoveBlockUp
            | Action::MoveBlockDown
            | Action::DeleteBlock => self.edit(action),
        }
    }

    /// Carry out a writing command at the caret or on the selected block.
    fn edit(&mut self, action: Action) {
        if self.session.is_read_only() {
            return;
        }
        let s = &mut self.session;
        let Some(cur) = self.editor.current else {
            if action == Action::ParagraphBelow {
                self.editor.focus = s.insert_paragraph_after(None);
            }
            return;
        };
        let id = cur.block();
        let mut caret = Some(cur);
        let style = |prop| match action {
            Action::Bold => Some(StyleProp::Bold),
            Action::Italic => Some(StyleProp::Italic),
            Action::Underline => Some(StyleProp::Underline),
            _ => prop,
        };
        if let Some(prop) = style(None) {
            match cur {
                Caret::Text { start, end, .. } if start < end => {
                    s.toggle_style(id, start, end, prop);
                }
                Caret::Text { start, .. } => {
                    // Nothing selected: the change applies to what is typed next.
                    if let Some(tb) = s.text_block(id) {
                        let mut next = match self.editor.typing_style {
                            Some((b, pos, st)) if b == id && pos == start => st,
                            _ => tb.text.style_for_insert_at(start),
                        };
                        let on = !prop.get(&next);
                        prop.set(&mut next, on);
                        self.editor.typing_style = Some((id, start, next));
                    }
                }
                Caret::Block(_) => {}
            }
        } else if let Some((_, _, kind)) = BLOCK_TYPES.iter().find(|(_, a, _)| *a == action) {
            s.set_para_style(id, &kind.style_name());
        } else if let Some((_, _, align)) = ALIGNMENTS.iter().find(|(_, a, _)| *a == action) {
            s.set_align(id, *align);
        } else {
            match action {
                Action::PageBreak => caret = s.insert_page_break(cur).or(caret),
                Action::ParagraphBelow => caret = s.insert_paragraph_after(Some(id)).or(caret),
                Action::MoveBlockUp => {
                    s.move_block(id, true);
                }
                Action::MoveBlockDown => {
                    s.move_block(id, false);
                }
                Action::DeleteBlock => {
                    caret = s.delete_block(id);
                    if caret.is_none() {
                        self.editor.current = None;
                    }
                }
                _ => {}
            }
        }
        // Clicking a toolbar button takes focus from the text: give it back.
        self.editor.focus = caret;
    }

    /// After undo or redo, put the caret where the change was: at the end of the
    /// changed text in the first block that changed, as a word processor does.
    fn refocus(&mut self, before: &[ledger_model::Block]) {
        let s = &self.session;
        let changed = s.doc.blocks.iter().enumerate().find(|(i, b)| before.get(*i) != Some(b));
        self.editor.focus = match changed {
            Some((_, b)) => {
                let old = before.iter().find(|o| o.id == b.id).and_then(|o| TextBlock::of(&o.kind));
                match (s.text_block(b.id), old) {
                    (Some(new), Some(old)) => {
                        let (prefix, _, inserted) = diff(&old.text.text, &new.text.text);
                        Some(Caret::at(b.id, prefix + inserted.chars().count()))
                    }
                    _ => Some(s.caret_in(b.id, true)),
                }
            }
            // Only blocks at the end were removed: go to the new last block.
            None => s.doc.blocks.last().map(|b| s.caret_in(b.id, true)),
        };
        if self.editor.focus.is_none() {
            self.editor.current = None;
        }
    }

    fn forget_missing_blocks(&mut self) {
        let doc = &self.session.doc;
        let gone = |c: &Caret| doc.block_index(c.block()).is_none();
        if self.editor.current.as_ref().is_some_and(gone) {
            self.editor.current = None;
        }
        if self.editor.focus.as_ref().is_some_and(gone) {
            self.editor.focus = None;
        }
    }

    /// `Ok`: go ahead. `Err`: ask about unsaved changes first.
    pub(crate) fn guard(&mut self, ctx: &egui::Context, next: Result<Next, Next>) {
        match next {
            Ok(n) => self.continue_with(ctx, n),
            Err(n) => self.dialog = Some(Dialog::UnsavedChanges(n)),
        }
    }

    pub(crate) fn continue_with(&mut self, ctx: &egui::Context, next: Next) {
        if next != Next::Quit {
            self.editor = EditorState::default();
        }
        match next {
            Next::New => self.session.new_document(),
            Next::OpenSample => self.session.replace_with(ledger_model::sample::document()),
            Next::Open => {
                if let Some(path) = self.picker.pick_open()
                    && let Err(e) = self.session.open(&path)
                {
                    self.session.notice = Some(Notice::Error(format!("Could not open: {e}")));
                }
            }
            Next::OpenRecent(i) => self.open_recent(i),
            Next::ImportDocx => self.import_docx(),
            Next::ImportHtml => self.import_html(),
            Next::OpenFile => self.open_given(),
            Next::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Save, asking for a name when needed. Returns true if the document was saved.
    /// File > Export PDF: ask for a file name, lay the document out and write it.
    pub(crate) fn export_pdf(&mut self) {
        let suggested = format!("{}.pdf", file_stem_for(&self.session.doc.meta.title));
        let Some(path) = self.picker.pick_pdf(&suggested) else { return };
        self.session.notice = Some(match crate::export::export_pdf(&self.session, &path) {
            Ok(_) => crate::session::Notice::Info(format!("Exported {}", path.display())),
            Err(e) => crate::session::Notice::Error(e),
        });
    }

    /// File > Export Excel: ask for a file name and write one sheet per table.
    pub(crate) fn export_xlsx(&mut self) {
        let suggested = format!("{}.xlsx", file_stem_for(&self.session.doc.meta.title));
        let Some(path) = self.picker.pick_xlsx_save(&suggested) else { return };
        self.session.notice = Some(match crate::export::export_xlsx(&self.session, &path) {
            Ok(n) => crate::session::Notice::Info(format!("Exported {n} sheets to {}", path.display())),
            Err(e) => crate::session::Notice::Error(e),
        });
    }

    /// File > Export Word: ask for a file name and write the document as .docx.
    pub(crate) fn export_docx(&mut self) {
        let suggested = format!("{}.docx", file_stem_for(&self.session.doc.meta.title));
        let Some(path) = self.picker.pick_docx_save(&suggested) else { return };
        self.session.notice = Some(match crate::export::export_docx(&self.session, &path) {
            Ok(_) => crate::session::Notice::Info(format!("Exported {}", path.display())),
            Err(e) => crate::session::Notice::Error(e),
        });
    }

    /// File > Export text: ask for a file name and write the document as plain text.
    pub(crate) fn export_text(&mut self) {
        let suggested = format!("{}.txt", file_stem_for(&self.session.doc.meta.title));
        let Some(path) = self.picker.pick_text_save(&suggested) else { return };
        self.session.notice = Some(match crate::export::export_text(&self.session, &path) {
            Ok(_) => crate::session::Notice::Info(format!("Exported {}", path.display())),
            Err(e) => crate::session::Notice::Error(e),
        });
    }

    /// File > Export Markdown: `report.md` and its pictures.
    pub(crate) fn export_markdown(&mut self) {
        let suggested = format!("{}.md", file_stem_for(&self.session.doc.meta.title));
        let Some(path) = self.picker.pick_markdown_save(&suggested) else { return };
        self.session.notice = Some(match crate::export::export_markdown(&self.session, &path) {
            Ok(_) => crate::session::Notice::Info(format!("Exported {}", path.display())),
            Err(e) => crate::session::Notice::Error(e),
        });
    }

    pub(crate) fn save(&mut self, always_ask: bool) -> bool {
        if !always_ask {
            match self.session.save() {
                // A read-only folder: go on to ask for another place.
                Ok(result) if result.is_ok() || self.session.save_problem != Some(ledger_io::SaveKind::ReadOnly) => {
                    return result.is_ok();
                }
                Ok(_) | Err(NeedsName::ReadOnly | NeedsName::NeverSaved) => {}
            }
        }
        let suggested = match self.session.path() {
            Some(p) if !self.session.is_read_only() => p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            _ => format!("{}.ldg", file_stem_for(&self.session.doc.meta.title)),
        };
        match self.picker.pick_save(&suggested) {
            Some(path) => self.session.save_as(&path).is_ok(),
            None => false,
        }
    }
}

impl eframe::App for LedgerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

/// Menu label, action and block type for each kind of text block.
pub(crate) const BLOCK_TYPES: [(&str, Action, BlockType); 4] = [
    ("Paragraph", Action::Paragraph, BlockType::Paragraph),
    ("Heading 1", Action::Heading1, BlockType::Heading(1)),
    ("Heading 2", Action::Heading2, BlockType::Heading(2)),
    ("Heading 3", Action::Heading3, BlockType::Heading(3)),
];

pub(crate) const ALIGNMENTS: [(&str, Action, Alignment); 4] = [
    ("Align left", Action::AlignLeft, Alignment::Left),
    ("Align center", Action::AlignCenter, Alignment::Center),
    ("Align right", Action::AlignRight, Alignment::Right),
    ("Justify", Action::Justify, Alignment::Justify),
];

/// A file name from the document title: letters, digits, spaces, `-` and `_` only.
pub(crate) fn file_stem_for(title: &str) -> String {
    let s: String =
        title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() { crate::session::UNTITLED.to_string() } else { s }
}

#[cfg(test)]
mod tests {
    use super::file_stem_for;

    #[test]
    fn file_names_from_titles() {
        assert_eq!(file_stem_for("Monthly liquidity report (sample)"), "Monthly liquidity report sample");
        assert_eq!(file_stem_for("a/b:c"), "a b c");
        assert_eq!(file_stem_for("  "), "Untitled");
    }
}
