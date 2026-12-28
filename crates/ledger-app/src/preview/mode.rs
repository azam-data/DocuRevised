//! The page as the main editing surface (P8-S8): in page mode the block
//! column is gone, so the page selection stands in for the column's caret, and
//! what the commands leave in `EditorState::focus` goes back to the page.

use eframe::egui::{Align, Rect, Ui, Vec2};
use ledger_model::{BlockId, DocPos, DocRange};

use super::{Preview, caret_box};
use crate::doc_view::EditorState;
use crate::page_objects;
use crate::page_table;
use crate::session::{Caret, Session};

impl Preview {
    /// Make the page the editing surface (or give it back to the block column).
    pub fn set_page_mode(&mut self, on: bool) {
        self.page_mode = on;
        if on {
            self.open = true;
        }
    }

    pub fn page_mode(&self) -> bool {
        self.page_mode
    }

    /// Take the caret a command or a click left in `ed.focus` onto the page.
    pub(super) fn take_focus(&mut self, session: &Session, ed: &mut EditorState) {
        let Some(f) = ed.focus.take() else { return };
        match f {
            Caret::Text { block, start, end } => {
                self.sel = Some(DocRange::new(DocPos::new(block, start), DocPos::new(block, end)));
                self.cells = None;
                if ed.grid.is_some() {
                    ed.grid = None;
                }
            }
            // A table in cell mode keeps its cells; any other block is selected whole.
            Caret::Block(b) if self.cells.is_some_and(|c| c.block == b) => {}
            Caret::Block(b) => {
                self.sel = Some(page_objects::whole(b));
                self.cells = None;
            }
        }
        self.goal_x = None;
        self.reveal = Some((self.sel.map_or(DocPos::new(f.block(), 0), |s| s.focus), None));
        let _ = session;
    }

    /// What the column's caret would be: the page selection, for the commands that read `ed.current`.
    pub(super) fn sync_editor(&mut self, session: &Session, ed: &mut EditorState) {
        if self.cells.is_some() {
            self.active = Some(ed.current);
            return;
        }
        ed.current = self.sel.and_then(|r| {
            let r = DocRange::new(ledger_model::clamp(&session.doc, r.anchor)?, ledger_model::clamp(&session.doc, r.focus)?);
            Some(match page_objects::selected_block(&session.doc, r) {
                Some(b) => Caret::Block(b),
                None if r.anchor.block == r.focus.block => Caret::Text {
                    block: r.focus.block,
                    start: r.anchor.offset.min(r.focus.offset),
                    end: r.anchor.offset.max(r.focus.offset),
                },
                None => Caret::at(r.focus.block, r.focus.offset),
            })
        });
        self.active = Some(ed.current);
    }

    /// Put the caret at the start of `block` and scroll it to the top of the view (the Outline's click).
    pub fn go_to(&mut self, block: BlockId) {
        self.sel = Some(DocRange::caret(DocPos::new(block, 0)));
        self.goal_x = None;
        self.cells = None;
        self.scroll_to(block, Some(Align::TOP));
    }

    /// Scroll so that `pos` is visible; `align` puts it at the top, middle or bottom
    /// of the view, `None` only as far as needed. Done on the next frame drawn.
    pub fn scroll_to(&mut self, block: BlockId, align: Option<Align>) {
        self.reveal = Some((DocPos::new(block, 0), align));
    }

    /// Scroll so that the text at `pos` is in the middle of the view.
    pub(crate) fn scroll_to_pos(&mut self, pos: DocPos) {
        self.reveal = Some((pos, Some(Align::Center)));
    }

    /// Carry out a pending scroll from inside the scroll area, where the pages' rects are known.
    pub(super) fn do_reveal(
        &mut self,
        ui: &Ui,
        session: &Session,
        ed: &EditorState,
        rects: &[Rect],
        scale: f32,
        full: &std::sync::Arc<ledger_layout::Layout>,
    ) {
        if std::mem::take(&mut self.reveal_cell)
            && let Some(f) = self.cells
            && let Some(g) = ed.grid.as_ref().filter(|g| g.block == f.block)
            && let Some(id) = session.table_of_block(f.block)
            && let Some(t) = session.doc.tables.get(&id)
        {
            let (r, c) = g.cursor();
            // The page the cell is drawn on may be one that is not on screen.
            let target = (0..full.page_count().min(rects.len())).find_map(|p| {
                full.tables(p).iter().filter(|tb| tb.block == f.block.0).find_map(|tb| page_table::rect_of(t, tb, rects[p], scale, (r, r), (c, c)))
            });
            if let Some(rect) = target {
                ui.scroll_to_rect(rect.expand(8.0), None);
            }
            return;
        }
        let Some((pos, align)) = self.reveal else { return };
        let Some((page, x, top, bottom)) = caret_box(full, self.window.as_ref(), pos).filter(|_| session.doc.block_index(pos.block).is_some()) else {
            // Its page is not there yet (P15-S2): scroll when it is.
            if self.head {
                return;
            }
            // A table or chart has no caret: its page rect is the target.
            self.reveal = None;
            return;
        };
        let Some(r) = rects.get(page) else { return };
        let rect = Rect::from_min_max(r.min + Vec2::new(x, top) * scale, r.min + Vec2::new(x + 1.0, bottom) * scale);
        ui.scroll_to_rect(rect.expand2(Vec2::new(0.0, 24.0)), align);
        self.reveal = None;
    }
}
