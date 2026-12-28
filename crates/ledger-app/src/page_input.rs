//! Keyboard, clipboard and screen-reader text for the page view (P8-S4).
//! `preview.rs` draws the pages; this turns egui's input into selection edits
//! (`page_select`) and gives each paragraph on a visible page an accessible
//! text node, so screen readers and `egui_kittest` can find the page's text.

use eframe::egui::{self, Rect, Sense, Ui, Vec2};
use ledger_layout::{LineBox, Layout};
use ledger_model::{BlockId, DocPos, DocRange};

use crate::clipboard::{self, Clipboard};
use crate::page_edit::Key;
use crate::page_format::Pending;
use crate::page_select::{self, Probe};
use crate::session::Session;

/// One thing the user did on the page with the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Key { key: Key, shift: bool },
    Copy,
    Cut,
    Paste(String),
    /// Ctrl+A.
    SelectAll,
    /// The text an input method is composing, not yet part of the document (P8-S5).
    Preedit(String),
    /// The input method's final text.
    Commit(String),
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
                    egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => Some(Input::Preedit(text.clone())),
                    egui::Event::Ime(egui::ImeEvent::Commit(text)) => Some(Input::Commit(text.clone())),
                    egui::Event::Key { key: egui::Key::A, pressed: true, modifiers, .. } if modifiers.command && !modifiers.alt => {
                        Some(Input::SelectAll)
                    }
                    egui::Event::Key { key: k, pressed: true, modifiers, .. } => {
                        // Ctrl (Cmd on a Mac) or Alt jump by word; Ctrl alone by document.
                        let word = modifiers.command || modifiers.alt;
                        let key = match k {
                            // Shift+Enter is a line break inside the paragraph (P9-S1).
                            egui::Key::Enter if modifiers.shift => return key(Key::Insert("\u{2028}".into())),
                            egui::Key::Enter => Key::Insert("\n".into()),
                            egui::Key::Tab => Key::ListLevel(!modifiers.shift),
                            // Ctrl+Shift+Space: a non-breaking space.
                            egui::Key::Space if modifiers.command && modifiers.shift => return key(Key::Insert("\u{a0}".into())),
                            egui::Key::Backspace if word => Key::WordBackspace,
                            egui::Key::Backspace => Key::Backspace,
                            egui::Key::Delete if word => Key::WordDelete,
                            egui::Key::Delete => Key::Delete,
                            egui::Key::ArrowLeft if word => Key::WordLeft,
                            egui::Key::ArrowLeft => Key::Left,
                            egui::Key::ArrowRight if word => Key::WordRight,
                            egui::Key::ArrowRight => Key::Right,
                            egui::Key::ArrowUp if modifiers.command => Key::ParaUp,
                            egui::Key::ArrowDown if modifiers.command => Key::ParaDown,
                            egui::Key::ArrowUp => Key::Up,
                            egui::Key::ArrowDown => Key::Down,
                            egui::Key::PageUp => Key::PageUp,
                            egui::Key::PageDown => Key::PageDown,
                            egui::Key::Home if modifiers.command => Key::DocStart,
                            egui::Key::Home => Key::LineStart,
                            egui::Key::End if modifiers.command => Key::DocEnd,
                            egui::Key::End => Key::LineEnd,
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
/// up and down survives this input. `pending` is a style chosen at the caret,
/// `preedit` the text an input method is composing. Returns the new selection,
/// `None` when the caret left the page.
#[allow(clippy::too_many_arguments)]
pub fn apply(
    ui: &Ui,
    session: &mut Session,
    board: &mut Clipboard,
    mut sel: DocRange,
    inputs: Vec<Input>,
    vertical: &mut dyn FnMut(DocPos, Probe) -> Option<DocPos>,
    keep_goal: &mut bool,
    pending: &mut Option<Pending>,
    preedit: &mut String,
) -> Option<DocRange> {
    for input in inputs {
        *keep_goal = matches!(input, Input::Key { key: Key::Up | Key::Down | Key::PageUp | Key::PageDown, .. });
        // A style chosen at a caret applies to the first text typed there.
        let input = match (input, *pending) {
            (Input::Key { key: Key::Insert(t), shift }, Some(p)) if sel.is_collapsed() && p.at == sel.focus && t != "\n" => {
                Input::Key { key: Key::InsertStyled(t, p.style), shift }
            }
            (other, _) => other,
        };
        if !matches!(input, Input::Key { key: Key::InsertStyled(..), .. } | Input::Commit(_) | Input::Preedit(_)) {
            *pending = None;
        }
        if !matches!(input, Input::Preedit(_)) {
            preedit.clear();
        }
        sel = match input {
            Input::Preedit(text) => {
                *preedit = text;
                sel
            }
            // Composed text goes in like typing.
            Input::Commit(text) if text.is_empty() || text == "\n" || text == "\r" => sel,
            Input::Commit(text) => {
                let key = match *pending {
                    Some(p) if sel.is_collapsed() && p.at == sel.focus => Key::InsertStyled(text, p.style),
                    _ => Key::Insert(text),
                };
                *pending = None;
                page_select::press(session, sel, &key, false, vertical)?
            }
            Input::Key { key, shift } => page_select::press(session, sel, &key, shift, vertical)?,
            Input::SelectAll => {
                session.end_typing();
                page_select::select_all(&session.doc).unwrap_or(sel)
            }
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
                match at.and_then(|at| clipboard::paste(session, board, at, &text, clipboard::system_html().as_deref())) {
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

/// Tell the system where the caret is, so an input method puts its candidate
/// window beside it; while composing, the caret box widens over the text.
pub fn report_ime(ui: &Ui, view: Rect, caret: Option<Rect>, preedit: &str) {
    let Some(caret) = caret else { return };
    let cursor_rect = if preedit.is_empty() { caret } else { preedit_rect(ui, preedit, caret) };
    ui.ctx().output_mut(|o| {
        o.ime = Some(egui::output::IMEOutput {
            purpose: egui::IMEPurpose::Normal,
            rect: view,
            cursor_rect,
            should_interrupt_composition: false,
        })
    });
}

fn preedit_font(caret: Rect) -> egui::FontId {
    egui::FontId::proportional((caret.height() * 0.8).max(8.0))
}

fn preedit_rect(ui: &Ui, text: &str, caret: Rect) -> Rect {
    let galley = ui.painter().layout_no_wrap(text.to_string(), preedit_font(caret), egui::Color32::BLACK);
    Rect::from_min_size(caret.min, Vec2::new(galley.size().x.max(1.0), caret.height()))
}

/// The text being composed, drawn at the caret with an underline.
pub fn paint_preedit(ui: &Ui, text: &str, caret: Rect) {
    if text.is_empty() {
        return;
    }
    let r = preedit_rect(ui, text, caret);
    let painter = ui.painter();
    painter.rect_filled(r, 0.0, egui::Color32::from_rgb(255, 250, 215));
    painter.text(r.left_center(), egui::Align2::LEFT_CENTER, text, preedit_font(caret), egui::Color32::BLACK);
    painter.line_segment([r.left_bottom(), r.right_bottom()], egui::Stroke::new(1.5, egui::Color32::BLACK));
}
