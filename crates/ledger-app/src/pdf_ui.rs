//! File > PDF options… (P10-S2): export with PDF/A, PDF/UA-1 or a page range.

use eframe::egui;
use ledger_layout::PdfSettings;

use crate::app::{LedgerApp, file_stem_for};
use crate::dialogs::Dialog;
use crate::session::Notice;

impl LedgerApp {
    /// Draw the dialog; returns it while it stays open. "Export…" keeps the
    /// choices for the next time.
    pub(crate) fn pdf_dialog(&mut self, ctx: &egui::Context, mut d: PdfSettings) -> Option<Dialog> {
        let (mut export, mut close) = (false, false);
        let problem = match ledger_layout::parse_pages(&d.pages) {
            Err(e) => Some(e),
            Ok(Some(_)) if d.accessible => Some("PDF/UA needs every page.".to_string()),
            Ok(_) => None,
        };
        crate::modal::show(ctx, "pdf_options", "PDF options", |ui| {
            ui.checkbox(&mut d.archive, "Archive copy (PDF/A)");
            ui.checkbox(&mut d.accessible, "Accessible (PDF/UA-1)");
            ui.checkbox(&mut d.markdown, "Markdown text layer (copied text reads as Markdown)");
            if self.session.doc.review.as_ref().is_some_and(|r| !r.is_clean()) {
                ui.checkbox(&mut d.changes, "Show tracked changes");
            }
            let label = ui.label("Pages (empty for all), for example 1-3, 5");
            ui.add(egui::TextEdit::singleline(&mut d.pages).desired_width(220.0)).labelled_by(label.id);
            if let Some(p) = &problem {
                ui.colored_label(ui.visuals().error_fg_color, p);
            }
            ui.horizontal(|ui| {
                export = ui.add_enabled(problem.is_none(), egui::Button::new("Export…")).clicked();
                close = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
        });
        if export {
            self.pdf_options = d.clone();
            let suggested = format!("{}.pdf", file_stem_for(&self.session.doc.meta.title));
            let path = self.picker.pick_pdf(&suggested)?;
            self.session.notice = Some(match crate::export::export_pdf_with(&self.session, &path, &d) {
                Ok(_) => Notice::Info(format!("Exported {}", path.display())),
                Err(e) => Notice::Error(e),
            });
            return None;
        }
        (!close).then_some(Dialog::PdfOptions(d))
    }
}
