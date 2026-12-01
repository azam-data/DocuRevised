//! Keyboard, clipboard and screen-reader text for the page view (P8-S4).
//! `preview.rs` draws the pages; this turns egui's input into selection edits
//! (`page_select`) and gives each paragraph on a visible page an accessible
//! text node, so screen readers and `egui_kittest` can find the page's text.

use eframe::egui::{self, Rect, Sense, Ui, Vec2};
use ledger_layout::{LineBox, Layout};
use ledger_model::{BlockId, DocPos, DocRange};

use crate::clipboard::{self, Clipboard};
use crate::page_edit::Key;
use crate::page_select;
use crate::session::Session;

/// One thing the user did on the page with the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Key { key: Key, shift: bool },
    Copy,
    Cut,
    Paste(String),
}

/// This frame's keyboard input for the page, in order.
pub fn read(ui: &Ui) -> Vec<Input> {
    ui.input(|i| {
        i.events
            .iter()
            .filter_map(|e| {
                let key = |k| Some(Input::Key { key: k, shift: false });
                match e {
                    egui::Event::Text(t) => key(Key::Insert(t.clone())),
                    egui::Event::Copy => Some(Input::Copy),
                    egui::Event::Cut => Some(Input::Cut),
                    egui::Event::Paste(s) => Some(Input::Paste(s.clone())),
                    egui::Event::Key { key: k, pressed: true, modifiers, .. } => {
                        let key = match k {
                            egui::Key::Enter => Key::Insert("\n".into()),
                            egui::Key::Backspace => Key::Backspace,
                            egui::Key::Delete => Key::Delete,
                            egui::Key::ArrowLeft => Key::Left,
                            egui::Key::ArrowRight => Key::Right,
                            egui::Key::ArrowUp => Key::Up,
                            egui::Key::ArrowDown => Key::Down,
                            _ => return None,
                        };
                        Some(Input::Key { key, shift: modifiers.shift })
                    }
                    _ => None,
                }
            })
            .collect()
    })
}

/// Apply this frame's input to the selection. `vertical` moves a line up or
/// down (from the layout); `keep_goal` is told whether the column to keep for
/// up and down survives this input. Returns the new selection, `None` when the
/// caret left the page.
pub fn apply(
    ui: &Ui,
    session: &mut Session,
    board: &mut Clipboard,
    mut sel: DocRange,
    inputs: Vec<Input>,
    vertical: &mut dyn FnMut(DocPos, bool) -> Option<DocPos>,
    keep_goal: &mut bool,
) -> Option<DocRange> {
    for input in inputs {
        *keep_goal = matches!(input, Input::Key { key: Key::Up | Key::Down, .. });
        sel = match input {
            Input::Key { key, shift } => page_select::press(session, sel, &key, shift, vertical)?,
            Input::Copy | Input::Cut => {
                if let Some((frag, copied)) = clipboard::copy(session, sel) {
                    ui.ctx().copy_text(copied.plain.clone());
                    board.remember(&copied, frag);
                    if input == Input::Cut {
                        session.delete_range(sel).map(DocRange::caret).unwrap_or(sel)
                    } else {
                        sel
                    }
                } else {
                    sel
                }
            }
            Input::Paste(text) => {
                let at = if sel.is_collapsed() { Some(sel.focus) } else { session.delete_range(sel) };
                match at.and_then(|at| clipboard::paste(session, board, at, &text)) {
                    Some(c) => DocRange::caret(c),
                    None => sel,
                }
            }
        };
    }
    Some(sel)
}

/// One accessible text node per paragraph or heading on a page: its text on
/// that page, at its place. `lines` are the page's text lines (points), `rect`
/// the page on screen, `scale` screen pixels per point.
pub fn text_nodes(ui: &Ui, session: &Session, lines: &[LineBox], page: usize, rect: Rect, scale: f32) {
    let mut i = 0;
    while i < lines.len() {
        let block = lines[i].block;
        let (mut from, mut to) = (lines[i].from, lines[i].to);
        let mut r = Rect::from_min_max(egui::pos2(lines[i].x0, lines[i].top), egui::pos2(lines[i].x1, lines[i].bottom));
        let mut j = i + 1;
        while j < lines.len() && lines[j].block == block {
            from = from.min(lines[j].from);
            to = to.max(lines[j].to);
            r = r.union(Rect::from_min_max(egui::pos2(lines[j].x0, lines[j].top), egui::pos2(lines[j].x1, lines[j].bottom)));
            j += 1;
        }
        let text = page_select::text_slice(session, BlockId(block), from, to);
        let screen = Rect::from_min_max(rect.min + r.min.to_vec2() * scale, rect.min + r.max.to_vec2() * scale);
        let id = egui::Id::unique(("ledger-page-text", page, block, from));
        let resp = ui.interact(screen, id, Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Paragraph, true, text.trim_end()));
        i = j;
    }
}

/// The selection's boxes on one page, on screen.
pub fn selection_rects(layout: &Layout, page: usize, s: DocPos, e: DocPos, rect: Rect, scale: f32) -> Vec<Rect> {
    layout
        .selection_boxes(page, (s.block.0, s.offset), (e.block.0, e.offset))
        .into_iter()
        .map(|b| Rect::from_min_max(rect.min + Vec2::new(b.x0, b.top) * scale, rect.min + Vec2::new(b.x1, b.bottom) * scale))
        .collect()
}
