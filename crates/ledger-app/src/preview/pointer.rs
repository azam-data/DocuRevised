//! The page view's mouse and keyboard (P8-S4; table cells P8-S6): a press on
//! text puts the caret there and a drag selects text; a press on a table cell
//! selects that cell (`page_table`) and a drag selects cells; keys go to the
//! text selection or, while the page holds a table's cells, to the grid.

use std::sync::Arc;

use eframe::egui::{self, Rect, Response, Ui};
use ledger_layout::{Hit, Layout};
use ledger_model::{BlockId, DocPos, DocRange};

use super::{Preview, Win, go_to_block, page_of};
use crate::doc_view::{EditorState, Op};
use crate::page_input::{self, Input};
use crate::page_objects;
use crate::page_select::Probe;
use crate::page_table::{self, After};
use crate::{page_drop, page_words};
use crate::session::Session;

/// The egui id of the widget over all pages that holds the keyboard.
pub(crate) fn view_id() -> egui::Id {
    egui::Id::unique("ledger-page-view")
}

/// Selected text being dragged to another place: the selection and where it
/// would land now.
#[derive(Clone, Copy)]
pub(super) struct TextDrag {
    range: DocRange,
    pub(super) at: Option<DocPos>,
}

/// A chart or page break dragged to another place: the block and the block it
/// would be dropped onto, with a line to show where.
#[derive(Clone, Copy)]
pub(super) struct BlockDrag {
    block: BlockId,
    at: Option<BlockId>,
    line: Option<(f32, f32, f32)>,
}

/// While a drag is held at the top or bottom edge of the view, scroll that way,
/// faster the further out the pointer is. Call from inside the scroll area.
pub(super) fn auto_scroll(ui: &Ui) {
    const EDGE: f32 = 28.0;
    let Some(p) = ui.ctx().pointer_latest_pos() else { return };
    let clip = ui.clip_rect();
    let dy = if p.y < clip.top() + EDGE {
        clip.top() + EDGE - p.y
    } else if p.y > clip.bottom() - EDGE {
        clip.bottom() - EDGE - p.y
    } else {
        return;
    };
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    ui.scroll_with_delta(egui::vec2(0.0, dy.clamp(-100.0, 100.0) * 10.0 * dt));
    ui.ctx().request_repaint();
}

impl Preview {
    /// Clicks, drags and keys on the pages. `rects` are the pages on screen.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pointer(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        ed: &mut EditorState,
        resp: &Response,
        rects: &[Rect],
        full: &Arc<Layout>,
        window: Option<&Win>,
        scale: f32,
        caret_rect: Option<Rect>,
    ) {
        if resp.has_focus() {
            page_input::report_ime(ui, resp.rect, caret_rect, &self.preedit);
        } else {
            self.preedit.clear();
        }
        // The cells' hold ends when the grid selection went to another table or away.
        if let Some(f) = self.cells
            && ed.grid.as_ref().is_none_or(|g| g.block != f.block || !g.on_page)
        {
            self.cells = None;
        }
        let shift = ui.input(|i| i.modifiers.shift);
        let at = |pos: egui::Pos2| -> Option<(usize, Hit)> {
            let (d, rect) = nearest_page(rects, pos)?;
            let (layout, i) = page_of(full, window, d);
            let p = (pos.clamp(rect.min, rect.max) - rect.min) / scale;
            layout.hit(i, p.x, p.y).map(|h| (d, h))
        };
        if resp.drag_started() || resp.clicked() {
            self.preedit.clear();
            self.pending = None;
        }
        let mut ops: Vec<Op> = Vec::new();
        if resp.drag_stopped()
            && let Some(d) = self.drop.take()
        {
            let copy = ui.input(|i| i.modifiers.command);
            if let Some(to) = d.at
                && let Some(r) = page_drop::drop_text(session, d.range, to, copy)
            {
                self.sel = Some(r);
                self.goal_x = None;
            }
        }
        if resp.drag_stopped()
            && let Some(m) = self.moving.take()
            && let Some(target) = m.at
        {
            session.end_typing();
            session.move_block_onto(m.block, target);
            self.sel = Some(page_objects::whole(m.block));
        }
        if let Some((y, x0, x1)) = self.moving.and_then(|m| m.line) {
            ui.painter().line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], egui::Stroke::new(2.0, egui::Color32::from_rgb(40, 90, 200)));
        }
        if resp.drag_started() {
            self.word_drag = None;
            let origin = ui.input(|i| i.pointer.press_origin());
            match origin.and_then(at) {
                Some((d, Hit::Cell { block, row, col })) => {
                    self.cell_drag = true;
                    self.press_cell(ui, session, ed, BlockId(block), (row, col), d, shift, &mut ops);
                }
                // A press on a chart or page break selects it and a drag moves it.
                Some((_, Hit::Block { block })) if !session.is_read_only() => {
                    self.cell_drag = false;
                    self.leave_cells(ed, &mut ops);
                    resp.request_focus();
                    session.end_typing();
                    let block = BlockId(block);
                    self.sel = Some(page_objects::whole(block));
                    self.moving = Some(BlockDrag { block, at: None, line: None });
                    go_to_block(session, ed, block);
                }
                // A press on selected text picks it up to move it.
                Some((_, hit @ Hit::Text { .. }))
                    if !shift && self.sel.is_some_and(|s| page_drop::contains(&session.doc, s, self.pos_of(session, hit))) =>
                {
                    self.cell_drag = false;
                    resp.request_focus();
                    session.end_typing();
                    self.drop = self.sel.map(|range| TextDrag { range, at: None });
                }
                Some((_, hit)) => {
                    self.cell_drag = false;
                    self.leave_cells(ed, &mut ops);
                    resp.request_focus();
                    session.end_typing();
                    let p = self.pos_of(session, hit);
                    // A press right after a click on the same word: the drag selects by words.
                    let started = ui.input(|i| i.pointer.press_start_time()).unwrap_or(0.0);
                    let within = ui.ctx().options(|o| o.input_options.max_double_click_delay);
                    self.word_drag = None;
                    let word = match self.last_click {
                        Some((t, at, 1)) if !shift && started - t < within && at.block == p.block && at.offset.abs_diff(p.offset) <= 1 => {
                            page_words::select_word(session, p)
                        }
                        _ => None,
                    };
                    if let Some(w) = word {
                        self.sel = Some(w);
                        self.word_drag = Some(w);
                    } else {
                        self.sel = Some(match (shift, self.sel) {
                            (true, Some(s)) => DocRange::new(s.anchor, p),
                            _ => DocRange::caret(p),
                        });
                    }
                    self.goal_x = None;
                }
                None => {}
            }
        } else if resp.dragged() {
            match (self.cells, resp.interact_pointer_pos().and_then(at)) {
                (Some(f), Some((_, Hit::Cell { block, row, col }))) if self.cell_drag && f.block.0 == block => {
                    page_table::drag_to(session, ed, f.block, (row, col));
                }
                (_, Some((d, hit))) if self.moving.is_some() => {
                    let at = match hit {
                        Hit::Text { block, .. } | Hit::Cell { block, .. } | Hit::Block { block } | Hit::Link { block, .. } => BlockId(block),
                    };
                    let (y, r) = (resp.interact_pointer_pos().map_or(0.0, |p| p.y), rects[d]);
                    if let Some(m) = self.moving.as_mut() {
                        m.at = Some(at);
                        m.line = Some((y, r.left(), r.right()));
                    }
                }
                (_, Some((_, hit))) if self.drop.is_some() => {
                    let at = self.pos_of(session, hit);
                    if let Some(d) = self.drop.as_mut() {
                        d.at = Some(at);
                    }
                }
                (_, Some((_, hit))) if !self.cell_drag && self.word_drag.is_some() => {
                    let to = self.pos_of(session, hit);
                    if let Some(first) = self.word_drag {
                        self.sel = Some(page_words::extend_by_word(session, first, to));
                    }
                }
                (_, Some((_, hit))) if !self.cell_drag => {
                    if let Some(s) = self.sel {
                        self.sel = Some(DocRange::new(s.anchor, self.pos_of(session, hit)));
                    }
                }
                _ => {}
            }
        } else if resp.clicked()
            && let Some((d, hit)) = resp.interact_pointer_pos().and_then(at)
        {
            match hit {
                Hit::Cell { block, row, col } => {
                    self.press_cell(ui, session, ed, BlockId(block), (row, col), d, shift, &mut ops);
                    if resp.double_clicked() {
                        page_table::start_edit(session, ed);
                    }
                }
                hit => {
                    self.leave_cells(ed, &mut ops);
                    resp.request_focus();
                    let count = if resp.triple_clicked() { 3 } else if resp.double_clicked() { 2 } else { 1 };
                    self.click(session, ed, hit, shift, count, ui.input(|i| i.time));
                }
            }
        }
        // A right click outside the selection moves the caret there first.
        if resp.secondary_clicked()
            && let Some((_, hit @ Hit::Text { .. })) = resp.interact_pointer_pos().and_then(at)
            && !self.sel.is_some_and(|s| page_drop::contains(&session.doc, s, self.pos_of(session, hit)))
        {
            self.leave_cells(ed, &mut ops);
            self.click(session, ed, hit, false, 1, ui.input(|i| i.time));
        }
        if resp.secondary_clicked() {
            self.misspelled = resp
                .interact_pointer_pos()
                .and_then(at)
                .filter(|(_, hit)| matches!(hit, Hit::Text { .. }) && !session.is_read_only())
                .and_then(|(_, hit)| crate::spell_ui::at(self, session, self.pos_of(session, hit)));
        }
        if let Some((found, choice)) = self.context_menu(resp) {
            crate::spell_ui::apply(self, session, &found, choice);
        }
        if resp.has_focus() {
            let typed = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_))));
            if self.cells.is_some() {
                self.cell_keys(ui, session, ed, &mut ops);
                self.reveal_cell |= typed;
            } else if let Some(sel) = self.sel {
                self.keys(ui, session, sel, full);
                // Up or Down onto a table: its cells take the keys, starting at the top or bottom row.
                if self.goal_x.is_some()
                    && let Some(s) = self.sel
                    && let Some(b) = page_objects::selected_block(&session.doc, s)
                    && session.table_of_block(b).is_some()
                {
                    let down = ui.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::PageDown));
                    self.cells = page_table::enter(session, ed, b, down, 0);
                    self.sel = None;
                    self.goal_x = None;
                    self.reveal_cell = true;
                }
                // The caret follows the keys.
                if typed && let Some(s) = self.sel {
                    self.reveal = Some((s.focus, None));
                }
            }
        }
        page_table::run(session, ops);
        if resp.clicked() || resp.drag_started() {
            self.active = Some(ed.current);
        }
    }

    /// The right-click menu on the page: Cut, Copy, Paste, Select all. The
    /// commands run with the next keys, so they act on the page selection.
    fn context_menu(&mut self, resp: &Response) -> Option<(crate::spell_ui::Misspelled, crate::spell_ui::Choice)> {
        let has_sel = self.cells.is_none() && self.sel.is_some_and(|s| !s.is_collapsed());
        let on_text = self.cells.is_none() && self.sel.is_some();
        let found = self.misspelled.take();
        let mut picked = None;
        let open = resp.context_menu(|ui| {
            if let Some(f) = &found
                && let Some(c) = crate::spell_ui::menu(ui, f)
            {
                picked = Some(c);
                ui.close();
            }
            let mut run = |ui: &mut Ui, label: &str, enabled: bool, input: Option<Input>| {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    match input {
                        Some(i) => self.queued.push(i),
                        None => ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste),
                    }
                    ui.memory_mut(|m| m.request_focus(view_id()));
                    ui.ctx().request_repaint();
                    ui.close();
                }
            };
            run(ui, "Cut", has_sel, Some(Input::Cut));
            run(ui, "Copy", has_sel, Some(Input::Copy));
            run(ui, "Paste", on_text, None);
            ui.separator();
            run(ui, "Select all", true, Some(Input::SelectAll));
        });
        match picked {
            Some(c) => found.map(|f| (f, c)),
            None => {
                if open.is_some() {
                    self.misspelled = found;
                }
                None
            }
        }
    }

    /// A press on a cell: select it, or point at it while a formula is typed.
    #[allow(clippy::too_many_arguments)]
    fn press_cell(
        &mut self,
        ui: &Ui,
        session: &mut Session,
        ed: &mut EditorState,
        block: BlockId,
        cell: (ledger_model::RowId, ledger_model::ColId),
        page: usize,
        shift: bool,
        ops: &mut Vec<Op>,
    ) {
        let focus = page_table::press(ui.ctx(), session, ed, block, cell, page, shift, ops);
        if focus.is_none() {
            return;
        }
        self.cells = focus;
        self.sel = None;
        self.goal_x = None;
        self.last_jump = Some(block);
        ed.scroll_to = Some(block);
        // Pointing keeps the formula's text box; otherwise the page takes the keys.
        if ed.grid.as_ref().is_none_or(|g| g.editing.is_none()) {
            ui.memory_mut(|m| m.request_focus(view_id()));
        }
    }

    /// The page lets go of a table's cells: a cell being typed into is stored.
    fn leave_cells(&mut self, ed: &mut EditorState, ops: &mut Vec<Op>) {
        if self.cells.take().is_some() {
            if let Some(mut g) = ed.grid.take() {
                g.commit(ops);
            }
            ed.current = None;
        }
    }

    fn cell_keys(&mut self, ui: &mut Ui, session: &mut Session, ed: &mut EditorState, ops: &mut Vec<Op>) {
        let page = self.cells.map_or(0, |f| f.page);
        match page_table::keys(ui, view_id(), session, ed, ops) {
            After::Cells => {}
            After::Text(r) => {
                self.cells = None;
                self.sel = Some(r);
            }
            After::Table(b, down) => self.cells = page_table::enter(session, ed, b, down, page),
        }
    }

    /// The document place a hit stands for. A table or chart counts as before it,
    /// or after it when the selection's anchor is above it.
    fn pos_of(&self, session: &Session, hit: Hit) -> DocPos {
        match hit {
            Hit::Text { block, offset } => DocPos::new(BlockId(block), offset),
            Hit::Cell { block, .. } | Hit::Block { block } | Hit::Link { block, .. } => {
                let index = |b: BlockId| session.doc.block_index(b);
                let below = self.sel.is_some_and(|s| index(s.anchor.block) < index(BlockId(block)));
                DocPos::new(BlockId(block), usize::from(below))
            }
        }
    }

    /// A click on the page; `count` 2 selects the word, 3 the paragraph.
    fn click(&mut self, session: &mut Session, ed: &mut EditorState, hit: Hit, shift: bool, count: u8, now: f64) {
        session.end_typing();
        self.goal_x = None;
        if shift && let Some(s) = self.sel {
            self.sel = Some(DocRange::new(s.anchor, self.pos_of(session, hit)));
            return;
        }
        match hit {
            Hit::Text { block, offset } => {
                let block = BlockId(block);
                let at = DocPos::new(block, offset);
                self.sel = Some(DocRange::caret(at));
                self.last_click = Some((now, at, count));
                let more = match count {
                    3.. => page_words::select_block(session, at),
                    2 => page_words::select_word(session, at),
                    _ => None,
                };
                if more.is_some() {
                    self.sel = more;
                }
                self.last_jump = Some(block);
                ed.scroll_to = Some(block);
                if let (Some(w), Some(src)) = (&self.workers, &self.source) {
                    w.warm(src.clone(), block.0);
                }
            }
            // A line of a contents block leads to its heading or caption (P9-S5).
            Hit::Link { to, .. } => {
                let to = BlockId(to);
                self.sel = Some(DocRange::caret(DocPos::new(to, 0)));
                self.last_jump = Some(to);
                go_to_block(session, ed, to);
            }
            Hit::Cell { block, .. } | Hit::Block { block } => {
                // A chart, page break or table clicked: it is selected as a whole.
                self.sel = Some(page_objects::whole(BlockId(block)));
                self.last_jump = Some(BlockId(block));
                go_to_block(session, ed, BlockId(block));
            }
        }
    }

    fn keys(&mut self, ui: &Ui, session: &mut Session, sel: DocRange, full: &Arc<Layout>) {
        let id = ui.ctx().memory(|m| m.focused());
        if let Some(id) = id {
            ui.ctx().memory_mut(|m| {
                // Tab belongs to the page only in a list item, where it changes the level (P9-S2).
                let tab = session.list_item(sel.focus.block).is_some();
                m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, tab, ..Default::default() })
            });
        }
        let mut inputs = std::mem::take(&mut self.queued);
        inputs.extend(page_input::read(ui));
        if inputs.is_empty() {
            return;
        }
        let mut goal = self.goal_x;
        let view_pt = self.view_pt.max(200.0);
        let mut keep_goal = false;
        // Up and down through the full layout: the window only covers pages near the last edit.
        let mut vertical = |p: DocPos, probe: Probe| -> Option<DocPos> {
            let (up, page) = match probe {
                Probe::LineStart | Probe::LineEnd => {
                    return full.line_edge(p.block.0, p.offset, probe == Probe::LineEnd).map(|o| DocPos::new(p.block, o));
                }
                Probe::Up => (true, false),
                Probe::Down => (false, false),
                Probe::PageUp => (true, true),
                Probe::PageDown => (false, true),
            };
            let b = full.caret(p.block.0, p.offset)?;
            let x = *goal.get_or_insert(b.x);
            // A page key goes line by line until about a screenful is covered, or something that is not text.
            let (mut at, mut last) = (p, None);
            let (start_page, start_y) = (b.page, b.top);
            for _ in 0..if page { 120 } else { 1 } {
                let next = match full.vertical(at.block.0, at.offset, up, x) {
                    Some(Hit::Text { block, offset }) => DocPos::new(BlockId(block), offset),
                    Some(Hit::Cell { block, .. } | Hit::Block { block } | Hit::Link { block, .. }) => {
                        return Some(DocPos::new(BlockId(block), usize::from(!up)));
                    }
                    None => break,
                };
                last = Some(next);
                at = next;
                if !page {
                    break;
                }
                let Some(c) = full.caret(next.block.0, next.offset) else { break };
                let pages = c.page.abs_diff(start_page) as f32;
                if pages * 800.0 + (c.top - start_y).abs() >= view_pt {
                    break;
                }
            }
            last
        };
        self.sel = page_input::apply(ui, session, &mut self.board, sel, inputs, &mut vertical, &mut keep_goal, &mut self.pending, &mut self.preedit);
        self.goal_x = if keep_goal { goal } else { None };
    }
}

/// The page under `pos`, or the nearest one above or below it.
fn nearest_page(rects: &[Rect], pos: egui::Pos2) -> Option<(usize, Rect)> {
    rects
        .iter()
        .enumerate()
        .min_by(|a, b| dist(a.1, pos).total_cmp(&dist(b.1, pos)))
        .map(|(d, r)| (d, *r))
}

fn dist(r: &Rect, p: egui::Pos2) -> f32 {
    // Pages side by side (two-page view) differ in x; one above the other in y.
    let dy = if p.y < r.top() { r.top() - p.y } else if p.y > r.bottom() { p.y - r.bottom() } else { 0.0 };
    let dx = if p.x < r.left() { r.left() - p.x } else if p.x > r.right() { p.x - r.right() } else { 0.0 };
    dy.hypot(dx)
}
