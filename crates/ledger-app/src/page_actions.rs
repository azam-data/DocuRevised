//! Menu and shortcut commands that act on the page selection (P8-S5): bold,
//! italic, underline, alignment and Insert > Field. They go to the page while
//! the page was the last thing clicked; otherwise to the block column.

use ledger_model::StyleProp;

use crate::app::{ALIGNMENTS, Action, LedgerApp};
use crate::page_format::Format;

impl LedgerApp {
    /// True if `action` was a formatting command and the page took it.
    pub(crate) fn page_action(&mut self, action: Action) -> bool {
        if !self.preview.page_active(&self.editor) {
            return false;
        }
        let format = match action {
            Action::Bold => Format::Style(StyleProp::Bold),
            Action::Italic => Format::Style(StyleProp::Italic),
            Action::Underline => Format::Style(StyleProp::Underline),
            Action::InsertField => match self.editor.grid.as_ref() {
                Some(g) => Format::Field(g.cursor_cell()),
                None => return false,
            },
            a => match ALIGNMENTS.iter().find(|(_, x, _)| *x == a) {
                Some((_, _, al)) => Format::Align(*al),
                None => return false,
            },
        };
        self.preview.format(&mut self.session, format);
        true
    }

    /// Whether formatting commands can run: the block column's caret is in text, or the page has a selection.
    pub(crate) fn can_format(&self) -> bool {
        self.preview.page_active(&self.editor)
    }
}
