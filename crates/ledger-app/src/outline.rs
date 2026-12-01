//! The Outline panel (P8-S8): the document's headings, indented by level.
//! Click one to go there; drag one onto another to move its whole section.

use eframe::egui::{self, Color32, Sense, Ui};
use ledger_model::{BlockId, BlockKind};

use crate::page_select::text_slice;
use crate::preview::Preview;
use crate::session::Session;

/// Payload while a heading is dragged.
#[derive(Clone, Copy)]
struct Dragged(BlockId);

pub(crate) fn show(ui: &mut Ui, session: &mut Session, preview: &mut Preview) {
    ui.heading("Outline");
    let headings: Vec<(BlockId, u8)> = session
        .doc
        .blocks
        .iter()
        .filter_map(|b| match b.kind {
            BlockKind::Heading { level, .. } => Some((b.id, level)),
            _ => None,
        })
        .collect();
    if headings.is_empty() {
        ui.weak("Headings you add appear here.");
        return;
    }
    // The heading whose section holds the caret.
    let here = preview.selection().and_then(|s| session.doc.block_index(s.focus.block));
    let current = headings.iter().rev().find(|(id, _)| here.is_some_and(|h| session.doc.block_index(*id).is_some_and(|i| i <= h))).map(|(id, _)| *id);
    let mut jump = None;
    let mut moved = None;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for (id, level) in &headings {
            let len = session.text_block(*id).map_or(0, |t| t.text.len());
            let mut label = text_slice(session, *id, 0, len);
            if label.trim().is_empty() {
                label = "(untitled)".into();
            }
            ui.horizontal(|ui| {
                ui.add_space(f32::from(level.saturating_sub(1)) * 14.0);
                let r = ui.add(egui::Button::selectable(current == Some(*id), label).sense(Sense::click_and_drag()));
                if r.clicked() {
                    jump = Some(*id);
                }
                if r.drag_started() {
                    r.dnd_set_drag_payload(Dragged(*id));
                }
                if let Some(d) = r.dnd_hover_payload::<Dragged>()
                    && d.0 != *id
                {
                    ui.painter().rect_stroke(r.rect, 2.0, egui::Stroke::new(1.5, Color32::from_rgb(40, 90, 200)), egui::StrokeKind::Outside);
                }
                if let Some(d) = r.dnd_release_payload::<Dragged>() {
                    moved = Some((d.0, *id));
                }
            });
        }
    });
    if let Some(id) = jump {
        preview.go_to(id);
    }
    if let Some((from, onto)) = moved {
        session.end_typing();
        session.move_section(from, onto);
    }
}
