//! The preview pane (P4-S2): the document as Typst lays it out, page by page.
//! A worker thread compiles the generated source after the document has been
//! quiet for 300 ms; only the newest source is compiled. Clicking a page jumps
//! the editor to the block under the click. Pixels and positions come from
//! `ledger_layout::Compiler`; this file only schedules and draws.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ColorImage, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use ledger_layout::{BlockPos, Compiler, Rendered};
use ledger_model::BlockId;

use crate::doc_view::EditorState;
use crate::session::{Caret, Session};

const DEBOUNCE: Duration = Duration::from_millis(300);
/// Render resolution; the zoom only scales how the pixels are drawn.
const PX_PER_PT: f32 = 2.0;
/// Display size of one point at zoom 1.
const SCREEN_PX_PER_PT: f32 = 96.0 / 72.0;

struct Done {
    hash: u64,
    result: Result<Rendered, Vec<String>>,
    took: Duration,
}

pub struct Preview {
    pub open: bool,
    zoom: f32,
    tx: Option<Sender<(u64, String)>>,
    rx: Option<Receiver<Done>>,
    /// Hash of the newest source seen and when it first appeared.
    seen: Option<(u64, String, Instant)>,
    /// Hash of the source last sent to the worker.
    sent: Option<u64>,
    /// Hash of the source the shown pages were made from.
    shown: Option<u64>,
    pages: Vec<TextureHandle>,
    blocks: Vec<BlockPos>,
    page_pt: Vec<(f32, f32)>,
    error: Option<String>,
    busy: bool,
    took: Option<Duration>,
    /// The block the last click on a page went to.
    pub last_jump: Option<BlockId>,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            open: false,
            zoom: 1.0,
            tx: None,
            rx: None,
            seen: None,
            sent: None,
            shown: None,
            pages: Vec::new(),
            blocks: Vec::new(),
            page_pt: Vec::new(),
            error: None,
            busy: false,
            took: None,
            last_jump: None,
        }
    }
}

fn hash_of(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// The block that starts last at or before `y` on `page`, else the last block
/// of an earlier page.
pub fn block_at(blocks: &[BlockPos], page: usize, y_pt: f32) -> Option<u64> {
    blocks
        .iter()
        .rfind(|b| b.page < page || (b.page == page && b.y_pt <= y_pt + 0.5))
        .map(|b| b.block)
}

impl Preview {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// True once the pages on show match the document.
    pub fn is_current(&self) -> bool {
        self.shown.is_some() && self.shown == self.seen.as_ref().map(|s| s.0)
    }

    fn start_worker(&mut self, ctx: &egui::Context) {
        let (tx, jobs) = mpsc::channel::<(u64, String)>();
        let (done_tx, rx) = mpsc::channel::<Done>();
        let ctx = ctx.clone();
        // Typst recurses deeply; the default 2 MB thread stack is tight for big documents.
        let spawned = std::thread::Builder::new().name("preview".into()).stack_size(16 << 20).spawn(move || {
            let compiler = Compiler::new();
            while let Ok(mut job) = jobs.recv() {
                while let Ok(newer) = jobs.try_recv() {
                    job = newer;
                }
                let t = Instant::now();
                let result = compiler.render(&job.1, PX_PER_PT);
                if done_tx.send(Done { hash: job.0, result, took: t.elapsed() }).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        if let Err(e) = spawned {
            self.error = Some(format!("Could not start the preview: {e}"));
        }
        self.tx = Some(tx);
        self.rx = Some(rx);
    }

    /// Schedule compiles and collect finished ones. Call every frame.
    pub fn update(&mut self, ctx: &egui::Context, session: &Session) {
        if !self.open {
            return;
        }
        if self.tx.is_none() {
            self.start_worker(ctx);
        }
        let source = ledger_layout::typst_source(&session.doc, session.calc());
        let hash = hash_of(&source);
        let now = Instant::now();
        match &self.seen {
            Some((h, _, _)) if *h == hash => {}
            _ => self.seen = Some((hash, source, now)),
        }
        if let Some((h, src, since)) = &self.seen
            && self.sent != Some(*h)
        {
            // The very first compile goes at once; later ones wait for quiet.
            let wait = if self.sent.is_none() { Duration::ZERO } else { DEBOUNCE };
            let waited = since.elapsed();
            if waited >= wait {
                if let Some(tx) = &self.tx {
                    let _ = tx.send((*h, src.clone()));
                }
                self.sent = Some(*h);
                self.busy = true;
            } else {
                ctx.request_repaint_after(wait - waited);
            }
        }
        let mut finished = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(d) = rx.try_recv() {
                finished.push(d);
            }
        }
        for d in finished {
            self.take(ctx, d);
        }
    }

    fn take(&mut self, ctx: &egui::Context, d: Done) {
        self.busy = self.sent != Some(d.hash);
        self.took = Some(d.took);
        match d.result {
            Ok(r) => {
                self.pages = r
                    .pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let img = ColorImage::from_rgba_premultiplied([p.width_px, p.height_px], &p.rgba);
                        ctx.load_texture(format!("preview-page-{i}"), img, TextureOptions::LINEAR)
                    })
                    .collect();
                self.page_pt = r.pages.iter().map(|p| (p.width_px as f32 / p.px_per_pt, p.height_px as f32 / p.px_per_pt)).collect();
                self.blocks = r.blocks;
                self.error = None;
                self.shown = Some(d.hash);
            }
            // Keep the last good pages on screen and say what failed.
            Err(errs) => self.error = Some(errs.join("; ")),
        }
    }

    /// The pane. Clicking a page selects the block under the click.
    pub fn show(&mut self, ui: &mut Ui, session: &Session, ed: &mut EditorState) {
        ui.horizontal(|ui| {
            if ui.button("−").on_hover_text("Zoom out").clicked() {
                self.zoom = (self.zoom / 1.1).max(0.3);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.0));
            if ui.button("+").on_hover_text("Zoom in").clicked() {
                self.zoom = (self.zoom * 1.1).min(3.0);
            }
            ui.separator();
            let n = self.pages.len();
            ui.label(format!("{n} page{}", if n == 1 { "" } else { "s" }));
            if self.busy {
                ui.spinner();
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(Color32::from_rgb(190, 40, 40), format!("Cannot lay out the document: {e}"));
        }
        let mut jump = None;
        egui::Frame::new().fill(crate::doc_view::CANVAS).show(ui, |ui| egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            for (i, tex) in self.pages.iter().enumerate() {
                let (w_pt, h_pt) = self.page_pt[i];
                let size = Vec2::new(w_pt, h_pt) * SCREEN_PX_PER_PT * self.zoom;
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Outside);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Preview page {}", i + 1)));
                if resp.clicked()
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    let y_pt = (p.y - rect.min.y) / (SCREEN_PX_PER_PT * self.zoom);
                    jump = block_at(&self.blocks, i, y_pt);
                }
                ui.add_space(8.0);
            }
        }));
        if let Some(b) = jump {
            self.last_jump = Some(BlockId(b));
            go_to_block(session, ed, BlockId(b));
        }
    }
}

/// Put the caret in (or select) the block and ask the editor to scroll to it.
pub fn go_to_block(session: &Session, ed: &mut EditorState, id: BlockId) {
    let Some(i) = session.doc.block_index(id) else { return };
    let caret = if crate::session::TextBlock::of(&session.doc.blocks[i].kind).is_some() {
        Caret::at(id, 0)
    } else {
        Caret::Block(id)
    };
    ed.focus = Some(caret);
    ed.scroll_to = Some(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(block: u64, page: usize, y: f32) -> BlockPos {
        BlockPos { block, page, y_pt: y }
    }

    #[test]
    fn click_finds_the_block_that_started_above() {
        let b = [p(1, 0, 50.0), p(2, 0, 200.0), p(3, 1, 50.0)];
        assert_eq!(block_at(&b, 0, 100.0), Some(1));
        assert_eq!(block_at(&b, 0, 250.0), Some(2));
        assert_eq!(block_at(&b, 1, 10.0), Some(2));
        assert_eq!(block_at(&b, 1, 300.0), Some(3));
        assert_eq!(block_at(&b, 0, 10.0), None);
    }
}
