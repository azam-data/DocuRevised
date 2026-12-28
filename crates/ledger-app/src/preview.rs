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
use ledger_layout::{Layout, LineBox, SourceCache};
use ledger_model::{BlockId, DocPos, DocRange};

use crate::clipboard::Clipboard;
use crate::doc_view::EditorState;
use crate::page_edit::PageCaret;
use crate::page_format::Pending;
use crate::page_input;
use crate::page_table::{self, BorderDrag, CellFocus, Visible};
use crate::page_worker::{Done, RenderJob, Version, Workers};
use crate::session::{Caret, Session};

pub use zoom::ZoomMode;

mod blocks;
mod mode;
pub mod zoom;
mod pointer;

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
    /// Spell check (P16-S2): the word lists, the mistakes by block for one
    /// state of the document, and the word under the last right-click.
    pub(crate) speller: crate::spell::Speller,
    #[allow(clippy::type_complexity)]
    pub(crate) spelled: ((u64, u64), HashMap<u64, Vec<(usize, usize)>>),
    pub(crate) misspelled: Option<crate::spell_ui::Misspelled>,
    pub open: bool,
    zoom: f32,
    workers: Option<Workers>,
    cache: SourceCache,
    /// Session revision of the newest source sent, and of the full layout shown.
    sent: Option<u64>,
    shown: Option<u64>,
    source: Option<Version>,
    /// The document on the pages (`Session::first_revision`).
    doc: u64,
    /// `full` holds only the first pages; the rest is still being laid out (P15-S2).
    head: bool,
    /// Another document came: show it from the top.
    to_top: bool,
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
    /// The table whose cells the page holds (P8-S6); its selection is `EditorState::grid`.
    cells: Option<CellFocus>,
    /// The last press began on a cell: a drag selects cells.
    cell_drag: bool,
    border_drag: Option<BorderDrag>,
    /// Table boxes of pages recently drawn, by layout and page.
    tables: HashMap<(usize, usize), Arc<Vec<ledger_layout::TableBox>>>,
    /// Pages on screen last frame and their tables.
    visible: Vec<Visible>,
    scale: f32,
    /// Selected text being dragged to another place (P8-S7).
    drop: Option<pointer::TextDrag>,
    /// Input from the context menu, applied with the next keys.
    queued: Vec<page_input::Input>,
    /// Charts, page breaks and the selected block (P8-S8).
    objects: blocks::Objects,
    /// A chart or other block being dragged to another place.
    moving: Option<pointer::BlockDrag>,
    /// The page is the editing surface; the block column is hidden (P8-S8).
    page_mode: bool,
    /// Scroll here on the next frame: where, and how to align it.
    reveal: Option<(DocPos, Option<egui::Align>)>,
    /// Scroll to the table cell the keys moved to on the next frame.
    reveal_cell: bool,
    /// The comment picked in the Comments pane, marked more strongly (P18-S1).
    current_comment: Option<u32>,
    /// How tracked changes are drawn (P18-S3).
    view: crate::review_ui::ReviewView,
    /// Fit width, two pages side by side, or the zoom set by hand (P8-S8).
    zoom_mode: zoom::ZoomMode,
    /// How tall the view is, in page points (for Page Up and Page Down).
    view_pt: f32,
    /// The last click on text: when, where and how many in a row (a double
    /// click followed by a drag selects by words).
    last_click: Option<(f64, DocPos, u8)>,
    /// The word a drag started on, while a drag selects by words.
    word_drag: Option<DocRange>,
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

    /// Zoom (1 = 100%), as the + and − buttons set it.
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(0.3, 3.0);
    }

    /// Where a chart is drawn on screen, on the pages drawn last frame (tests, and handles).
    pub fn object_screen_rect(&self, block: BlockId) -> Option<Rect> {
        self.objects.shown.iter().find_map(|s| {
            s.marks.charts.iter().find(|b| b.block == block.0).map(|b| {
                Rect::from_min_max(s.rect.min + Vec2::new(b.x0, b.top) * self.scale, s.rect.min + Vec2::new(b.x1, b.bottom) * self.scale)
            })
        })
    }

    /// The table whose cells the page holds, if any (P8-S6).
    pub fn cell_focus(&self) -> Option<CellFocus> {
        self.cells
    }

    /// Where a table cell is on screen, on the pages drawn last frame (tests).
    pub fn cell_screen_rect(&self, session: &Session, block: BlockId, row: ledger_model::RowId, col: ledger_model::ColId) -> Option<Rect> {
        page_table::cell_rect(session, &self.visible, self.scale, block, row, col)
    }

    /// Whether menu and shortcut commands act on the page selection.
    pub fn page_active(&self, ed: &EditorState) -> bool {
        self.sel.is_some() && (self.page_mode || self.active == Some(ed.current))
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

    /// Draw tracked changes another way; the pages are made again.
    pub(crate) fn set_review_view(&mut self, view: crate::review_ui::ReviewView) {
        if self.view != view {
            self.view = view;
            self.cache = Default::default();
            self.sent = None;
        }
    }

    pub(crate) fn set_current_comment(&mut self, id: Option<u32>) {
        self.current_comment = id;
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
            self.start_document(session.first_revision());
            let src = Arc::new(self.build_source(session));
            let v = Version { doc: self.doc, rev, src };
            if let Some(w) = &self.workers {
                w.edit(v.clone());
            }
            self.source = Some(v);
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

    /// The document as the chosen view draws it (P18-S3).
    fn build_source(&mut self, session: &Session) -> ledger_layout::DocSource {
        use crate::review_ui::ReviewView;
        let waiting = session.doc.review.as_ref().is_some_and(|r| !r.is_clean());
        match self.view {
            ReviewView::Markup if waiting => {
                self.cache.build(&ledger_model::review::markup(&session.doc), session.calc())
            }
            ReviewView::Original if waiting => {
                let doc = ledger_model::review::original(&session.doc);
                // Its values differ from the session's, so nothing is kept.
                self.cache = Default::default();
                self.cache.build(&doc, &ledger_calc::Calc::new(&doc))
            }
            _ => self.cache.build(&session.doc, session.calc()),
        }
    }

    /// Another document than the one on the pages: its layout, caret and
    /// selection mean nothing here, and block ids of the two can be the same.
    fn start_document(&mut self, doc: u64) {
        if self.doc == doc {
            return;
        }
        if self.doc != 0 {
            self.full = None;
            self.window = None;
            self.shown = None;
            self.error = None;
            self.drawn.clear();
            self.lines.clear();
            self.tables.clear();
            self.visible.clear();
            self.objects = Default::default();
            self.sel = None;
            self.goal_x = None;
            self.pending = None;
            self.preedit.clear();
            self.active = None;
            self.cells = None;
            self.border_drag = None;
            self.cell_drag = false;
            self.drop = None;
            self.moving = None;
            self.queued.clear();
            self.reveal = None;
            self.reveal_cell = false;
            self.last_click = None;
            self.word_drag = None;
            self.to_top = true;
        }
        self.head = false;
        self.doc = doc;
    }

    fn take(&mut self, ctx: &egui::Context, d: Done) {
        match d {
            // Work for a document that was closed meanwhile.
            Done::Full { rev, .. } | Done::Head { rev, .. } | Done::Window { rev, .. } if rev < self.doc => {}
            Done::Head { layout, .. } => {
                if self.full.is_none() || self.head {
                    self.full = Some(layout);
                    self.head = true;
                }
            }
            Done::Full { rev, result, took } => {
                self.took = Some(took);
                match result {
                    Ok(l) => {
                        self.full = Some(l);
                        self.shown = Some(rev);
                        self.error = None;
                        // Typed while only the first pages were there: the pages
                        // around it come from a window now.
                        if std::mem::take(&mut self.head)
                            && self.sent.is_some_and(|s| s > rev)
                            && let (Some(w), Some(v)) = (&self.workers, &self.source)
                        {
                            w.window(v.clone());
                        }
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
        if self.page_mode {
            self.take_focus(session, ed);
        }
        let avail = ui.available_width();
        ui.horizontal(|ui| {
            self.zoom_controls(ui);
            ui.separator();
            let n = self.page_count();
            if self.head || self.full.is_none() {
                ui.label("Laying out pages…");
            } else {
                ui.label(format!("{n} page{}", if n == 1 { "" } else { "s" }));
            }
            if !self.is_current() {
                ui.spinner();
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(Color32::from_rgb(190, 40, 40), format!("Cannot lay out the document: {e}"));
        }
        let Some(full) = self.full.clone() else { return };
        let window = self.window.clone();
        let widest = (0..full.page_count()).map(|i| full.page_size(i).0).fold(1.0, f32::max);
        self.fit_zoom(avail, widest);
        let scale = SCREEN_PX_PER_PT * self.zoom;
        let sizes: Vec<Vec2> = (0..full.page_count()).map(|i| {
            let (w, h) = full.page_size(i);
            Vec2::new(w, h) * scale
        }).collect();
        let (offsets, total) = zoom::arrange(&sizes, self.zoom_mode == zoom::ZoomMode::TwoPages, GAP);
        self.drawn.resize(sizes.len(), None);
        let mut rects: Vec<Rect> = Vec::with_capacity(sizes.len());
        let mut wanted: Vec<RenderJob> = Vec::new();
        let sel = self.sel.and_then(|r| r.ordered(&session.doc)).filter(|(s, e)| s != e);
        let caret = self.sel.filter(|r| r.is_collapsed()).and_then(|r| caret_box(&full, window.as_ref(), r.focus));
        let drop_at = self.drop.and_then(|d| d.at).and_then(|p| caret_box(&full, window.as_ref(), p));
        let mut caret_rect = None;
        let mut drop_rect = None;
        let mut view = None;
        if self.lines.len() > 64 {
            self.lines.clear();
        }
        if self.tables.len() > 64 {
            self.tables.clear();
        }
        let mut visible: Vec<Visible> = Vec::new();
        let mut shown: Vec<blocks::Shown> = Vec::new();
        let mut resized = None;
        let selected = self.sel.and_then(|r| crate::page_objects::selected_block(&session.doc, r));
        let mut ops = Vec::new();
        // The original is only looked at: its places are not the document's.
        let original = self.view == crate::review_ui::ReviewView::Original
            && session.doc.review.as_ref().is_some_and(|r| !r.is_clean());
        let commented = if session.doc.comments.is_empty() || original { Vec::new() } else { ledger_model::comments::shown(&session.doc) };
        egui::Frame::new().fill(crate::doc_view::CANVAS).show(ui, |ui| {
            let mut area = egui::ScrollArea::both().auto_shrink(false);
            if std::mem::take(&mut self.to_top) {
                area = area.scroll_offset(Vec2::ZERO);
            }
            area.show_viewport(ui, |ui, viewport| {
                self.view_pt = viewport.height() / scale;
                let (area, _) = ui.allocate_exact_size(total, Sense::hover());
                for (d, size) in sizes.iter().enumerate() {
                    let rect = Rect::from_min_size(area.min + offsets[d], *size);
                    let resp = ui.interact(rect, ui.scope_id().with(("page", d)), Sense::hover());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Preview page {}", d + 1)));
                    rects.push(rect);
                    // Pixels only for pages on screen and their neighbours.
                    let y = offsets[d].y;
                    let near = y + size.y + size.y >= viewport.top() && y - size.y <= viewport.bottom();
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
                        let mut ids: Vec<u64> = lines.iter().map(|l| l.block).collect();
                        ids.dedup();
                        if !original {
                            crate::spell_ui::paint(ui, self, session, &ids, layout, i, rect, scale);
                        }
                        let boxes = self.tables.entry(key).or_insert_with(|| Arc::new(layout.tables(i))).clone();
                        crate::comments_ui::paint_on_page(ui, session, &commented, self.current_comment, layout, i, &boxes, rect, scale);
                        if !boxes.is_empty() {
                            visible.push(Visible { page: d, rect, boxes });
                        }
                        let marks = self.objects.marks(layout, i);
                        blocks::Objects::paint_breaks(ui, rect, &marks, scale, selected);
                        shown.push(blocks::Shown { rect, marks });
                    }
                    if let Some(b) = caret
                        && b.0 == d
                    {
                        caret_rect = Some(Rect::from_min_max(
                            rect.min + Vec2::new(b.1, b.2) * scale,
                            rect.min + Vec2::new(b.1 + 1.0 / scale, b.3) * scale,
                        ));
                    }
                    if let Some(b) = drop_at
                        && b.0 == d
                    {
                        drop_rect = Some(Rect::from_min_max(
                            rect.min + Vec2::new(b.1, b.2) * scale,
                            rect.min + Vec2::new(b.1 + 1.5 / scale, b.3) * scale,
                        ));
                    }
                }
                self.do_reveal(ui, session, ed, &rects, scale, &full);
                // One widget over all pages takes clicks, drags and the keyboard,
                // so focus stays put when pages come and go.
                if let Some(first) = rects.first() {
                    let all = rects.iter().fold(*first, |a, b| a.union(*b));
                    let r = ui.interact(all, pointer::view_id(), Sense::click_and_drag());
                    // Dragging past the top or bottom edge scrolls (P8-S7).
                    if r.dragged() && self.border_drag.is_none() {
                        pointer::auto_scroll(ui);
                    }
                    view = Some(r);
                }
                if let Some(r) = drop_rect {
                    ui.painter().rect_filled(r, 0.0, Color32::from_rgb(40, 90, 200));
                }
                page_table::overlay(ui, pointer::view_id(), session, ed, self.cells, &visible, scale, &mut self.border_drag, &mut ops);
                resized = self.objects.overlay(ui, session, selected, &visible, &shown, scale);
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
        let (resized, ops) = if original { (None, Vec::new()) } else { (resized, ops) };
        if let Some((block, pct)) = resized {
            session.end_typing();
            session.set_object_width(block, pct);
        }
        page_table::run(session, ops);
        self.visible = visible;
        self.scale = scale;
        self.objects.shown = shown;
        let Some(resp) = view else { return };
        if original {
            return;
        }
        self.pointer(ui, session, ed, &resp, &rects, &full, window.as_ref(), scale, caret_rect);
        if self.page_mode {
            self.sync_editor(session, ed);
        }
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
