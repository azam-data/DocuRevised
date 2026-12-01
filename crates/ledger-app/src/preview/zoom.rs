//! Zoom of the page view (P8-S8): by hand, fit to the width of the pane, or
//! two pages side by side.

use eframe::egui::{Ui, Vec2};

use super::{GAP, Preview, SCREEN_PX_PER_PT};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ZoomMode {
    /// The zoom set with the buttons or the keyboard.
    #[default]
    Free,
    /// One page as wide as the pane.
    FitWidth,
    /// Two pages side by side, together as wide as the pane.
    TwoPages,
}

/// Where each page goes, from the top left, and the size of all of them.
/// With `two_up`, pages 1 and 2 share a row, then 3 and 4, and so on.
pub(super) fn arrange(sizes: &[Vec2], two_up: bool, gap: f32) -> (Vec<Vec2>, Vec2) {
    let per_row = if two_up { 2 } else { 1 };
    let mut offsets = Vec::with_capacity(sizes.len());
    let (mut y, mut width) = (0.0f32, 0.0f32);
    for row in sizes.chunks(per_row) {
        let mut x = 0.0;
        for s in row {
            offsets.push(Vec2::new(x, y));
            x += s.x + gap;
        }
        width = width.max(x - gap);
        y += row.iter().map(|s| s.y).fold(0.0, f32::max) + gap;
    }
    (offsets, Vec2::new(width.max(0.0), (y - gap).max(0.0)))
}

/// Room kept beside the pages for the scroll bar and a little margin.
const MARGIN: f32 = 28.0;

impl Preview {
    /// The zoom buttons: − and + (by hand), Fit width, 100%, Two pages.
    pub(super) fn zoom_controls(&mut self, ui: &mut Ui) {
        if ui.button("−").on_hover_text("Zoom out").clicked() {
            self.zoom_by(1.0 / 1.1);
        }
        ui.label(format!("{:.0}%", self.zoom * 100.0));
        if ui.button("+").on_hover_text("Zoom in").clicked() {
            self.zoom_by(1.1);
        }
        let mut pick = |ui: &mut Ui, label: &str, mode: ZoomMode| {
            if ui.selectable_label(self.zoom_mode == mode, label).clicked() {
                self.set_zoom_mode(mode);
            }
        };
        pick(ui, "Fit width", ZoomMode::FitWidth);
        pick(ui, "Two pages", ZoomMode::TwoPages);
        if ui.button("100%").clicked() {
            self.zoom_mode = ZoomMode::Free;
            self.zoom = 1.0;
        }
    }

    /// Zoom by a factor, by hand.
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom_mode = ZoomMode::Free;
        self.zoom = (self.zoom * factor).clamp(0.3, 3.0);
    }

    pub fn set_zoom_mode(&mut self, mode: ZoomMode) {
        self.zoom_mode = mode;
        if mode == ZoomMode::Free && self.zoom == 0.0 {
            self.zoom = 1.0;
        }
    }

    pub fn zoom_mode(&self) -> ZoomMode {
        self.zoom_mode
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// In a fitting mode, the zoom that makes the pages fill `avail` points of width.
    pub(super) fn fit_zoom(&mut self, avail: f32, widest_pt: f32) {
        let pages = match self.zoom_mode {
            ZoomMode::Free => return,
            ZoomMode::FitWidth => 1.0,
            ZoomMode::TwoPages => 2.0,
        };
        let room = (avail - MARGIN - GAP * (pages - 1.0)).max(50.0);
        self.zoom = (room / (pages * widest_pt * SCREEN_PX_PER_PT)).clamp(0.2, 3.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_go_one_below_the_other_or_two_to_a_row() {
        let sizes = vec![Vec2::new(100.0, 140.0); 3];
        let (o, total) = arrange(&sizes, false, 8.0);
        assert_eq!(o, [Vec2::new(0.0, 0.0), Vec2::new(0.0, 148.0), Vec2::new(0.0, 296.0)]);
        assert_eq!(total, Vec2::new(100.0, 436.0));
        let (o, total) = arrange(&sizes, true, 8.0);
        assert_eq!(o, [Vec2::new(0.0, 0.0), Vec2::new(108.0, 0.0), Vec2::new(0.0, 148.0)]);
        assert_eq!(total, Vec2::new(208.0, 288.0));
        assert_eq!(arrange(&[], true, 8.0).1, Vec2::ZERO);
    }
}
