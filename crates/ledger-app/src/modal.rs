//! A modal dialog with a title bar that can be dragged to move it, and a
//! minimum width so that labels and choices do not wrap.

use eframe::egui::{self, Align2, CursorIcon, Id, Rect, Sense, Ui, Vec2};

/// Dialogs are at least this wide.
pub(crate) const MIN_WIDTH: f32 = 380.0;

/// Show a modal dialog titled `title`. Dragging the title moves it; the place
/// is kept while the app runs.
pub(crate) fn show<R>(ctx: &egui::Context, name: &str, title: &str, content: impl FnOnce(&mut Ui) -> R) -> R {
    let id = Id::unique(("ledger-dialog", name));
    let key = id.with("offset");
    let offset: Vec2 = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    let area = egui::Modal::default_area(id).anchor(Align2::CENTER_CENTER, offset);
    egui::Modal::new(id)
        .area(area)
        .show(ctx, |ui| {
            ui.set_min_width(MIN_WIDTH);
            let head = ui.heading(title);
            let inner = content(ui);
            let bar = Rect::from_min_max(ui.min_rect().left_top(), egui::pos2(ui.min_rect().right(), head.rect.bottom()));
            let drag = ui.interact(bar, id.with("title"), Sense::drag()).on_hover_cursor(CursorIcon::Grab);
            if drag.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                // Keep at least part of the dialog on screen.
                let half = (ctx.content_rect().size() / 2.0 - Vec2::splat(60.0)).max(Vec2::ZERO);
                let moved = (offset + drag.drag_delta()).clamp(-half, half);
                ctx.data_mut(|d| d.insert_temp(key, moved));
            }
            inner
        })
        .inner
}
