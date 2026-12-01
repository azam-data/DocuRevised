//! The toolbar under the menu: block type, bold, italic, underline,
//! alignment, and block commands.

use eframe::egui::{Button, ComboBox, RichText, Ui};

use crate::app::{ALIGNMENTS, Action, BLOCK_TYPES, LedgerApp};
use crate::rich::StyleProp;
use crate::session::Caret;

impl LedgerApp {
    /// Block type, bold, italic, underline, alignment, and block commands.
    pub(crate) fn toolbar(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let writable = !self.session.is_read_only();
        let page = self.preview.page_caret(&self.editor);
        let current = page.map(|p| p.0).or(self.editor.current).filter(|_| writable);
        let typing_style = if page.is_some() { page.and_then(|p| p.1) } else { self.editor.typing_style };
        let text = current.and_then(|c| match c {
            Caret::Text { block, start, end } => Some((block, start, end, self.session.text_block(block)?)),
            Caret::Block(_) => None,
        });
        let has = |prop: StyleProp| match &text {
            Some((block, start, end, tb)) if start == end => {
                let style = match typing_style {
                    Some((b, pos, style)) if b == *block && pos == *start => style,
                    _ => tb.text.style_for_insert_at(*start),
                };
                prop.get(&style)
            }
            Some((_, start, end, tb)) => tb.text.all_have(*start, *end, prop),
            None => false,
        };
        let (bold, italic, underline) = (has(StyleProp::Bold), has(StyleProp::Italic), has(StyleProp::Underline));
        let ctx = ui.ctx().clone();
        let tip = |name: &str, action| format!("{name} ({})", Self::shortcut_text(&ctx, action));
        ui.horizontal(|ui| {
            ui.add_enabled_ui(text.is_some(), |ui| {
                let kind = text.as_ref().map(|t| t.3.kind);
                let selected =
                    BLOCK_TYPES.iter().find(|(_, _, k)| Some(*k) == kind).map(|t| t.0).unwrap_or("Paragraph");
                let style_label = ui.label("Style");
                ComboBox::from_id_salt("block_type")
                    .width(110.0)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for (label, action, k) in BLOCK_TYPES {
                            if ui.selectable_label(kind == Some(k), label).clicked() {
                                actions.push(action);
                            }
                        }
                    })
                    .response
                    .labelled_by(style_label.id);
                ui.separator();
                for (label, on, action, name) in [
                    (RichText::new("B").strong(), bold, Action::Bold, "Bold"),
                    (RichText::new("I").italics(), italic, Action::Italic, "Italic"),
                    (RichText::new("U").underline(), underline, Action::Underline, "Underline"),
                ] {
                    if ui.add(Button::selectable(on, label)).on_hover_text(tip(name, action)).clicked() {
                        actions.push(action);
                    }
                }
                ui.separator();
                let align = text.as_ref().map(|t| t.3.align);
                for ((label, action, a), short) in ALIGNMENTS.into_iter().zip(["Left", "Center", "Right", "Justify"]) {
                    if ui.add(Button::selectable(align == Some(a), short)).on_hover_text(tip(label, action)).clicked() {
                        actions.push(action);
                    }
                }
            });
            ui.separator();
            ui.add_enabled_ui(current.is_some(), |ui| {
                if ui.button("Page break").on_hover_text(tip("Insert page break", Action::PageBreak)).clicked() {
                    actions.push(Action::PageBreak);
                }
                if ui.button("Move up").on_hover_text(tip("Move block up", Action::MoveBlockUp)).clicked() {
                    actions.push(Action::MoveBlockUp);
                }
                if ui.button("Move down").on_hover_text(tip("Move block down", Action::MoveBlockDown)).clicked() {
                    actions.push(Action::MoveBlockDown);
                }
                if ui.button("Delete block").clicked() {
                    actions.push(Action::DeleteBlock);
                }
            });
        });
    }
}
