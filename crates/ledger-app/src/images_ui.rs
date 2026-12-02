//! Pictures in the app (P9-S3): Insert > Picture from a file or the
//! clipboard, and the Picture properties dialog (width, alignment, description).

use eframe::egui::{DragValue, Ui};
use ledger_model::{Alignment, BlockId, ImageSpec};

use crate::app::LedgerApp;
use crate::session::{Caret, Notice};

/// The clipboard's picture as PNG bytes, if it holds one.
pub fn clipboard_png() -> Option<Vec<u8>> {
    let mut cb = arboard::Clipboard::new().ok()?;
    let img = cb.get_image().ok()?;
    let (w, h) = (img.width as u32, img.height as u32);
    let mut px = img.bytes.into_owned();
    // tiny-skia wants premultiplied alpha.
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u16;
        for c in &mut p[..3] {
            *c = ((*c as u16 * a + 127) / 255) as u8;
        }
    }
    let pm = resvg::tiny_skia::Pixmap::from_vec(px, resvg::tiny_skia::IntSize::from_wh(w, h)?)?;
    pm.encode_png().ok()
}

impl LedgerApp {
    /// Insert `bytes` as a picture after the current block and select it.
    pub(crate) fn insert_picture(&mut self, bytes: Vec<u8>) {
        let after = self.editor.current.map(|c| c.block());
        match self.session.insert_image(after, bytes) {
            Ok(id) => self.editor.focus = Some(Caret::Block(id)),
            Err(e) => self.session.notice = Some(Notice::Error(e)),
        }
    }

    pub(crate) fn insert_picture_from_file(&mut self) {
        let Some(path) = self.picker.pick_image() else { return };
        match std::fs::read(&path) {
            Ok(bytes) => self.insert_picture(bytes),
            Err(e) => self.session.notice = Some(Notice::Error(format!("Could not read {}: {e}", path.display()))),
        }
    }

    pub(crate) fn insert_picture_from_clipboard(&mut self) {
        match clipboard_png() {
            Some(png) => self.insert_picture(png),
            None => self.session.notice = Some(Notice::Info("The clipboard holds no picture.".into())),
        }
    }
}

/// The Picture properties dialog's fields.
pub fn form(ui: &mut Ui, spec: &mut ImageSpec) {
    eframe::egui::Grid::new("picture_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let l = ui.label("Width");
        ui.add(DragValue::new(&mut spec.width_pct).range(5..=100).suffix(" % of the text width")).labelled_by(l.id);
        ui.end_row();
        ui.label("Alignment");
        ui.horizontal(|ui| {
            ui.radio_value(&mut spec.align, Alignment::Left, "Left");
            ui.radio_value(&mut spec.align, Alignment::Center, "Centre");
            ui.radio_value(&mut spec.align, Alignment::Right, "Right");
        });
        ui.end_row();
        let l = ui.label("Description (for screen readers)");
        ui.text_edit_singleline(&mut spec.alt).labelled_by(l.id);
        ui.end_row();
    });
}

/// The block whose picture the dialog edits, and the draft.
pub struct PictureDraft {
    pub block: BlockId,
    pub spec: ImageSpec,
}
