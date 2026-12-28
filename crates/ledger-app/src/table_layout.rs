//! Where a table's cells go and how they look: column widths that fill the text
//! width (see `col_width`), the font shrunk when content cannot fit, merged
//! header cells, the unit caption, borders, shading and alignment. `grid` uses
//! this for both drawing and hit testing.

use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use ledger_calc::show;
use ledger_model::{Borders, CellInput, ColId, HAlign, LineStyle, RowId, Shading, Table};

use crate::col_width::{column_widths, drag, fit_scale};
use crate::doc_view::{FAINT, INK};
use crate::session::Session;

const HEADER_BG: Color32 = Color32::from_gray(232);
/// Totals row and column, darker than the header.
const TOTAL_BG: Color32 = Color32::from_gray(214);
const BAND_BG: Color32 = Color32::from_gray(246);
const LINE: Color32 = Color32::from_gray(150);
/// Lines that do not print, so cells can still be found while editing.
const GUIDE: Color32 = Color32::from_gray(228);
/// Error values (`#DIV/0!` and the like).
pub(crate) const ERROR_INK: Color32 = Color32::from_rgb(190, 30, 30);

pub(crate) struct Layout {
    /// Top-left of the whole block (caption included).
    origin: Pos2,
    /// Column edges from the left of the table, `columns + 1` of them.
    x: Vec<f32>,
    rows: usize,
    pub row_h: f32,
    /// Height of the caption line above the cells (0 without a caption).
    caption_h: f32,
    /// Font size in pixels after any shrink to fit.
    pub size: f32,
    pub pad: f32,
    /// Merged header cells: (row, first column, last column).
    spans: Vec<(usize, usize, usize)>,
}

impl Layout {
    /// Measure `t` at font `size` (pixels), shrinking down to `min_size` when its
    /// content cannot fit `width`. `resize` previews a border drag: (column, dx).
    pub fn measure(
        ui: &Ui,
        t: &Table,
        session: &Session,
        size: f32,
        min_size: f32,
        width: f32,
        resize: Option<(usize, f32)>,
    ) -> Self {
        let spans = t.merged_spans();
        let weights: Vec<Option<u32>> = t.columns.iter().map(|c| c.weight).collect();
        let natural = natural_widths(ui, t, session, &spans, size);
        let size = (size * fit_scale(&weights, &natural, width)).max(min_size.min(size));
        let pad = size * 0.4;
        let natural = natural_widths(ui, t, session, &spans, size);
        let mut widths = column_widths(&weights, &natural, width);
        if let Some((i, dx)) = resize {
            widths = drag(&widths, i, dx, size * 1.5);
        }
        let mut x = vec![0.0];
        for w in &widths {
            x.push(x.last().unwrap() + w);
        }
        let caption_h = if t.style.caption_in(session.calc().doc_unit()).is_some() { size * 1.5 } else { 0.0 };
        Self { origin: Pos2::ZERO, x, rows: t.rows.len(), row_h: size * 1.7, caption_h, size, pad, spans }
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(*self.x.last().unwrap_or(&0.0), self.caption_h + self.row_h * self.rows.max(1) as f32)
    }

    pub fn place(&mut self, origin: Pos2) {
        self.origin = origin;
    }

    /// The rows inside `clip`: a long table draws and takes clicks on those only (P15-S3).
    pub fn rows_in(&self, clip: Rect) -> std::ops::Range<usize> {
        let top = self.grid().top();
        let at = |y: f32| (((y - top) / self.row_h.max(1.0)).max(0.0) as usize).min(self.rows);
        at(clip.top()).saturating_sub(1)..(at(clip.bottom()) + 2).min(self.rows)
    }

    /// Current column widths in pixels.
    pub fn widths(&self) -> Vec<f32> {
        self.x.windows(2).map(|w| w[1] - w[0]).collect()
    }

    /// The cells area (without the caption).
    pub fn grid(&self) -> Rect {
        Rect::from_min_size(self.origin + Vec2::new(0.0, self.caption_h), self.size() - Vec2::new(0.0, self.caption_h))
    }

    /// One cell, ignoring merges.
    pub fn cell_rect(&self, r: usize, c: usize) -> Rect {
        let top = self.origin.y + self.caption_h + r as f32 * self.row_h;
        let c = c.min(self.x.len().saturating_sub(2));
        Rect::from_min_max(
            Pos2::new(self.origin.x + self.x[c], top),
            Pos2::new(self.origin.x + self.x[c + 1], top + self.row_h),
        )
    }

    /// The merge that covers (r, c): its first and last column.
    pub fn merge_at(&self, r: usize, c: usize) -> Option<(usize, usize)> {
        self.spans.iter().find(|&&(mr, a, b)| mr == r && (a..=b).contains(&c)).map(|&(_, a, b)| (a, b))
    }

    /// The cell as shown: a merged cell covers its whole span.
    pub fn shown_rect(&self, r: usize, c: usize) -> Rect {
        match self.merge_at(r, c) {
            Some((a, b)) => self.cell_rect(r, a).union(self.cell_rect(r, b)),
            None => self.cell_rect(r, c),
        }
    }

    /// The cell that holds the content at (r, c): the first of its merge.
    pub fn anchor(&self, r: usize, c: usize) -> (usize, usize) {
        (r, self.merge_at(r, c).map_or(c, |(a, _)| a))
    }

    /// The border on the right of column `c`, as a thin strip to drag.
    pub fn border_strip(&self, c: usize) -> Rect {
        let g = self.grid();
        let x = self.origin.x + self.x[c + 1];
        Rect::from_min_max(Pos2::new(x - 3.0, g.top()), Pos2::new(x + 3.0, g.bottom()))
    }

    /// Shading, text, borders and the caption. The cell being edited is left empty.
    pub fn paint(&self, painter: &Painter, t: &Table, session: &Session, editing: Option<(RowId, ColId)>) {
        let ncols = t.columns.len();
        if ncols == 0 {
            return;
        }
        let header = t.header_rows as usize;
        let seen = self.rows_in(painter.clip_rect());
        for r in seen.clone() {
            let fill = match t.style.shading {
                Shading::Header | Shading::Banded if r < header => Some(HEADER_BG),
                Shading::Banded if (r - header) % 2 == 1 => Some(BAND_BG),
                _ => None,
            };
            if let Some(fill) = fill {
                painter.rect_filled(self.cell_rect(r, 0).union(self.cell_rect(r, ncols - 1)), 0.0, fill);
            }
        }
        self.paint_lines(painter, t);
        self.paint_totals(painter, t);
        self.paint_cell_looks(painter, t, session.calc());
        for (r, &row) in t.rows.iter().enumerate().take(seen.end).skip(seen.start) {
            for (c, col) in t.columns.iter().enumerate() {
                if self.anchor(r, c) != (r, c) || editing == Some((row, col.id)) {
                    continue;
                }
                let cell = t.cell(row, col.id);
                if cell.is_none() && session.calc().value(t.id, row, col.id).is_none() {
                    continue;
                }
                let merged = self.merge_at(r, c).is_some();
                let (text, align, color) = cell_look(t, session, r, c, show::input_of(t, row, col.id), merged);
                let cr = self.shown_rect(r, c);
                if cell.is_some_and(|c| c.roll_clear) {
                    // An input cleared on roll forward (P9-S7): a blue corner, on screen only.
                    let k = (self.size * 0.6).max(4.0);
                    let tl = cr.left_top();
                    let pts = vec![tl, tl + Vec2::new(k, 0.0), tl + Vec2::new(0.0, k)];
                    painter.add(eframe::egui::Shape::convex_polygon(pts, ROLL_MARK, Stroke::NONE));
                }
                let (pos, anchor) = match align {
                    HAlign::Left => (cr.left_center() + Vec2::new(self.pad, 0.0), Align2::LEFT_CENTER),
                    HAlign::Center => (cr.center(), Align2::CENTER_CENTER),
                    HAlign::Right => (cr.right_center() - Vec2::new(self.pad, 0.0), Align2::RIGHT_CENTER),
                };
                let font = FontId::proportional(self.size);
                let clip = painter.with_clip_rect(cr.shrink(1.0));
                if t.style.is_total(t.rows.len(), ncols, r, c) {
                    // Bold by painting the text twice, a pixel apart (egui has no bold face here).
                    clip.text(pos + Vec2::new(0.6, 0.0), anchor, &text, font.clone(), color);
                }
                clip.text(pos, anchor, text, font, color);
            }
        }
        if let Some(unit) = t.style.caption_in(session.calc().doc_unit()) {
            let pos = Pos2::new(self.origin.x + self.x[ncols], self.origin.y + self.caption_h * 0.45);
            painter.text(pos, Align2::RIGHT_CENTER, unit, FontId::proportional(self.size * 0.9), FAINT);
        }
    }

    /// Each cell's own fill and edge lines (P9-S12), over the table's.
    fn paint_cell_looks(&self, painter: &Painter, t: &Table, calc: &ledger_calc::Calc) {
        let seen = self.rows_in(painter.clip_rect());
        for (r, &row) in t.rows.iter().enumerate().take(seen.end).skip(seen.start) {
            for (c, col) in t.columns.iter().enumerate() {
                if self.anchor(r, c) != (r, c) {
                    continue;
                }
                let cell = t.cell(row, col.id);
                let rect = self.shown_rect(r, c);
                if let Some(f) = calc.look(t.id, row, col.id).fill.or(cell.and_then(|c| c.fill)) {
                    painter.rect_filled(rect, 0.0, Color32::from_rgb(f.0, f.1, f.2));
                }
                let Some(cell) = cell else { continue };
                let b = &cell.borders;
                let sides = [
                    (b.top, rect.left_top(), rect.right_top(), Vec2::new(0.0, 2.5)),
                    (b.bottom, rect.left_bottom(), rect.right_bottom(), Vec2::new(0.0, -2.5)),
                    (b.left, rect.left_top(), rect.left_bottom(), Vec2::new(2.5, 0.0)),
                    (b.right, rect.right_top(), rect.right_bottom(), Vec2::new(-2.5, 0.0)),
                ];
                for (edge, a, z, inward) in sides {
                    let Some(e) = edge else { continue };
                    let stroke = Stroke::new((e.points() * self.size / 7.5).max(1.0), Color32::from_rgb(e.color.0, e.color.1, e.color.2));
                    match e.style {
                        LineStyle::Dashed => painter.extend(eframe::egui::Shape::dashed_line(&[a, z], stroke, 4.0, 3.0)),
                        LineStyle::Dotted => painter.extend(eframe::egui::Shape::dotted_line(&[a, z], stroke.color, 3.0, stroke.width / 2.0 + 0.3)),
                        LineStyle::Double => {
                            painter.line_segment([a, z], stroke);
                            painter.line_segment([a + inward, z + inward], stroke);
                        }
                        LineStyle::Solid => {
                            painter.line_segment([a, z], stroke);
                        }
                    }
                }
            }
        }
    }

    /// The totals row and column: darker shading and a heavy line before them.
    fn paint_totals(&self, painter: &Painter, t: &Table) {
        let (nrows, ncols) = (t.rows.len(), t.columns.len());
        if nrows == 0 || ncols == 0 {
            return;
        }
        let heavy = Stroke::new(1.6, Color32::from_gray(90));
        if t.style.is_total(nrows, ncols, nrows - 1, 0) && t.style.total_row {
            let band = self.cell_rect(nrows - 1, 0).union(self.cell_rect(nrows - 1, ncols - 1));
            painter.rect_filled(band, 0.0, TOTAL_BG);
            painter.hline(band.x_range(), band.top(), heavy);
        }
        if t.style.is_total(nrows, ncols, 0, ncols - 1) && t.style.total_col {
            let band = self.cell_rect(0, ncols - 1).union(self.cell_rect(nrows - 1, ncols - 1));
            painter.rect_filled(band, 0.0, TOTAL_BG);
            painter.vline(band.left(), band.y_range(), heavy);
        }
    }

    /// Borders by preset, with faint guides where the preset draws nothing.
    fn paint_lines(&self, painter: &Painter, t: &Table) {
        let g = self.grid();
        let (nrows, ncols) = (t.rows.len(), t.columns.len());
        let header = (t.header_rows as usize).min(nrows);
        let line = Stroke::new(1.0, LINE);
        let heavy = Stroke::new(1.6, Color32::from_gray(90));
        let guide = Stroke::new(1.0, GUIDE);
        let y = |r: usize| g.top() + r as f32 * self.row_h;
        let hline = |r: usize, s: Stroke| painter.hline(g.x_range(), y(r), s);
        // Vertical lines, broken where a merged cell spans them.
        let vline = |c: usize, s: Stroke| {
            let x = self.origin.x + self.x[c];
            for r in self.rows_in(painter.clip_rect()) {
                if self.merge_at(r, c).is_none_or(|(a, _)| a == c) {
                    painter.vline(x, y(r)..=y(r + 1), s);
                }
            }
        };
        let outer = matches!(t.style.borders, Borders::Grid | Borders::Outline);
        for c in 1..ncols {
            vline(c, if t.style.borders == Borders::Grid { line } else { guide });
        }
        for r in self.rows_in(painter.clip_rect()).filter(|r| *r > 0) {
            let s = match t.style.borders {
                _ if r == header && t.style.borders != Borders::None => heavy,
                Borders::Grid | Borders::Rows => line,
                _ => guide,
            };
            hline(r, s);
        }
        if outer {
            painter.rect_stroke(g, 0.0, line, StrokeKind::Inside);
        } else {
            let edge = if t.style.borders == Borders::Rows { line } else { guide };
            hline(0, edge);
            hline(nrows, edge);
            painter.vline(g.left(), g.y_range(), guide);
            painter.vline(g.right(), g.y_range(), guide);
        }
    }
}

const SAMPLE: usize = 300;
const SAMPLE_END: usize = 20;

/// Width each column needs for its widest cell on one line, padding included.
/// Merged cells are left out: they span several columns.
/// Kept until the document or the view of formulas changes: measuring the text
/// of a long table on every frame made it crawl (P15-S3).
fn natural_widths(ui: &Ui, t: &Table, session: &Session, spans: &[(usize, usize, usize)], size: f32) -> Arc<Vec<f32>> {
    let id = egui::Id::unique(("natural-widths", t.id, size.to_bits()));
    let now = (session.revision(), session.show_formulas, ui.ctx().pixels_per_point().to_bits());
    if let Some((then, widths)) = ui.data(|d| d.get_temp::<((u64, bool, u32), Arc<Vec<f32>>)>(id))
        && then == now
    {
        return widths;
    }
    let widths = Arc::new(measure_widths(ui, t, session, spans, size));
    ui.data_mut(|d| d.insert_temp(id, (now, widths.clone())));
    widths
}

fn measure_widths(ui: &Ui, t: &Table, session: &Session, spans: &[(usize, usize, usize)], size: f32) -> Vec<f32> {
    let font = FontId::proportional(size);
    let pad = size * 0.4;
    let painter = ui.painter();
    t.columns
        .iter()
        .enumerate()
        .map(|(c, col)| {
            let widest = t
                .rows
                .iter()
                .enumerate()
                // A long table: its first rows and its last ones, where the totals are.
                .filter(|(r, _)| *r < SAMPLE || *r + SAMPLE_END >= t.rows.len())
                .filter(|(r, _)| !spans.iter().any(|&(mr, a, b)| mr == *r && (a..=b).contains(&c)))
                .map(|(_, &row)| {
                    let text = session.cell_text(t, row, col.id, show::input_of(t, row, col.id));
                    painter.layout_no_wrap(text, font.clone(), INK).size().x
                })
                .fold(0.0_f32, f32::max);
            widest.max(size * 2.0) + 2.0 * pad
        })
        .collect()
}

/// A cell's shown text, alignment and colour (see `ledger_calc::show::cell_align`).
/// With Show formulas on, formulas show as typed, on the left.
const OK_INK: Color32 = Color32::from_rgb(20, 130, 60);
const ROLL_MARK: Color32 = Color32::from_rgb(60, 120, 220);

pub(crate) fn cell_look(
    t: &Table,
    session: &Session,
    r: usize,
    c: usize,
    input: &CellInput,
    merged: bool,
) -> (String, HAlign, Color32) {
    let (row, col) = (t.rows[r], t.columns[c].id);
    let calc = session.calc();
    let text = session.cell_text(t, row, col, input);
    let as_text = session.show_formulas && matches!(input, CellInput::Formula(_));
    let align = if as_text && !merged { HAlign::Left } else { show::cell_align(calc, t, r, c, input, merged) };
    let ink = match show::flag(calc, t, row, col) {
        _ if as_text => INK,
        show::Flag::Red => ERROR_INK,
        show::Flag::Green => OK_INK,
        show::Flag::None => calc.look(t.id, row, col).text.map_or(INK, |c| Color32::from_rgb(c.0, c.1, c.2)),
    };
    (text, align, ink)
}
