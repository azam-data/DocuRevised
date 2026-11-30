//! The text box over the cell being edited, and the keys that leave it.
//!
//! Enter, Tab and the up and down arrows store the text and move; Escape
//! cancels. Left and Right work like a spreadsheet: when the edit started by
//! typing over the cell they store and move to the next cell, unless the text
//! is a formula; otherwise (F2, Enter, double-click, a formula, or after a
//! click in the text) they move the caret, and leave the cell only from the
//! start or end of the text.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, Color32, EventFilter, FontId, Key, Modifiers, Rect, TextEdit, Ui};
use ledger_model::Table;

use crate::doc_view::{INK, Op};
use crate::formula_bar;
use crate::grid::{CellEdit, GridSel, editor_id};

/// Whether Left (`back`) or Right leaves the cell instead of moving the caret.
pub(crate) fn arrow_leaves(e: &CellEdit, caret: Option<(usize, usize)>, back: bool) -> bool {
    if e.typed && !e.text.starts_with('=') {
        return true;
    }
    // No caret stored yet: the text box puts it at the end.
    let len = e.text.chars().count();
    match caret.unwrap_or((len, len)) {
        (a, b) if a == b => {
            if back {
                a == 0
            } else {
                a >= len
            }
        }
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show(ui: &mut Ui, g: &mut GridSel, t: &Table, wid: egui::Id, rect: &Rect, size: f32, pad: f32, ops: &mut Vec<Op>) {
    let eid = editor_id();
    if ui.memory(|m| m.has_focus(eid)) {
        let key = |ui: &mut Ui, m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
        let (r, c) = g.cursor();
        let caret = TextEdit::load_state(ui.ctx(), eid)
            .and_then(|s| s.cursor.char_range())
            .map(|r| (r.primary.index.0.min(r.secondary.index.0), r.primary.index.0.max(r.secondary.index.0)));
        let leaves = |back: bool| g.editing.as_ref().is_some_and(|e| arrow_leaves(e, caret, back));
        let (back, fwd) = (leaves(true), leaves(false));
        let to = if key(ui, Modifiers::NONE, Key::Escape) {
            g.editing = None;
            Some((r, c))
        } else if key(ui, Modifiers::SHIFT, Key::Tab) {
            Some((r, c.saturating_sub(1)))
        } else if key(ui, Modifiers::NONE, Key::Tab) {
            Some((r, c + 1))
        } else if key(ui, Modifiers::NONE, Key::Enter) || key(ui, Modifiers::NONE, Key::ArrowDown) {
            Some((r + 1, c))
        } else if key(ui, Modifiers::NONE, Key::ArrowUp) {
            Some((r.saturating_sub(1), c))
        } else if back && key(ui, Modifiers::NONE, Key::ArrowLeft) {
            Some((r, c.saturating_sub(1)))
        } else if fwd && key(ui, Modifiers::NONE, Key::ArrowRight) {
            Some((r, c + 1))
        } else {
            None
        };
        if let Some((r, c)) = to {
            g.commit(ops);
            g.go(t, r, c, false);
            ui.memory_mut(|m| m.request_focus(wid));
            return;
        }
    }
    let Some(e) = g.editing.as_mut() else {
        return;
    };
    ui.painter().rect_filled(*rect, 0.0, Color32::WHITE);
    if e.in_bar {
        // Typed in the formula bar: the cell shows the text as it is typed.
        let pos = rect.left_center() + egui::vec2(pad, 0.0);
        let clip = ui.painter().with_clip_rect(rect.shrink(1.0));
        clip.text(pos, egui::Align2::LEFT_CENTER, &e.text, FontId::proportional(size), INK);
        return;
    }
    if !e.focused {
        // The text box is shared by all cells: start with the caret at the end.
        let mut st = TextEdit::load_state(ui.ctx(), eid).unwrap_or_default();
        let end = CCursor::new(e.text.chars().count());
        st.cursor.set_char_range(Some(CCursorRange::one(end)));
        TextEdit::store_state(ui.ctx(), eid, st);
    }
    // A child Ui that is not allocated in the column: `ui.put` would move the
    // column's cursor up to this cell, and the blocks below would be drawn over
    // the rest of the table.
    let mut cell_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(2.0))
            .layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)),
    );
    let resp = cell_ui.add(
        TextEdit::singleline(&mut e.text)
            .id(eid)
            .font(FontId::proportional(size))
            .text_color(INK)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric((pad - 2.0).max(0.0) as i8, 0))
            .align(egui::Align2::LEFT_CENTER)
            .event_filter(EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }),
    );
    ui.ctx().accesskit_node_builder(eid, |n| n.set_label("Cell editor"));
    // A click in the text means the caret is wanted there: arrows move it.
    if resp.clicked() || resp.drag_started() {
        e.typed = false;
    }
    if !e.focused {
        resp.request_focus();
        e.focused = true;
    } else if resp.lost_focus() {
        if formula_bar::keeps_focus(ui.ctx(), e, eid) {
            resp.request_focus();
        } else {
            g.commit(ops);
        }
    }
}
