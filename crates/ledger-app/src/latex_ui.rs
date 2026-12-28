//! File > Export LaTeX (P13): a folder with `report.tex`, its fonts and pictures.

use crate::app::{LedgerApp, file_stem_for};
use crate::session::Notice;

impl LedgerApp {
    pub(crate) fn export_latex(&mut self) {
        // No spaces, so the folder name is easy to type at a command line.
        let suggested = format!("{}-latex", file_stem_for(&self.session.doc.meta.title).replace(' ', "-"));
        let Some(dir) = self.picker.pick_latex_save(&suggested) else { return };
        let latex = ledger_latex::export(&self.session.doc, self.session.calc());
        self.session.notice = Some(match ledger_latex::write(&latex, &dir) {
            Ok(_) => Notice::Info(format!("Exported {}", dir.join("report.tex").display())),
            Err(e) => Notice::Error(e),
        });
    }
}
