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
use crate::page_input;
use crate::page_table::{self, After};
use crate::session::Session;

/// The egui id of the widget over all pages that holds the keyboard.
pub(crate) fn view_id() -> egui::Id {
    egui::Id::unique("ledger-page-view")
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
        if resp.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin());
            match origin.and_then(at) {
                Some((d, Hit::Cell { block, row, col })) => {
                    self.cell_drag = true;
                    self.press_cell(ui, session, ed, BlockId(block), (row, col), d, shift, &mut ops);
                }
                Some((_, hit)) => {
                    self.cell_drag = false;
                    self.leave_cells(ed, &mut ops);
                    resp.request_focus();
                    session.end_typing();
                    let p = self.pos_of(session, hit);
                    self.sel = Some(match (shift, self.sel) {
                        (true, Some(s)) => DocRange::new(s.anchor, p),
                        _ => DocRange::caret(p),
                    });
                    self.goal_x = None;
                }
                None => {}
            }
        } else if resp.dragged() {
            match (self.cells, resp.interact_pointer_pos().and_then(at)) {
                (Some(f), Some((_, Hit::Cell { block, row, col }))) if self.cell_drag && f.block.0 == block => {
                    page_table::drag_to(session, ed, f.block, (row, col));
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
                    self.click(session, ed, hit, shift);
                }
            }
        }
        if resp.has_focus() {
            if self.cells.is_some() {
                self.cell_keys(ui, session, ed, &mut ops);
            } else if let Some(sel) = self.sel {
                self.keys(ui, session, sel, full);
            }
        }
        page_table::run(session, ops);
        if resp.clicked() || resp.drag_started() {
            self.active = Some(ed.current);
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
            Hit::Cell { block, .. } | Hit::Block { block } => {
                let index = |b: BlockId| session.doc.block_index(b);
                let below = self.sel.is_some_and(|s| index(s.anchor.block) < index(BlockId(block)));
                DocPos::new(BlockId(block), usize::from(below))
            }
        }
    }

    fn click(&mut self, session: &mut Session, ed: &mut EditorState, hit: Hit, shift: bool) {
        session.end_typing();
        self.goal_x = None;
        if shift && let Some(s) = self.sel {
            self.sel = Some(DocRange::new(s.anchor, self.pos_of(session, hit)));
            return;
        }
        match hit {
            Hit::Text { block, offset } => {
                let block = BlockId(block);
                self.sel = Some(DocRange::caret(DocPos::new(block, offset)));
                self.last_jump = Some(block);
                ed.scroll_to = Some(block);
                if let (Some(w), Some(src)) = (&self.workers, &self.source) {
                    w.warm(src.clone(), block.0);
                }
            }
            Hit::Cell { block, .. } | Hit::Block { block } => {
                self.sel = None;
                self.last_jump = Some(BlockId(block));
                go_to_block(session, ed, BlockId(block));
            }
        }
    }

    fn keys(&mut self, ui: &Ui, session: &mut Session, sel: DocRange, full: &Arc<Layout>) {
        let id = ui.ctx().memory(|m| m.focused());
        if let Some(id) = id {
            ui.ctx().memory_mut(|m| {
                m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
            });
        }
        let inputs = page_input::read(ui);
        if inputs.is_empty() {
            return;
        }
        let mut goal = self.goal_x;
        let mut keep_goal = false;
        // Up and down through the full layout: the window only covers pages near the last edit.
        let mut vertical = |p: DocPos, up: bool| -> Option<DocPos> {
            let b = full.caret(p.block.0, p.offset)?;
            let x = *goal.get_or_insert(b.x);
            match full.vertical(p.block.0, p.offset, up, x)? {
                Hit::Text { block, offset } => Some(DocPos::new(BlockId(block), offset)),
                Hit::Cell { block, .. } | Hit::Block { block } => Some(DocPos::new(BlockId(block), usize::from(!up))),
            }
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
    if p.y < r.top() {
        r.top() - p.y
    } else if p.y > r.bottom() {
        p.y - r.bottom()
    } else {
        0.0
    }
}
