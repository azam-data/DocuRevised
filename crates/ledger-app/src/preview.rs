//! The page view (P4-S2; page editing foundation P8-S2): the document as Typst
//! lays it out, page by page, with a caret you can type at.
//!
//! After every change the session's source cache rebuilds only the blocks that
//! changed and the workers (`page_worker`) lay out first the pages around the
//! edit, then the whole document. Only pages on screen (and one either side)
//! are turned into pixels, and only when their look changed; at most
//! `KEEP_PAGES` page textures are held. Clicking text puts the caret there
//! (block and character offset, through the layout's source map); clicking a
//! table or chart selects it in the block column.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Color32, ColorImage, Rect, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use ledger_layout::{Hit, Layout, LineBox, SourceCache};
use ledger_model::{BlockId, DocPos, DocRange};

use crate::clipboard::Clipboard;
use crate::doc_view::EditorState;
use crate::page_edit::PageCaret;
use crate::page_format::Pending;
use crate::page_input;
use crate::page_worker::{Done, RenderJob, Workers};
use crate::session::{Caret, Session};

/// Render resolution; the zoom only scales how the pixels are drawn.
pub const PX_PER_PT: f32 = 2.0;
/// Display size of one point at zoom 1.
const SCREEN_PX_PER_PT: f32 = 96.0 / 72.0;
/// Page textures kept (about 8 MB each).
const KEEP_PAGES: usize = 12;
const GAP: f32 = 8.0;
const SELECTION: Color32 = Color32::from_rgba_premultiplied(40, 90, 200, 70);

struct Texture {
    handle: TextureHandle,
    used: u64,
}

#[derive(Default)]
pub struct Preview {
    pub open: bool,
    zoom: f32,
    workers: Option<Workers>,
    cache: SourceCache,
    /// Session revision of the newest source sent, and of the full layout shown.
    sent: Option<u64>,
    shown: Option<u64>,
    source: Option<Arc<ledger_layout::DocSource>>,
    full: Option<Arc<Layout>>,
    window: Option<Win>,
    textures: HashMap<u128, Texture>,
    /// The look each page had when last drawn, so it stays on screen until the new pixels arrive.
    drawn: Vec<Option<u128>>,
    asked: Vec<u128>,
    frame: u64,
    error: Option<String>,
    took: Option<Duration>,
    /// The caret or selection on the page (P8-S4).
    sel: Option<DocRange>,
    /// The column Up and Down keep to, in points, while they are pressed in a row.
    goal_x: Option<f32>,
    /// Ledger's own copy, beside the system clipboard.
    board: Clipboard,
    /// Text lines of pages recently drawn, by layout and page.
    lines: HashMap<(usize, usize), Arc<Vec<LineBox>>>,
    /// The block the last click on a page went to.
    pub last_jump: Option<BlockId>,
    /// A style chosen at the caret, for the next text typed there (P8-S5).
    pending: Option<Pending>,
    /// Text an input method is composing at the caret, not yet in the document.
    preedit: String,
    /// The block column's caret when the page was last clicked: the page is the
    /// place formatting commands go to while that caret has not moved.
    active: Option<Option<Caret>>,
}

/// A style waiting at a caret: block, offset, style (the shape of `EditorState::typing_style`).
pub type Waiting = (BlockId, usize, ledger_model::TextStyle);

/// A window layout (the pages around the last edit) newer than the full layout.
#[derive(Clone)]
struct Win {
    rev: u64,
    layout: Arc<Layout>,
    /// Pages of `layout` that are final.
    keep: std::ops::Range<usize>,
}

impl Win {
    fn holds(&self, d: usize) -> bool {
        d >= self.layout.first_page && self.keep.contains(&(d - self.layout.first_page))
    }
}

/// Which layout holds document page `d`, and its index there.
fn page_of<'a>(full: &'a Arc<Layout>, window: Option<&'a Win>, d: usize) -> (&'a Arc<Layout>, usize) {
    match window {
        Some(w) if w.holds(d) => (&w.layout, d - w.layout.first_page),
        _ => (full, d),
    }
}

impl Preview {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn page_count(&self) -> usize {
        self.full.as_ref().map_or(0, |l| l.page_count())
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// True once the full layout on show matches the document.
    pub fn is_current(&self) -> bool {
        self.shown.is_some() && self.shown == self.sent
    }

    /// The caret on the page (the selection's moving end), if the page has one.
    pub fn caret(&self) -> Option<PageCaret> {
        self.sel.map(|r| PageCaret { block: r.focus.block, offset: r.focus.offset })
    }

    /// The selection on the page; anchor and focus are equal for a plain caret.
    pub fn selection(&self) -> Option<DocRange> {
        self.sel
    }

    /// Put the caret or a selection on the page (tests, and the editor column later).
    /// The text an input method is composing at the caret, if any.
    pub fn composing(&self) -> &str {
        &self.preedit
    }

    /// Whether menu and shortcut commands act on the page selection.
    pub fn page_active(&self, ed: &EditorState) -> bool {
        self.sel.is_some() && self.active == Some(ed.current)
    }

    /// The page selection as a caret in one text block (a selection across
    /// blocks counts as its focus), and the style waiting at it: what the
    /// toolbar shows while the page is active.
    pub fn page_caret(&self, ed: &EditorState) -> Option<(Caret, Option<Waiting>)> {
        if !self.page_active(ed) {
            return None;
        }
        let sel = self.sel?;
        let waiting = self.pending.map(|p| (p.at.block, p.at.offset, p.style));
        let caret = if sel.anchor.block == sel.focus.block {
            let (start, end) = (sel.anchor.offset.min(sel.focus.offset), sel.anchor.offset.max(sel.focus.offset));
            Caret::Text { block: sel.focus.block, start, end }
        } else {
            Caret::at(sel.focus.block, sel.focus.offset)
        };
        Some((caret, waiting))
    }

    /// Bold, italic, underline, alignment or a field on the page selection.
    pub fn format(&mut self, session: &mut Session, f: crate::page_format::Format) -> bool {
        let Some(sel) = self.sel else { return false };
        let sel = DocRange::new(
            ledger_model::clamp(&session.doc, sel.anchor).unwrap_or(sel.anchor),
            ledger_model::clamp(&session.doc, sel.focus).unwrap_or(sel.focus),
        );
        self.goal_x = None;
        crate::page_format::run(session, sel, f, &mut self.pending, &mut self.sel)
    }

    pub fn set_selection(&mut self, sel: Option<DocRange>) {
        self.sel = sel;
        self.goal_x = None;
    }

    /// Send new sources and collect finished work. Call every frame.
    pub fn update(&mut self, ctx: &egui::Context, session: &Session) {
        if !self.open {
            return;
        }
        if self.zoom == 0.0 {
            self.zoom = 1.0;
        }
        if self.workers.is_none() {
            let c = ctx.clone();
            match Workers::start(move || c.request_repaint()) {
                Ok(w) => self.workers = Some(w),
                Err(e) => {
                    self.error = Some(format!("Could not start the page view: {e}"));
                    return;
                }
            }
        }
        let rev = session.revision();
        if self.sent != Some(rev) {
            let src = Arc::new(self.cache.build(&session.doc, session.calc()));
            if let Some(w) = &self.workers {
                w.edit(rev, src.clone(), self.full.is_none());
            }
            self.source = Some(src);
            self.sent = Some(rev);
        }
        let mut done = Vec::new();
        if let Some(w) = &self.workers {
            while let Ok(d) = w.rx.try_recv() {
                done.push(d);
            }
        }
        for d in done {
            self.take(ctx, d);
        }
    }

    fn take(&mut self, ctx: &egui::Context, d: Done) {
        match d {
            Done::Full { rev, result, took } => {
                self.took = Some(took);
                match result {
                    Ok(l) => {
                        self.full = Some(l);
                        self.shown = Some(rev);
                        self.error = None;
                        if self.window.as_ref().is_some_and(|w| w.rev <= rev) {
                            self.window = None;
                        }
                    }
                    // Keep the last good pages on screen and say what failed.
                    Err(errs) => {
                        self.shown = Some(rev);
                        self.error = Some(errs.join("; "));
                    }
                }
            }
            Done::Window { rev, window } => {
                if self.shown.is_none_or(|s| rev > s) && self.window.as_ref().is_none_or(|w| rev > w.rev) {
                    self.window = Some(Win { rev, layout: Arc::new(window.layout.clone()), keep: window.keep.clone() });
                }
            }
            Done::Page { hash, image } => {
                self.asked.retain(|h| *h != hash);
                let img = ColorImage::from_rgba_premultiplied([image.width_px, image.height_px], &image.rgba);
                let handle = ctx.load_texture(format!("page-{hash:x}"), img, TextureOptions::LINEAR);
                self.textures.insert(hash, Texture { handle, used: self.frame });
            }
        }
    }

    /// Drop the least recently drawn textures beyond `KEEP_PAGES`.
    fn trim(&mut self) {
        while self.textures.len() > KEEP_PAGES {
            let Some(old) = self.textures.iter().min_by_key(|(_, t)| t.used).map(|(h, _)| *h) else { break };
            self.textures.remove(&old);
        }
    }

    /// The pane. Clicking text puts the caret there, dragging or Shift+click
    /// selects; keys typed while the page has focus edit the document.
    pub fn show(&mut self, ui: &mut Ui, session: &mut Session, ed: &mut EditorState) {
        self.frame += 1;
        ui.horizontal(|ui| {
            if ui.button("−").on_hover_text("Zoom out").clicked() {
                self.zoom = (self.zoom / 1.1).max(0.3);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.0));
            if ui.button("+").on_hover_text("Zoom in").clicked() {
                self.zoom = (self.zoom * 1.1).min(3.0);
            }
            ui.separator();
            let n = self.page_count();
            ui.label(format!("{n} page{}", if n == 1 { "" } else { "s" }));
            if !self.is_current() {
                ui.spinner();
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(Color32::from_rgb(190, 40, 40), format!("Cannot lay out the document: {e}"));
        }
        let Some(full) = self.full.clone() else { return };
        let window = self.window.clone();
        let scale = SCREEN_PX_PER_PT * self.zoom;
        let sizes: Vec<Vec2> = (0..full.page_count()).map(|i| {
            let (w, h) = full.page_size(i);
            Vec2::new(w, h) * scale
        }).collect();
        self.drawn.resize(sizes.len(), None);
        let mut rects: Vec<Rect> = Vec::with_capacity(sizes.len());
        let mut wanted: Vec<RenderJob> = Vec::new();
        let sel = self.sel.and_then(|r| r.ordered(&session.doc)).filter(|(s, e)| s != e);
        let caret = self.sel.filter(|r| r.is_collapsed()).and_then(|r| caret_box(&full, window.as_ref(), r.focus));
        let mut caret_rect = None;
        let mut view = None;
        if self.lines.len() > 64 {
            self.lines.clear();
        }
        egui::Frame::new().fill(crate::doc_view::CANVAS).show(ui, |ui| {
            egui::ScrollArea::both().auto_shrink(false).show_viewport(ui, |ui, viewport| {
                let mut y = 0.0;
                for (d, size) in sizes.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(*size, Sense::hover());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Preview page {}", d + 1)));
                    rects.push(rect);
                    // Pixels only for pages on screen and their neighbours.
                    let near = y + size.y + size.y >= viewport.top() && y - size.y <= viewport.bottom();
                    y += size.y + GAP;
                    let (layout, i) = page_of(&full, window.as_ref(), d);
                    let hash = layout.page_hash(i);
                    if near && !self.textures.contains_key(&hash) {
                        wanted.push(RenderJob { layout: layout.clone(), page: i, hash });
                    }
                    let tex = self.textures.get_mut(&hash).map(|t| {
                        t.used = self.frame;
                        self.drawn[d] = Some(hash);
                        t.handle.id()
                    });
                    let tex = tex.or_else(|| self.drawn[d].and_then(|h| self.textures.get(&h)).map(|t| t.handle.id()));
                    if ui.is_rect_visible(rect) {
                        let painter = ui.painter();
                        match tex {
                            Some(id) => {
                                painter.image(id, rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            None => {
                                painter.rect_filled(rect, 0.0, Color32::WHITE);
                            }
                        }
                        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Outside);
                        if let Some((s, e)) = sel {
                            for r in page_input::selection_rects(layout, i, s, e, rect, scale) {
                                painter.rect_filled(r, 0.0, SELECTION);
                            }
                        }
                        let key = (Arc::as_ptr(layout) as usize, i);
                        let lines = self.lines.entry(key).or_insert_with(|| Arc::new(layout.text_lines(i))).clone();
                        page_input::text_nodes(ui, session, &lines, d, rect, scale);
                    }
                    if let Some(b) = caret
                        && b.0 == d
                    {
                        caret_rect = Some(Rect::from_min_max(
                            rect.min + Vec2::new(b.1, b.2) * scale,
                            rect.min + Vec2::new(b.1 + 1.0 / scale, b.3) * scale,
                        ));
                    }
                    ui.add_space(GAP);
                }
                // One widget over all pages takes clicks, drags and the keyboard,
                // so focus stays put when pages come and go.
                if let (Some(first), Some(last)) = (rects.first(), rects.last()) {
                    view = Some(ui.interact(first.union(*last), egui::Id::unique("ledger-page-view"), Sense::click_and_drag()));
                }
                if let Some(r) = caret_rect {
                    ui.painter().rect_filled(r.expand2(Vec2::new(0.6, 0.0)), 0.0, Color32::BLACK);
                    page_input::paint_preedit(ui, &self.preedit, r);
                }
            });
        });
        // Newest wish first: pages the user can see beat the ones queued earlier.
        wanted.retain(|j| !self.asked.contains(&j.hash));
        if !wanted.is_empty()
            && let Some(w) = &self.workers
        {
            self.asked.extend(wanted.iter().map(|j| j.hash));
            w.render(wanted);
        }
        self.trim();
        let Some(resp) = view else { return };
        if resp.has_focus() {
            page_input::report_ime(ui, resp.rect, caret_rect, &self.preedit);
        } else {
            self.preedit.clear();
        }
        let shift = ui.input(|i| i.modifiers.shift);
        let at = |pos: egui::Pos2| -> Option<Hit> {
            let (d, rect) = nearest_page(&rects, pos)?;
            let (layout, i) = page_of(&full, window.as_ref(), d);
            let p = (pos.clamp(rect.min, rect.max) - rect.min) / scale;
            layout.hit(i, p.x, p.y)
        };
        if resp.drag_started() || resp.clicked() {
            self.preedit.clear();
            self.pending = None;
        }
        if resp.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin());
            if let Some(hit) = origin.and_then(at) {
                resp.request_focus();
                session.end_typing();
                let p = self.pos_of(session, hit);
                self.sel = Some(match (shift, self.sel) {
                    (true, Some(s)) => DocRange::new(s.anchor, p),
                    _ => DocRange::caret(p),
                });
                self.goal_x = None;
            }
        } else if resp.dragged() {
            if let (Some(pos), Some(s)) = (resp.interact_pointer_pos(), self.sel)
                && let Some(hit) = at(pos)
            {
                self.sel = Some(DocRange::new(s.anchor, self.pos_of(session, hit)));
            }
        } else if resp.clicked()
            && let Some(hit) = resp.interact_pointer_pos().and_then(at)
        {
            resp.request_focus();
            self.click(session, ed, hit, shift);
        }
        if resp.has_focus()
            && let Some(sel) = self.sel
        {
            self.keys(ui, session, sel, &full);
        }
        if resp.clicked() || resp.drag_started() {
            self.active = Some(ed.current);
        }
    }

    /// The document place a hit stands for. A table or chart counts as before it,
    /// or after it when the selection's anchor is above it.
    fn pos_of(&self, session: &Session, hit: Hit) -> DocPos {
        match hit {
            Hit::Text { block, offset } => DocPos::new(BlockId(block), offset),
            Hit::Cell { block, .. } | Hit::Block { block } => {
                let index = |b: BlockId| session.doc.block_index(b);
                let below = self.sel.is_some_and(|s| index(s.anchor.block) < index(BlockId(block)));
                DocPos::new(BlockId(block), usize::from(below))
            }
        }
    }

    fn click(&mut self, session: &mut Session, ed: &mut EditorState, hit: Hit, shift: bool) {
        session.end_typing();
        self.goal_x = None;
        if shift && let Some(s) = self.sel {
            self.sel = Some(DocRange::new(s.anchor, self.pos_of(session, hit)));
            return;
        }
        match hit {
            Hit::Text { block, offset } => {
                let block = BlockId(block);
                self.sel = Some(DocRange::caret(DocPos::new(block, offset)));
                self.last_jump = Some(block);
                ed.scroll_to = Some(block);
                if let (Some(w), Some(src)) = (&self.workers, &self.source) {
                    w.warm(src.clone(), block.0);
                }
            }
            Hit::Cell { block, .. } | Hit::Block { block } => {
                self.sel = None;
                self.last_jump = Some(BlockId(block));
                go_to_block(session, ed, BlockId(block));
            }
        }
    }

    fn keys(&mut self, ui: &Ui, session: &mut Session, sel: DocRange, full: &Arc<Layout>) {
        let id = ui.ctx().memory(|m| m.focused());
        if let Some(id) = id {
            ui.ctx().memory_mut(|m| {
                m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
            });
        }
        let inputs = page_input::read(ui);
        if inputs.is_empty() {
            return;
        }
        let mut goal = self.goal_x;
        let mut keep_goal = false;
        // Up and down through the full layout: the window only covers pages near the last edit.
        let mut vertical = |p: DocPos, up: bool| -> Option<DocPos> {
            let b = full.caret(p.block.0, p.offset)?;
            let x = *goal.get_or_insert(b.x);
            match full.vertical(p.block.0, p.offset, up, x)? {
                Hit::Text { block, offset } => Some(DocPos::new(BlockId(block), offset)),
                Hit::Cell { block, .. } | Hit::Block { block } => Some(DocPos::new(BlockId(block), usize::from(!up))),
            }
        };
        self.sel = page_input::apply(ui, session, &mut self.board, sel, inputs, &mut vertical, &mut keep_goal, &mut self.pending, &mut self.preedit);
        self.goal_x = if keep_goal { goal } else { None };
    }
}

/// The page under `pos`, or the nearest one above or below it.
fn nearest_page(rects: &[Rect], pos: egui::Pos2) -> Option<(usize, Rect)> {
    rects
        .iter()
        .enumerate()
        .min_by(|a, b| dist(a.1, pos).total_cmp(&dist(b.1, pos)))
        .map(|(d, r)| (d, *r))
}

fn dist(r: &Rect, p: egui::Pos2) -> f32 {
    if p.y < r.top() {
        r.top() - p.y
    } else if p.y > r.bottom() {
        p.y - r.bottom()
    } else {
        0.0
    }
}

/// Page, x, top and bottom (points) of the caret: from the window when it holds
/// the caret's page, else from the full layout.
fn caret_box(full: &Arc<Layout>, window: Option<&Win>, c: DocPos) -> Option<(usize, f32, f32, f32)> {
    if let Some(w) = window
        && let Some(b) = w.layout.caret(c.block.0, c.offset)
        && w.keep.contains(&b.page)
    {
        return Some((b.page + w.layout.first_page, b.x, b.top, b.bottom));
    }
    full.caret(c.block.0, c.offset).map(|b| (b.page, b.x, b.top, b.bottom))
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
