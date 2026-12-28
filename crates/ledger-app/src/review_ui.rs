//! Review > Track Changes (P18-S3): the commands and the Changes pane.

use eframe::egui::{self, Color32, RichText, Ui};
use ledger_model::review::{COLORS, Change, ChangeKind, Place};
use ledger_model::{BlockKind, DocRange};

use crate::app::LedgerApp;

/// How the pages show changes waiting for an answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReviewView {
    /// Deleted text struck through, new text underlined.
    #[default]
    Markup,
    /// As if every change were accepted.
    Final,
    /// As if every change were rejected; for reading only.
    Original,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewCmd {
    Track,
    View(ReviewView),
    Previous,
    Next,
    Accept,
    Reject,
    AcceptAll,
    RejectAll,
    Pane,
}

impl ReviewCmd {
    /// Whether it changes the document.
    pub(crate) fn edits(self) -> bool {
        matches!(self, Self::Track | Self::Accept | Self::Reject | Self::AcceptAll | Self::RejectAll)
    }
}

#[derive(Default)]
pub(crate) struct ReviewUi {
    pub open: bool,
    /// The change picked, by its place in the list.
    current: Option<usize>,
    view: ReviewView,
    /// The list, and the revision it was made from.
    list: (u64, std::sync::Arc<Vec<Change>>),
}

fn label(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Inserted => "Added",
        ChangeKind::Deleted => "Deleted",
        ChangeKind::Formatted => "Formatted",
        ChangeKind::RowsAdded => "Rows added",
        ChangeKind::RowsDeleted => "Rows deleted",
        ChangeKind::ColumnsAdded => "Columns added",
        ChangeKind::ColumnsDeleted => "Columns deleted",
        ChangeKind::CellChanged => "Cell changed, was",
    }
}

impl LedgerApp {
    fn change_list(&mut self) -> std::sync::Arc<Vec<Change>> {
        let rev = self.session.revision();
        if self.reviewing.list.0 != rev {
            self.reviewing.list = (rev, std::sync::Arc::new(self.session.changes()));
        }
        self.reviewing.list.1.clone()
    }

    pub(crate) fn review_command(&mut self, cmd: ReviewCmd) {
        match cmd {
            ReviewCmd::Track => {
                let on = !self.session.tracking();
                if self.session.set_tracking(on) && on {
                    self.reviewing.open = true;
                }
            }
            ReviewCmd::View(v) => self.reviewing.view = v,
            ReviewCmd::Pane => self.reviewing.open = !self.reviewing.open,
            ReviewCmd::Previous => self.step_change(false),
            ReviewCmd::Next => self.step_change(true),
            ReviewCmd::Accept => self.answer_current(true),
            ReviewCmd::Reject => self.answer_current(false),
            ReviewCmd::AcceptAll => {
                self.session.answer_all_changes(true);
            }
            ReviewCmd::RejectAll => {
                self.session.answer_all_changes(false);
            }
        }
    }

    fn step_change(&mut self, forward: bool) {
        let n = self.change_list().len();
        if n == 0 {
            return;
        }
        let next = match self.reviewing.current {
            Some(i) if forward => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
            None if forward => 0,
            None => n - 1,
        };
        self.reviewing.open = true;
        self.go_to_change(next);
    }

    fn go_to_change(&mut self, i: usize) {
        let list = self.change_list();
        let Some(c) = list.get(i) else { return };
        self.reviewing.current = Some(i);
        match c.place {
            Place::Text(r) => {
                crate::preview::go_to_block(&self.session, &mut self.editor, r.anchor.block);
                self.preview.set_selection(Some(DocRange::new(r.anchor, r.focus)));
                self.preview.scroll_to_pos(r.anchor);
            }
            Place::Table(table, ..) => {
                let block = self.session.doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Table { table: t } if t == table)).map(|b| b.id);
                if let Some(block) = block {
                    crate::preview::go_to_block(&self.session, &mut self.editor, block);
                    self.preview.scroll_to(block, Some(egui::Align::Center));
                }
            }
        }
    }

    /// Accept or reject the picked change (the first one if none is), then go
    /// to the one that follows.
    fn answer_current(&mut self, accept: bool) {
        let list = self.change_list();
        let i = self.reviewing.current.unwrap_or(0).min(list.len().saturating_sub(1));
        let Some(c) = list.get(i).cloned() else { return };
        if self.session.answer_change(&c, accept) {
            let n = self.change_list().len();
            self.reviewing.current = None;
            if n > 0 {
                self.go_to_change(i.min(n - 1));
            }
        }
    }

    pub(crate) fn changes_panel(&mut self, ui: &mut Ui) {
        self.preview.set_review_view(self.reviewing.view);
        if !self.reviewing.open {
            return;
        }
        egui::Panel::right("changes").resizable(true).default_size(260.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Changes");
                if ui.button("Close changes").clicked() {
                    self.reviewing.open = false;
                }
            });
            let writable = !self.session.is_read_only();
            let mut on = self.session.tracking();
            if ui.add_enabled(writable, egui::Checkbox::new(&mut on, "Track my changes")).changed() {
                self.session.set_tracking(on);
            }
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.reviewing.view, ReviewView::Markup, "Markup");
                ui.radio_value(&mut self.reviewing.view, ReviewView::Final, "Final");
                ui.radio_value(&mut self.reviewing.view, ReviewView::Original, "Original");
            });
            let list = self.change_list();
            ui.add_enabled_ui(writable && !list.is_empty(), |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Accept all").clicked() {
                        self.review_command(ReviewCmd::AcceptAll);
                    }
                    if ui.button("Reject all").clicked() {
                        self.review_command(ReviewCmd::RejectAll);
                    }
                });
            });
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if list.is_empty() {
                    ui.label("No changes to answer.");
                }
                // Authors keep the colour their marks have on the page.
                let mut authors: Vec<&str> = Vec::new();
                for (i, c) in list.iter().enumerate() {
                    let at = authors.iter().position(|a| *a == c.author).unwrap_or_else(|| {
                        authors.push(&c.author);
                        authors.len() - 1
                    });
                    self.change_card(ui, i, c, color(at), writable);
                }
            });
        });
    }

    fn change_card(&mut self, ui: &mut Ui, i: usize, c: &Change, color: Color32, writable: bool) {
        let current = self.reviewing.current == Some(i);
        let stroke = if current { egui::Stroke::new(2.0, color) } else { ui.visuals().widgets.noninteractive.bg_stroke };
        egui::Frame::group(ui.style()).stroke(stroke).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let when = c.at.get(..16).unwrap_or(&c.at).replace('T', " ");
            let head = format!("{}, {when}", c.author);
            if ui.add(egui::Button::new(RichText::new(head).strong().color(color)).frame(false)).clicked() {
                self.go_to_change(i);
            }
            ui.label(format!("{}: {}", label(c.kind), c.text));
            if writable {
                ui.horizontal(|ui| {
                    if ui.button("Accept").clicked() && self.session.answer_change(c, true) {
                        self.reviewing.current = None;
                    }
                    if ui.button("Reject").clicked() && self.session.answer_change(c, false) {
                        self.reviewing.current = None;
                    }
                });
            }
        });
    }
}

fn color(author: usize) -> Color32 {
    let n = u32::from_str_radix(COLORS[author % COLORS.len()], 16).unwrap_or(0);
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
