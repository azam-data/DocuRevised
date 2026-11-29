//! The window: menu bar, editor column, status bar and dialogs.

use std::path::PathBuf;

use eframe::egui::{
    self, Align, Button, Color32, ComboBox, DragValue, Key, KeyboardShortcut, Layout, Modifiers, RichText, Ui,
};
use ledger_model::{Alignment, PageSetup, Paper};

use crate::doc_view::{self, EditorState};
use crate::fonts;
use crate::rich::{StyleProp, diff};
use crate::session::{BlockType, Caret, NeedsName, Notice, Session, TextBlock};

/// Asks the user for a file. The real app uses native dialogs; tests use a fake.
pub trait FilePicker {
    fn pick_open(&mut self) -> Option<PathBuf>;
    fn pick_save(&mut self, suggested_name: &str) -> Option<PathBuf>;
}

/// Native file dialogs.
pub struct NativePicker;

impl FilePicker for NativePicker {
    fn pick_open(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Ledger document", &["ldg"]).pick_file()
    }

    fn pick_save(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Ledger document", &["ldg"]).set_file_name(suggested_name).save_file()
    }
}

/// Something the user asked for from the menu or the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    New,
    Open,
    OpenSample,
    Save,
    SaveAs,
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
}

/// What to do once unsaved changes are dealt with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    New,
    Open,
    OpenSample,
    Quit,
}

enum Dialog {
    PageSetup(PageSetup),
    UnsavedChanges(Next),
}

const CTRL_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

const SHORTCUTS: [(Action, Modifiers, Key); 25] = [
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
];

pub struct LedgerApp {
    pub session: Session,
    pub editor: EditorState,
    picker: Box<dyn FilePicker>,
    fonts_installed: bool,
    dialog: Option<Dialog>,
    /// Set once the user has agreed to close, so the close request is not stopped again.
    quitting: bool,
    last_title: String,
}

impl LedgerApp {
    pub fn new(session: Session, picker: Box<dyn FilePicker>) -> Self {
        Self {
            session,
            editor: EditorState::default(),
            picker,
            fonts_installed: false,
            dialog: None,
            quitting: false,
            last_title: String::new(),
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

        let mut actions = self.shortcuts(&ctx);
        self.handle_close_request(&ctx);

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui, &mut actions));
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui, &mut actions));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ui.visuals().extreme_bg_color))
            .show(ui, |ui| doc_view::show(ui, &mut self.session, &mut self.editor));

        self.dialogs(&ctx);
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
            SHORTCUTS
                .iter()
                .filter(|(_, m, k)| i.consume_shortcut(&KeyboardShortcut::new(*m, *k)))
                .map(|(a, _, _)| *a)
                .collect()
        })
    }

    fn shortcut_text(ctx: &egui::Context, action: Action) -> String {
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
                ui.separator();
                item(ui, "Save", Action::Save, true, actions);
                item(ui, "Save As…", Action::SaveAs, true, actions);
                ui.add_enabled(false, Button::new("Export PDF…"))
                    .on_disabled_hover_text("PDF export arrives with the page preview (Phase 4).");
                ui.separator();
                item(ui, "Quit", Action::Quit, true, actions);
            });
            let writable = !self.session.is_read_only();
            let on_block = writable && self.editor.current.is_some();
            let in_text = on_block && matches!(self.editor.current, Some(Caret::Text { .. }));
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
            });
        });
    }

    /// Block type, bold, italic, underline, alignment, and block commands.
    fn toolbar(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let writable = !self.session.is_read_only();
        let current = self.editor.current.filter(|_| writable);
        let text = current.and_then(|c| match c {
            Caret::Text { block, start, end } => Some((block, start, end, self.session.text_block(block)?)),
            Caret::Block(_) => None,
        });
        let has = |prop: StyleProp| match &text {
            Some((block, start, end, tb)) if start == end => {
                let style = match self.editor.typing_style {
                    Some((b, pos, style)) if b == *block && pos == *start => style,
                    _ => tb.text.style_for_insert_at(*start),
                };
                prop.get(&style)
            }
            Some((_, start, end, tb)) => tb.text.all_have(*start, *end, prop),
            None => false,
        };
        let (bold, italic, underline) = (has(StyleProp::Bold), has(StyleProp::Italic), has(StyleProp::Underline));
        let ctx = ui.ctx().clone();
        let tip = |name: &str, action| format!("{name} ({})", Self::shortcut_text(&ctx, action));
        ui.horizontal(|ui| {
            ui.add_enabled_ui(text.is_some(), |ui| {
                let kind = text.as_ref().map(|t| t.3.kind);
                let selected =
                    BLOCK_TYPES.iter().find(|(_, _, k)| Some(*k) == kind).map(|t| t.0).unwrap_or("Paragraph");
                let style_label = ui.label("Style");
                ComboBox::from_id_salt("block_type")
                    .width(110.0)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for (label, action, k) in BLOCK_TYPES {
                            if ui.selectable_label(kind == Some(k), label).clicked() {
                                actions.push(action);
                            }
                        }
                    })
                    .response
                    .labelled_by(style_label.id);
                ui.separator();
                for (label, on, action, name) in [
                    (RichText::new("B").strong(), bold, Action::Bold, "Bold"),
                    (RichText::new("I").italics(), italic, Action::Italic, "Italic"),
                    (RichText::new("U").underline(), underline, Action::Underline, "Underline"),
                ] {
                    if ui.add(Button::selectable(on, label)).on_hover_text(tip(name, action)).clicked() {
                        actions.push(action);
                    }
                }
                ui.separator();
                let align = text.as_ref().map(|t| t.3.align);
                for ((label, action, a), short) in ALIGNMENTS.into_iter().zip(["Left", "Center", "Right", "Justify"]) {
                    if ui.add(Button::selectable(align == Some(a), short)).on_hover_text(tip(label, action)).clicked() {
                        actions.push(action);
                    }
                }
            });
            ui.separator();
            ui.add_enabled_ui(current.is_some(), |ui| {
                if ui.button("Page break").on_hover_text(tip("Insert page break", Action::PageBreak)).clicked() {
                    actions.push(Action::PageBreak);
                }
                if ui.button("Move up").on_hover_text(tip("Move block up", Action::MoveBlockUp)).clicked() {
                    actions.push(Action::MoveBlockUp);
                }
                if ui.button("Move down").on_hover_text(tip("Move block down", Action::MoveBlockDown)).clicked() {
                    actions.push(Action::MoveBlockDown);
                }
                if ui.button("Delete block").clicked() {
                    actions.push(Action::DeleteBlock);
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let s = &self.session;
            let page = s.doc.page;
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
                let pct = format!("{:.0}%", self.session.zoom() * 100.0);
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

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let mut close = false;
        match dialog {
            Dialog::PageSetup(draft) => {
                let mut apply = false;
                egui::Modal::new(egui::Id::unique("page_setup")).show(ctx, |ui| {
                    ui.heading("Page setup");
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
                    let page = *draft;
                    self.session.set_page(page);
                }
            }
            Dialog::UnsavedChanges(next) => {
                let next = *next;
                let mut choice = None;
                egui::Modal::new(egui::Id::unique("unsaved")).show(ctx, |ui| {
                    ui.heading("Save changes?");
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

    /// Carry out an action. Public so tests can drive the app without clicking menus.
    pub fn run(&mut self, ctx: &egui::Context, action: Action) {
        let dirty = self.session.is_dirty();
        let guarded = |next| if dirty { Err(next) } else { Ok(next) };
        match action {
            Action::New => self.guard(ctx, guarded(Next::New)),
            Action::Open => self.guard(ctx, guarded(Next::Open)),
            Action::OpenSample => self.guard(ctx, guarded(Next::OpenSample)),
            Action::Quit => self.guard(ctx, guarded(Next::Quit)),
            Action::Save => {
                self.save(false);
            }
            Action::SaveAs => {
                self.save(true);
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
                    self.dialog = Some(Dialog::PageSetup(self.session.doc.page));
                }
            }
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
            s.set_block_type(id, *kind);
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
    fn guard(&mut self, ctx: &egui::Context, next: Result<Next, Next>) {
        match next {
            Ok(n) => self.continue_with(ctx, n),
            Err(n) => self.dialog = Some(Dialog::UnsavedChanges(n)),
        }
    }

    fn continue_with(&mut self, ctx: &egui::Context, next: Next) {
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
            Next::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Save, asking for a name when needed. Returns true if the document was saved.
    fn save(&mut self, always_ask: bool) -> bool {
        if !always_ask {
            match self.session.save() {
                Ok(result) => return result.is_ok(),
                Err(NeedsName::ReadOnly | NeedsName::NeverSaved) => {}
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
const BLOCK_TYPES: [(&str, Action, BlockType); 4] = [
    ("Paragraph", Action::Paragraph, BlockType::Paragraph),
    ("Heading 1", Action::Heading1, BlockType::Heading(1)),
    ("Heading 2", Action::Heading2, BlockType::Heading(2)),
    ("Heading 3", Action::Heading3, BlockType::Heading(3)),
];

const ALIGNMENTS: [(&str, Action, Alignment); 4] = [
    ("Align left", Action::AlignLeft, Alignment::Left),
    ("Align center", Action::AlignCenter, Alignment::Center),
    ("Align right", Action::AlignRight, Alignment::Right),
    ("Justify", Action::Justify, Alignment::Justify),
];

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
    });
}

/// A file name from the document title: letters, digits, spaces, `-` and `_` only.
fn file_stem_for(title: &str) -> String {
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
