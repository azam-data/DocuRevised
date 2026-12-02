//! Direct formatting on the session (P9-S10): each change is one undo step.

use ledger_model::direct::{self, Case};
use ledger_model::{DocRange, ParaFormat, TextStyle};

use super::Session;

impl Session {
    /// Change the look of every letter in `r`.
    pub fn restyle(&mut self, r: DocRange, f: &dyn Fn(&mut TextStyle)) -> bool {
        self.end_typing();
        direct::restyle_range(&self.doc, r, f).is_some_and(|c| self.apply(c).is_ok())
    }

    pub fn change_case(&mut self, r: DocRange, case: Case) -> bool {
        self.end_typing();
        direct::case_range(&self.doc, r, case).is_some_and(|c| self.apply(c).is_ok())
    }

    /// Back to the styles: letters and paragraphs lose their direct formatting.
    pub fn clear_format(&mut self, r: DocRange) -> bool {
        self.end_typing();
        direct::clear_range(&self.doc, r).is_some_and(|c| self.apply(c).is_ok())
    }

    /// Change the format of every paragraph `r` touches.
    pub fn para_format(&mut self, r: DocRange, f: &dyn Fn(&mut ParaFormat)) -> bool {
        self.end_typing();
        direct::para_format_range(&self.doc, r, f).is_some_and(|c| self.apply(c).is_ok())
    }
}
