//! Review > Comments (P18-S1): the commands, the pane beside the page, and the
//! highlights on the page.

use eframe::egui::{self, Color32, Rect, RichText, Stroke, TextEdit, Ui, Vec2};
use ledger_layout::{Layout, TableBox};
use ledger_model::comments::{self, Anchor, CellAnchor};
use ledger_model::DocRange;

use crate::app::LedgerApp;
use crate::session::{Caret, Notice, Session};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentCmd {
    New,
    Previous,
    Next,
    Resolve,
    Delete,
    Pane,
}

/// What a comment being written will be attached to.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Target {
    Text(DocRange),
    Cell(CellAnchor),
}

#[derive(Default)]
pub(crate) struct CommentsUi {
    pub open: bool,
    pub current: Option<u32>,
    draft: Option<(Target, String)>,
    /// Put the keyboard in the new comment's box on the next frame.
    focus_draft: bool,
    /// The reply being typed, and to which comment.
    reply: (u32, String),
}

const HIGHLIGHT: Color32 = Color32::from_rgba_premultiplied(60, 48, 0, 60);
const HIGHLIGHT_CURRENT: Color32 = Color32::from_rgba_premultiplied(110, 75, 0, 115);
const CELL_MARK: Color32 = Color32::from_rgb(214, 130, 0);

/// Paint the comments of one page: a tint behind commented text, a corner mark
/// on commented cells. Resolved ones are not marked.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_on_page(
    ui: &Ui,
    session: &Session,
    shown: &[(u32, Anchor)],
    current: Option<u32>,
    layout: &Layout,
    page: usize,
    tables: &[TableBox],
    rect: Rect,
    scale: f32,
) {
    for &(id, anchor) in shown {
        if session.doc.comments.get(&id).is_none_or(|c| c.resolved) {
            continue;
        }
        match anchor {
            Anchor::Text(r) => {
                let color = if current == Some(id) { HIGHLIGHT_CURRENT } else { HIGHLIGHT };
                for b in crate::page_input::selection_rects(layout, page, r.anchor, r.focus, rect, scale) {
                    ui.painter().rect_filled(b, 0.0, color);
                }
            }
            Anchor::Cell(c) => {
                let Some(t) = session.doc.tables.get(&c.table) else { continue };
                let (Some(row), Some(col)) = (t.row_index(c.row), t.columns.iter().position(|x| x.id == c.col)) else { continue };
                for tb in tables {
                    if session.table_of_block(ledger_model::BlockId(tb.block)) != Some(c.table) {
                        continue;
                    }
                    let Some(cell) = crate::page_table::rect_of(t, tb, rect, scale, (row, row), (col, col)) else { continue };
                    let size = if current == Some(id) { 9.0 } else { 6.0 } * scale;
                    let corner = cell.right_top();
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![corner - Vec2::new(size, 0.0), corner, corner + Vec2::new(0.0, size)],
                        CELL_MARK,
                        Stroke::NONE,
                    ));
                }
            }
        }
    }
}

/// `2026-12-28 09:30` from a stored time.
fn when(created: &str) -> String {
    created.get(..16).unwrap_or(created).replace('T', " ")
}

impl LedgerApp {
    pub(crate) fn comment_command(&mut self, cmd: CommentCmd) {
        match cmd {
            CommentCmd::Pane => self.comments.open = !self.comments.open,
            CommentCmd::New => self.new_comment(),
            CommentCmd::Previous => self.step_comment(false),
            CommentCmd::Next => self.step_comment(true),
            CommentCmd::Resolve => {
                if let Some(id) = self.comments.current
                    && let Some(c) = self.session.doc.comments.get(&id)
                {
                    let resolved = !c.resolved;
                    self.session.resolve_comment(id, resolved);
                }
            }
            CommentCmd::Delete => {
                if let Some(id) = self.comments.current.take() {
                    self.session.delete_comment(id);
                }
            }
        }
    }

    /// The selected cell, or the selected text.
    fn comment_target(&self) -> Option<Target> {
        if let Some(g) = self.editor.grid.as_ref() {
            let (table, row, col) = g.cursor_cell();
            return Some(Target::Cell(CellAnchor { table, row, col }));
        }
        let range = if self.preview.page_active(&self.editor) {
            self.preview.selection()?
        } else {
            match self.editor.current? {
                Caret::Text { block, start, end } => {
                    DocRange::new(ledger_model::DocPos::new(block, start), ledger_model::DocPos::new(block, end))
                }
                Caret::Block(_) => return None,
            }
        };
        self.session.can_comment(range).then_some(Target::Text(range))
    }

    fn new_comment(&mut self) {
        match self.comment_target() {
            Some(t) => {
                self.comments.open = true;
                self.comments.draft = Some((t, String::new()));
                self.comments.focus_draft = true;
            }
            None => {
                self.session.notice = Some(Notice::Error(
                    "Select a table cell, or some text that has no comment yet, then add a comment.".into(),
                ));
            }
        }
    }

    fn step_comment(&mut self, forward: bool) {
        let all = comments::shown(&self.session.doc);
        if all.is_empty() {
            return;
        }
        let at = all.iter().position(|(id, _)| Some(*id) == self.comments.current);
        let next = match at {
            Some(i) if forward => (i + 1) % all.len(),
            Some(i) => (i + all.len() - 1) % all.len(),
            None if forward => 0,
            None => all.len() - 1,
        };
        self.comments.open = true;
        self.go_to_comment(all[next].0, all[next].1);
    }

    fn go_to_comment(&mut self, id: u32, anchor: Anchor) {
        self.comments.current = Some(id);
        match anchor {
            Anchor::Text(r) => {
                crate::preview::go_to_block(&self.session, &mut self.editor, r.anchor.block);
                self.preview.set_selection(Some(DocRange::caret(r.anchor)));
                self.preview.scroll_to_pos(r.anchor);
            }
            Anchor::Cell(c) => {
                let block = self.session.doc.blocks.iter().find(|b| matches!(b.kind, ledger_model::BlockKind::Table { table } if table == c.table)).map(|b| b.id);
                if let Some(block) = block {
                    crate::preview::go_to_block(&self.session, &mut self.editor, block);
                    self.preview.scroll_to(block, Some(egui::Align::Center));
                }
            }
        }
    }

    pub(crate) fn comments_panel(&mut self, ui: &mut Ui) {
        self.preview.set_current_comment(self.comments.current);
        if !self.comments.open {
            return;
        }
        egui::Panel::right("comments").resizable(true).default_size(260.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Comments");
                if ui.button("Close comments").clicked() {
                    self.comments.open = false;
                }
            });
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.draft_box(ui);
                let all = comments::shown(&self.session.doc);
                if all.is_empty() && self.comments.draft.is_none() {
                    ui.label("No comments. Select text or a cell, then Review > New comment.");
                }
                for (id, anchor) in all {
                    self.comment_card(ui, id, anchor);
                }
            });
        });
    }

    fn draft_box(&mut self, ui: &mut Ui) {
        let Some((target, mut text)) = self.comments.draft.take() else { return };
        let mut keep = true;
        ui.group(|ui| {
            ui.label("New comment");
            let edit = ui.add(TextEdit::multiline(&mut text).id_salt("new-comment").desired_rows(3).hint_text("Comment text"));
            edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Comment text"));
            if std::mem::take(&mut self.comments.focus_draft) {
                edit.request_focus();
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!text.trim().is_empty(), egui::Button::new("Add comment")).clicked() {
                    let added = match target {
                        Target::Text(r) => self.session.add_comment(r, &text),
                        Target::Cell(c) => self.session.add_cell_comment(c, &text),
                    };
                    self.comments.current = added.or(self.comments.current);
                    keep = false;
                }
                if ui.button("Cancel comment").clicked() {
                    keep = false;
                }
            });
        });
        if keep {
            self.comments.draft = Some((target, text));
        }
    }

    fn comment_card(&mut self, ui: &mut Ui, id: u32, anchor: Anchor) {
        let Some(c) = self.session.doc.comments.get(&id).cloned() else { return };
        let current = self.comments.current == Some(id);
        let writable = !self.session.is_read_only();
        let frame = egui::Frame::group(ui.style()).stroke(if current {
            Stroke::new(2.0, CELL_MARK)
        } else {
            ui.visuals().widgets.noninteractive.bg_stroke
        });
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let state = if c.resolved { " (resolved)" } else { "" };
            let head = format!("{}, {}{state}", c.author, when(&c.created));
            if ui.add(egui::Button::new(RichText::new(head).strong()).frame(false)).clicked() {
                self.go_to_comment(id, anchor);
            }
            ui.label(if c.resolved { RichText::new(&c.text).weak() } else { RichText::new(&c.text) });
            for r in &c.replies {
                ui.indent(("reply", id, &r.created, &r.text), |ui| {
                    ui.label(RichText::new(format!("{}, {}", r.author, when(&r.created))).small());
                    ui.label(&r.text);
                });
            }
            if !writable {
                return;
            }
            if current && !c.resolved {
                if self.comments.reply.0 != id {
                    self.comments.reply = (id, String::new());
                }
                let edit = ui.add(TextEdit::singleline(&mut self.comments.reply.1).hint_text("Reply"));
                edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Reply text"));
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Send reply").clicked() || enter) && self.session.reply_comment(id, &self.comments.reply.1) {
                    self.comments.reply.1.clear();
                }
            }
            ui.horizontal(|ui| {
                if !current && !c.resolved && ui.button("Reply").clicked() {
                    self.go_to_comment(id, anchor);
                }
                if ui.button(if c.resolved { "Reopen" } else { "Resolve" }).clicked() {
                    self.session.resolve_comment(id, !c.resolved);
                }
                if ui.button("Delete comment").clicked() {
                    self.session.delete_comment(id);
                }
            });
        });
    }
}
