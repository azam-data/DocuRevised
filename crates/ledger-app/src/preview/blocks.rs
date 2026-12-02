//! Charts, tables and page breaks as objects on the page (P8-S8): page-break
//! marks, shading for a block selected as a whole, and the handles that
//! change a selected chart's width.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use ledger_layout::{BlockBox, Layout};
use ledger_model::{BlockId, ChartSpec};

use crate::chart_edit::Side;
use crate::page_table::Visible;
use crate::session::Session;

const SHADE: Color32 = Color32::from_rgba_premultiplied(40, 90, 200, 40);
const FRAME: Color32 = Color32::from_rgb(40, 90, 200);
const MARK: Color32 = Color32::from_gray(150);
const HANDLE: f32 = 9.0;

/// What a page holds besides text and cells.
pub(crate) struct Marks {
    pub charts: Vec<BlockBox>,
    pub breaks: Vec<(u64, f32)>,
}

/// A page on screen and its marks.
pub(crate) struct Shown {
    pub rect: Rect,
    pub marks: Arc<Marks>,
}

/// A chart's width being dragged: the block and the width it would get.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Resize {
    block: BlockId,
    pct: u8,
}

#[derive(Default)]
pub(crate) struct Objects {
    cache: HashMap<(usize, usize), Arc<Marks>>,
    resize: Option<Resize>,
    /// Pages on screen last frame with their marks.
    pub shown: Vec<Shown>,
}

impl Objects {
    /// The marks of page `i` of `layout`, kept while the layout lives.
    pub fn marks(&mut self, layout: &Arc<Layout>, i: usize) -> Arc<Marks> {
        if self.cache.len() > 64 {
            self.cache.clear();
        }
        let key = (Arc::as_ptr(layout) as usize, i);
        self.cache.entry(key).or_insert_with(|| Arc::new(Marks { charts: layout.block_boxes(i), breaks: layout.page_breaks(i) })).clone()
    }

    /// Dotted lines where a page break ends a page.
    pub fn paint_breaks(ui: &Ui, rect: Rect, marks: &Marks, scale: f32, selected: Option<BlockId>) {
        let painter = ui.painter();
        for &(block, y) in &marks.breaks {
            let y = rect.top() + y * scale + 6.0;
            let on = selected == Some(BlockId(block));
            let (x0, x1) = (rect.left() + 24.0, rect.right() - 24.0);
            let stroke = Stroke::new(if on { 2.0 } else { 1.0 }, if on { FRAME } else { MARK });
            let mut x = x0;
            while x < x1 {
                painter.line_segment([Pos2::new(x, y), Pos2::new((x + 4.0).min(x1), y)], stroke);
                x += 8.0;
            }
            let label = FontId::proportional(10.0);
            let text = painter.layout_no_wrap("Page break".into(), label, if on { FRAME } else { MARK });
            let at = Rect::from_center_size(Pos2::new((x0 + x1) / 2.0, y), text.size() + Vec2::new(10.0, 2.0));
            painter.rect_filled(at, 2.0, Color32::WHITE);
            painter.galley(at.center() - text.size() / 2.0, text, MARK);
        }
    }

    /// Shade the selected block and give a selected chart its width handles.
    /// Returns a width change to apply when a handle was let go.
    pub fn overlay(
        &mut self,
        ui: &mut Ui,
        session: &Session,
        selected: Option<BlockId>,
        tables: &[Visible],
        shown: &[Shown],
        scale: f32,
    ) -> Option<(BlockId, u8)> {
        let id = selected?;
        let painter = ui.painter().clone();
        let boxed = |r: Rect| {
            painter.rect_filled(r, 0.0, SHADE);
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, FRAME), egui::StrokeKind::Outside);
        };
        for v in tables {
            for tb in v.boxes.iter().filter(|b| b.block == id.0) {
                let (x0, top, x1, bottom) = tb.rect();
                boxed(Rect::from_min_max(v.rect.min + Vec2::new(x0, top) * scale, v.rect.min + Vec2::new(x1, bottom) * scale));
            }
        }
        // A chart's or picture's width share (P9-S3: pictures too).
        let width = session
            .chart_of_block(id, Side::Only)
            .and_then(|c| session.doc.charts.get(&c))
            .map(|c| c.width_pct)
            .or_else(|| session.image_of_block(id).map(|i| i.width_pct));
        let mut done = None;
        for s in shown {
            for b in s.marks.charts.iter().filter(|b| b.block == id.0) {
                let rect = Rect::from_min_max(s.rect.min + Vec2::new(b.x0, b.top) * scale, s.rect.min + Vec2::new(b.x1, b.bottom) * scale);
                boxed(rect);
                let Some(width) = width.filter(|_| !session.is_read_only()) else { continue };
                done = done.or(self.handles(ui, id, width, rect));
            }
        }
        done
    }

    /// The two handles at the sides of a chart: dragging one changes the width,
    /// symmetrically about the chart's middle.
    fn handles(&mut self, ui: &mut Ui, block: BlockId, width_pct: u8, rect: Rect) -> Option<(BlockId, u8)> {
        let mut done = None;
        let half = rect.width() / 2.0;
        for (side, x) in [("left", rect.left()), ("right", rect.right())] {
            let at = Rect::from_center_size(Pos2::new(x, rect.center().y), Vec2::splat(HANDLE));
            let r = ui.interact(at.expand(3.0), ui.scope_id().with(("chart-handle", block.0, side)), Sense::drag());
            ui.painter().rect_filled(at, 1.0, Color32::WHITE);
            ui.painter().rect_stroke(at, 1.0, Stroke::new(1.5, FRAME), egui::StrokeKind::Inside);
            if r.hovered() || r.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if r.dragged()
                && let Some(p) = r.interact_pointer_pos()
            {
                let wanted = (p.x - rect.center().x).abs() / half.max(1.0) * f32::from(width_pct);
                let pct = wanted.round().clamp(f32::from(ChartSpec::MIN_WIDTH_PCT), 100.0) as u8;
                self.resize = Some(Resize { block, pct });
            }
            if r.drag_stopped()
                && let Some(Resize { block, pct }) = self.resize.take()
                && pct != width_pct
            {
                done = Some((block, pct));
            }
        }
        // The width it would get, while the handle is held.
        if let Some(r) = self.resize.filter(|r| r.block == block) {
            let w = half * f32::from(r.pct) / f32::from(width_pct.max(1));
            let preview = Rect::from_center_size(rect.center(), Vec2::new(w * 2.0, rect.height()));
            ui.painter().rect_stroke(preview, 0.0, Stroke::new(1.0, FRAME), egui::StrokeKind::Outside);
            ui.painter().text(preview.center_top() + Vec2::new(0.0, 3.0), Align2::CENTER_TOP, format!("{} %", r.pct), FontId::proportional(11.0), FRAME);
        }
        done
    }
}
