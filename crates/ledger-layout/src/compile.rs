//! Compile the generated Typst source in-process and render pages (P4-S2).
//! No egui here: pages come out as RGBA pixels plus block positions.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use typst::diag::{FileError, FileResult};
use typst::introspection::Introspector;
use typst::layout::FrameItem;
use typst::foundations::{Bytes, Datetime, Label};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::{LazyHash, PicoStr};
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;

use crate::hit::{self, CaretBox, Files, GlyphBox, Hit, LineBox};
use crate::source::{DocSource, Part};
use crate::window;
use ledger_model::PageSetup;

/// Where a block starts: page index (0-based) and y in points from the page top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockPos {
    pub block: u64,
    pub page: usize,
    pub y_pt: f32,
}

/// One rendered page.
#[derive(Debug, Clone)]
pub struct PageImage {
    pub width_px: usize,
    pub height_px: usize,
    /// Pixels per point used for rendering.
    pub px_per_pt: f32,
    /// Premultiplied RGBA.
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Rendered {
    pub pages: Vec<PageImage>,
    /// Block starts in document order.
    pub blocks: Vec<BlockPos>,
}

/// Files the source may name, such as `image("photo.png")` (used by the speed baseline, P8-S1).
#[derive(Debug, Clone, Default)]
pub struct Assets(HashMap<String, Bytes>);

impl Assets {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn add(&mut self, name: impl Into<String>, data: Vec<u8>) {
        self.0.insert(name.into(), Bytes::new(data));
    }

    /// The document's pictures as `media/<name>` (P9-S3), without copying them.
    pub fn of_media(doc: &ledger_model::Document) -> Self {
        Assets(doc.media.iter().map(|(n, m)| (crate::media_path(n), Bytes::new(m.0.clone()))).collect())
    }
}

/// Where the time of one render went (P8-S1).
#[derive(Debug, Clone, Copy)]
pub struct Timings {
    pub pages: usize,
    /// Typst layout of the whole document.
    pub compile: Duration,
    /// Rasterising every page.
    pub raster: Duration,
}

struct LayoutWorld<'a> {
    library: &'a LazyHash<Library>,
    fonts: &'a FontStore,
    main: Source,
    assets: &'a Assets,
    /// Other source files (the prelude and block files of a split document).
    files: Option<&'a Files>,
    prelude: Option<&'a Source>,
}

impl World for LayoutWorld<'_> {
    fn library(&self) -> &LazyHash<Library> {
        self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else if let Some(p) = self.prelude.filter(|p| p.id() == id) {
            Ok(p.clone())
        } else if let Some((src, _)) = self.files.and_then(|f| f.get(&id)) {
            Ok(src.clone())
        } else {
            Err(FileError::NotFound(PathBuf::from(format!("{id:?}"))))
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        match self.assets.0.get(id.vpath().get_without_slash()) {
            Some(b) => Ok(b.clone()),
            None => Err(FileError::NotFound(PathBuf::from(format!("{id:?}")))),
        }
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }
    fn today(&self, _offset: Option<typst::foundations::Duration>) -> Option<Datetime> {
        None
    }
}

/// Compiles documents, keeping the font store between runs, and for split
/// documents ([`Compiler::layout`]) every block file as parsed last time.
pub struct Compiler {
    fonts: FontStore,
    library: LazyHash<Library>,
    files: Files,
    prelude: Source,
    /// What the window spacer was off by last time (P8-S2).
    spacer_fix: f64,
    layouts: usize,
}

/// Full layouts between evictions of Typst's cache.
const EVICT_EVERY: usize = 25;

pub(crate) fn prelude_id() -> FileId {
    file_id("prelude.typ")
}

fn file_id(name: &str) -> FileId {
    RootedPath::new(VirtualRoot::Project, VirtualPath::new(name).expect("path")).intern()
}

impl Default for Compiler {
    fn default() -> Self {
        Self::new()
    }
}

impl Compiler {
    pub fn new() -> Self {
        let mut fonts = FontStore::new();
        fonts.extend(typst_kit::fonts::embedded());
        fonts.extend(crate::fonts::all().flat_map(|data| {
            Font::iter(typst::foundations::Bytes::new(data)).map(|f| {
                let info = f.info().clone();
                (f, info)
            })
        }));
        Self {
            fonts,
            library: LazyHash::new(Library::default()),
            files: Files::new(),
            prelude: Source::new(file_id("prelude.typ"), crate::PRELUDE.to_string()),
            spacer_fix: 0.0,
            layouts: 0,
        }
    }

    fn compile(&self, source: &str, assets: &Assets) -> Result<PagedDocument, Vec<String>> {
        let id = file_id("main.typ");
        let world = LayoutWorld {
            library: &self.library,
            fonts: &self.fonts,
            main: Source::new(id, source.to_string()),
            assets,
            files: None,
            prelude: None,
        };
        typst::compile::<PagedDocument>(&world)
            .output
            .map_err(|errs| errs.iter().map(|e| e.message.to_string()).collect())
    }

    /// Pages as pixels at `px_per_pt`, with each block's start position.
    pub fn render(&self, source: &str, px_per_pt: f32) -> Result<Rendered, Vec<String>> {
        self.render_with(source, &Assets::default(), px_per_pt)
    }

    /// Like [`Compiler::render`], with files the source can name.
    pub fn render_with(&self, source: &str, assets: &Assets, px_per_pt: f32) -> Result<Rendered, Vec<String>> {
        let doc = self.compile(source, assets)?;
        let opts = typst_render::RenderOptions { pixel_per_pt: (px_per_pt as f64).into(), render_bleed: false };
        let pages = doc
            .pages()
            .iter()
            .map(|p| {
                let pm = typst_render::render(p, &opts);
                PageImage {
                    width_px: pm.width() as usize,
                    height_px: pm.height() as usize,
                    px_per_pt,
                    rgba: pm.data().to_vec(),
                }
            })
            .collect();
        Ok(Rendered { pages, blocks: block_positions(&doc, source) })
    }

    /// The PDF bytes.
    pub fn pdf(&self, source: &str) -> Result<Vec<u8>, Vec<String>> {
        self.pdf_with(source, &Assets::default())
    }

    /// Like [`Compiler::pdf`], with files the source can name.
    pub fn pdf_with(&self, source: &str, assets: &Assets) -> Result<Vec<u8>, Vec<String>> {
        let doc = self.compile(source, assets)?;
        typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default())
            .map_err(|e| e.iter().map(|d| d.message.to_string()).collect())
    }

    /// The PDF with export options (P10-S2). Options a page set cannot satisfy
    /// (such as PDF/UA-1 with a picture without text) come back as messages.
    pub fn pdf_export(&self, source: &str, assets: &Assets, settings: &crate::PdfSettings) -> Result<Vec<u8>, Vec<String>> {
        let options = settings.options().map_err(|e| vec![e])?;
        let doc = self.compile(source, assets)?;
        if let Some(ranges) = &options.page_ranges
            && !(0..doc.pages().len()).any(|i| ranges.includes_page_index(i))
        {
            return Err(vec![format!("The document has {} pages; none of them are in that range", doc.pages().len())]);
        }
        typst_pdf::pdf(&doc, &options).map_err(|e| e.iter().map(|d| d.message.to_string()).collect())
    }
}

impl Compiler {
    /// Lay out a split document (P8-S2). Block files that are the same as last
    /// time keep their parsed source, so Typst reuses their evaluation; pages are
    /// not rasterised here (see [`Layout::render_page`]).
    pub fn layout(&mut self, src: &DocSource) -> Result<Layout, Vec<String>> {
        let result = self.run(&src.main, &src.parts, &src.assets, true);
        // Forget cached work that recent layouts did not use. Evicting after every
        // layout, as the Typst CLI does, made the next full layout twice as slow.
        self.layouts += 1;
        if self.layouts.is_multiple_of(EVICT_EVERY) {
            typst::comemo::evict(EVICT_EVERY);
        }
        let (doc, files) = result?;
        Ok(Layout::new(doc, files, src.parts.clone(), (src.page.clone(), src.head_key()), 0))
    }

    /// Lay out only the pages around the first block that changed since `prev`
    /// (P8-S2): a few pages, whatever the document's length. `None` when
    /// nothing changed or the page setup did; then only [`Compiler::layout`] will do.
    pub fn layout_window(&mut self, src: &DocSource, prev: &Layout) -> Option<Result<Window, Vec<String>>> {
        self.window_at(src, prev, None)
    }

    /// Lay out the window around `block` without a change, so that Typst's
    /// cache holds it when typing starts there.
    pub fn warm_window(&mut self, src: &DocSource, prev: &Layout, block: u64) {
        let _ = self.window_at(src, prev, Some(block));
    }

    /// Lay out only the start of the document, so that its first pages show
    /// while [`Compiler::layout`] is still working on the whole (P15-S2).
    /// `None` when the document is short enough for that to be quick.
    /// Pages the contents and references do not know yet are left blank, and
    /// "page x of y" shows no total.
    pub fn layout_head(&mut self, src: &DocSource) -> Option<Result<Layout, Vec<String>>> {
        let mut size = window::HEAD_SOURCE;
        loop {
            let plan = window::head_plan(src, size)?;
            let parts = &src.parts[..plan.to];
            let main = window::main_source(src, crate::UNKNOWN_TOTAL, &plan, None, parts);
            let (doc, files) = match self.run(&main, parts, &src.assets, false) {
                Ok(x) => x,
                Err(e) => return Some(Err(e)),
            };
            let mut layout = Layout::new(doc, files, parts.to_vec(), (src.page.clone(), src.head_key()), 0);
            // The last page may miss what comes after `parts`.
            let whole = layout.page_count().saturating_sub(1);
            if whole >= window::HEAD_PAGES {
                layout.hashes.truncate(whole);
                layout.blocks.retain(|b| b.page < whole);
                return Some(Ok(layout));
            }
            size *= 2;
        }
    }

    fn window_at(&mut self, src: &DocSource, prev: &Layout, at: Option<u64>) -> Option<Result<Window, Vec<String>>> {
        let plan = window::plan(prev, src, at)?;
        let parts = &src.parts[plan.from..plan.to];
        let mut spacer = plan.spacer.map(|s| s + self.spacer_fix);
        for _ in 0..2 {
            let main = window::main_source(src, prev.page_count(), &plan, spacer, parts);
            let (doc, files) = match self.run(&main, parts, &src.assets, false) {
                Ok(x) => x,
                Err(e) => return Some(Err(e)),
            };
            let layout = Layout::new(doc, files, parts.to_vec(), (src.page.clone(), src.head_key()), plan.first_page);
            // The first block must land where it was; correct the spacer once if not.
            if let (Some(sp), Some(first)) = (spacer, layout.blocks.iter().find(|b| b.block == parts[0].block)) {
                let off = plan.first_y as f64 - first.y_pt as f64;
                if first.page != 0 || off.abs() > 0.01 {
                    if first.page == 0 {
                        spacer = Some(sp + off);
                        self.spacer_fix += off;
                        continue;
                    }
                    return None;
                }
            }
            let n = layout.page_count();
            let end = if plan.to == src.parts.len() { n } else { n.saturating_sub(1) };
            let keep = plan.skip.min(end)..end;
            return Some(Ok(Window { layout, keep }));
        }
        None
    }

    /// Compile `main` with the block files `parts`. `prune` drops the files of
    /// blocks that are no longer in the document.
    fn run(&mut self, main_text: &str, parts: &[Arc<Part>], assets: &Assets, prune: bool) -> Result<(PagedDocument, Files), Vec<String>> {
        let mut files = Files::with_capacity(parts.len());
        for part in parts {
            let id = file_id(&part.file_name());
            let source = match self.files.remove(&id) {
                Some((s, old)) if Arc::ptr_eq(&old, part) || *old == **part => s,
                Some((mut s, _)) => {
                    s.replace(&part.text);
                    s
                }
                None => Source::new(id, part.text.clone()),
            };
            files.insert(id, (source, part.clone()));
        }
        if !prune {
            for (id, f) in files.iter() {
                self.files.insert(*id, f.clone());
            }
        } else {
            self.files = files.clone();
        }
        let main = Source::new(file_id("main.typ"), main_text.to_string());
        let world = LayoutWorld {
            library: &self.library,
            fonts: &self.fonts,
            main,
            assets,
            files: Some(&files),
            prelude: Some(&self.prelude),
        };
        let doc = typst::compile::<PagedDocument>(&world)
            .output
            .map_err(|errs| errs.iter().map(|e| e.message.to_string()).collect::<Vec<_>>())?;
        Ok((doc, files))
    }

    /// Compile and rasterise once and say where the time went (speed baseline, P8-S1).
    pub fn timed(&self, source: &str, assets: &Assets, px_per_pt: f32) -> Result<(Rendered, Timings), Vec<String>> {
        let t = Instant::now();
        let doc = self.compile(source, assets)?;
        let compile = t.elapsed();
        let t = Instant::now();
        let opts = typst_render::RenderOptions { pixel_per_pt: (px_per_pt as f64).into(), render_bleed: false };
        let pages: Vec<PageImage> = doc
            .pages()
            .iter()
            .map(|p| {
                let pm = typst_render::render(p, &opts);
                PageImage { width_px: pm.width() as usize, height_px: pm.height() as usize, px_per_pt, rgba: pm.data().to_vec() }
            })
            .collect();
        let raster = t.elapsed();
        let timings = Timings { pages: pages.len(), compile, raster };
        Ok((Rendered { pages, blocks: block_positions(&doc, source) }, timings))
    }
}

/// A laid-out split document: page frames, kept so that pages can be
/// rasterised on demand and clicks mapped back to the model.
#[derive(Clone)]
pub struct Layout {
    doc: PagedDocument,
    files: Files,
    hashes: Vec<u128>,
    /// Block starts in document order; pages counted in this layout.
    pub blocks: Vec<BlockPos>,
    pub(crate) parts: Vec<Arc<Part>>,
    pub(crate) page: PageSetup,
    pub(crate) styles: String,
    /// The document page this layout's first page is (0 unless a window).
    pub first_page: usize,
    /// The page each footnote's words landed on, by block and note (P9-S5).
    pub(crate) note_pages: std::collections::HashMap<(u64, usize), usize>,
}

/// A window compile: `layout` holds pages `first_page..` of the document, of
/// which `keep` (indices into `layout`) are final until the full layout lands.
#[derive(Debug, Clone)]
pub struct Window {
    pub layout: Layout,
    pub keep: std::ops::Range<usize>,
}

impl Window {
    /// The document pages this window replaces.
    pub fn doc_pages(&self) -> std::ops::Range<usize> {
        self.layout.first_page + self.keep.start..self.layout.first_page + self.keep.end
    }
}

impl std::fmt::Debug for Layout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Layout({} pages)", self.hashes.len())
    }
}

impl Layout {
    fn new(doc: PagedDocument, files: Files, parts: Vec<Arc<Part>>, (page, styles): (PageSetup, String), first_page: usize) -> Self {
        let hashes = doc.pages().iter().map(|p| visual_hash(&p.frame)).collect();
        let blocks = positions(&doc, parts.iter().map(|p| p.block));
        let note_pages = note_pages(&doc, &parts);
        Self { doc, files, hashes, blocks, parts, page, styles, first_page, note_pages }
    }

    pub fn page_count(&self) -> usize {
        self.hashes.len()
    }

    /// Page size in points.
    pub fn page_size(&self, page: usize) -> (f32, f32) {
        let s = self.doc.pages()[page].frame.size();
        (s.x.to_pt() as f32, s.y.to_pt() as f32)
    }

    /// Changes exactly when the page looks different: only pages whose hash
    /// changed need new pixels.
    pub fn page_hash(&self, page: usize) -> u128 {
        self.hashes[page]
    }

    pub fn render_page(&self, page: usize, px_per_pt: f32) -> PageImage {
        let opts = typst_render::RenderOptions { pixel_per_pt: (px_per_pt as f64).into(), render_bleed: false };
        let pm = typst_render::render(&self.doc.pages()[page], &opts);
        PageImage { width_px: pm.width() as usize, height_px: pm.height() as usize, px_per_pt, rgba: pm.data().to_vec() }
    }

    /// The text on `page`, one text run per line, in drawing order (for tests).
    pub fn page_text(&self, page: usize) -> String {
        hit::text_of(&self.doc.pages()[page].frame)
    }

    /// What is at `(x, y)` points on `page`.
    pub fn hit(&self, page: usize, x: f32, y: f32) -> Option<Hit> {
        let p = self.doc.pages().get(page)?;
        let starts: Vec<(u64, f32)> = self.blocks.iter().filter(|b| b.page == page).map(|b| (b.block, b.y_pt)).collect();
        // A block that started on an earlier page is above everything on this one.
        let before = self.blocks.iter().rfind(|b| b.page < page).map(|b| (b.block, f32::MIN));
        let starts: Vec<(u64, f32)> = before.into_iter().chain(starts).collect();
        hit::hit(&self.files, &p.frame, &starts, x as f64, y as f64)
    }

    /// The charts on `page` and where they are drawn (P8-S8).
    pub fn block_boxes(&self, page: usize) -> Vec<crate::BlockBox> {
        let Some(p) = self.doc.pages().get(page) else { return vec![] };
        let starts: Vec<(u64, f32)> = self.blocks.iter().filter(|b| b.page == page).map(|b| (b.block, b.y_pt)).collect();
        let before = self.blocks.iter().rfind(|b| b.page < page).map(|b| (b.block, f32::MIN));
        let starts: Vec<(u64, f32)> = before.into_iter().chain(starts).collect();
        hit::block_boxes(&self.files, &p.frame, &starts)
    }

    /// Page breaks on `page`: the block and where the page ends (points).
    pub fn page_breaks(&self, page: usize) -> Vec<(u64, f32)> {
        self.doc.pages().get(page).map_or_else(Vec::new, |p| hit::page_breaks(&p.frame))
    }

    /// The tables on `page`: rows and columns with their boxes (P8-S6).
    pub fn tables(&self, page: usize) -> Vec<crate::TableBox> {
        self.doc.pages().get(page).map_or_else(Vec::new, |p| hit::tables(&p.frame))
    }

    /// Where the caret before character `offset` of a paragraph or heading is drawn.
    pub fn caret(&self, block: u64, offset: usize) -> Option<CaretBox> {
        let start = self.blocks.iter().find(|b| b.block == block).map_or(0, |b| b.page);
        let pages = self.doc.pages();
        (start..self.page_count()).find_map(|i| hit::caret(&self.files, &pages[i].frame, i, block, offset))
    }

    /// The glyphs of paragraphs and headings on `page` (P8-S4).
    pub fn glyphs(&self, page: usize) -> Vec<GlyphBox> {
        self.doc.pages().get(page).map_or_else(Vec::new, |p| hit::glyph_boxes(&self.files, &p.frame))
    }

    /// The text of each paragraph and heading on `page`, a box per line.
    pub fn text_lines(&self, page: usize) -> Vec<LineBox> {
        hit::lines(self.glyphs(page))
    }

    /// Where blocks come in the document: compare `(order(block), offset)` to sort positions.
    pub fn block_order(&self, block: u64) -> Option<usize> {
        self.parts.iter().position(|p| p.block == block)
    }

    /// Boxes to shade on `page` for the selection from `start` to `end`
    /// (block and character offset, in document order): one per line.
    pub fn selection_boxes(&self, page: usize, start: (u64, usize), end: (u64, usize)) -> Vec<LineBox> {
        let (Some(sb), Some(eb)) = (self.block_order(start.0), self.block_order(end.0)) else { return vec![] };
        let order: HashMap<u64, usize> = self.parts.iter().enumerate().map(|(i, p)| (p.block, i)).collect();
        let inside = |g: &GlyphBox| {
            let k = (order.get(&g.block).copied().unwrap_or(usize::MAX), g.at);
            k >= (sb, start.1) && k < (eb, end.1)
        };
        hit::lines(self.glyphs(page).into_iter().filter(inside))
    }

    /// Where the caret goes one line up or down from `offset` in `block`,
    /// keeping to `goal_x` (points) as near as the line allows. Crosses to the
    /// next or previous page at its first or last line. `None` at the start or
    /// end of the document.
    pub fn vertical(&self, block: u64, offset: usize, up: bool, goal_x: f32) -> Option<Hit> {
        let b = self.caret(block, offset)?;
        if let Some(h) = self.next_line(b.page, b.top, b.bottom, up, goal_x) {
            return Some(h);
        }
        // The first or last line on this page: go to the neighbouring page.
        let mut page = b.page;
        loop {
            page = if up { page.checked_sub(1)? } else { page + 1 };
            if page >= self.page_count() {
                return None;
            }
            let y = if up { self.page_size(page).1 } else { 0.0 };
            if let Some(h) = self.hit(page, goal_x, y) {
                return Some(h);
            }
        }
    }

    /// The nearest line of text, table or chart above (`up`) or below the line
    /// at `top..bottom` on `page`: a text line as a hit at `goal_x` on it, a
    /// table or chart as a hit on its block (P8-S8: also across the space between blocks).
    fn next_line(&self, page: usize, top: f32, bottom: f32, up: bool, goal_x: f32) -> Option<Hit> {
        // Candidates as (top, what); `Err` is a block, `Ok` a line's middle.
        let mut found: Vec<(f32, Result<f32, u64>)> = Vec::new();
        for l in self.text_lines(page) {
            let above = l.top < top - 0.5;
            let below = l.top > top + 0.5;
            if (up && above) || (!up && below) {
                found.push((l.top, Ok((l.top + l.bottom) / 2.0)));
            }
        }
        for t in self.tables(page) {
            let (_, t_top, _, t_bottom) = t.rect();
            if (up && t_bottom <= top + 0.5) || (!up && t_top >= bottom - 0.5) {
                found.push((t_top, Err(t.block)));
            }
        }
        for c in self.block_boxes(page) {
            if (up && c.bottom <= top + 0.5) || (!up && c.top >= bottom - 0.5) {
                found.push((c.top, Err(c.block)));
            }
        }
        let best = if up {
            found.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))
        } else {
            found.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))
        }?;
        match best.1 {
            Ok(y) => self.hit(page, goal_x, y),
            Err(block) => Some(Hit::Block { block }),
        }
    }

    /// The first (`end` false) or last character offset of the line the caret
    /// before `offset` of `block` is on (Home and End, P8-S7).
    pub fn line_edge(&self, block: u64, offset: usize, end: bool) -> Option<usize> {
        let b = self.caret(block, offset)?;
        self.text_lines(b.page)
            .into_iter()
            .find(|l| l.block == block && (l.top - b.top).abs() < 0.5 && l.from <= offset && offset <= l.to)
            .map(|l| if end { l.to } else { l.from })
    }

    /// The PDF of this layout.
    pub fn pdf(&self) -> Result<Vec<u8>, Vec<String>> {
        typst_pdf::pdf(&self.doc, &typst_pdf::PdfOptions::default())
            .map_err(|e| e.iter().map(|d| d.message.to_string()).collect())
    }
}

/// A hash of what a page looks like. Typst's own page hash also covers element
/// locations and source spans, which differ between a window and the full
/// layout although the page is drawn the same; those are left out.
fn visual_hash(frame: &typst::layout::Frame) -> u128 {
    use typst::utils::hash128;
    fn walk(frame: &typst::layout::Frame, out: &mut Vec<u128>) {
        out.push(hash128(&frame.size()));
        for (pos, item) in frame.items() {
            out.push(match item {
                FrameItem::Tag(_) => continue,
                FrameItem::Group(g) => {
                    out.push(hash128(&(0u8, pos, g.transform, &g.clip)));
                    walk(&g.frame, out);
                    continue;
                }
                // Not the glyph spans: the same text from a differently sized main file has other span numbers.
                FrameItem::Text(t) => hash128(&(
                    1u8,
                    pos,
                    (&t.font, t.size, &t.fill, &t.stroke, t.lang, t.region, &t.text),
                    t.glyphs.iter().map(|g| (g.id, g.x_advance, g.x_offset, g.y_advance, g.y_offset, g.range.clone())).collect::<Vec<_>>(),
                )),
                FrameItem::Shape(s, _) => hash128(&(2u8, pos, s)),
                FrameItem::Image(i, size, _) => hash128(&(3u8, pos, i, size)),
                FrameItem::Link(_, size) => hash128(&(4u8, pos, size)),
            });
        }
    }
    let mut out = Vec::new();
    walk(frame, &mut out);
    hash128(&out)
}

/// Where each block's label `<b{id}>` landed.
fn positions(doc: &PagedDocument, blocks: impl Iterator<Item = u64>) -> Vec<BlockPos> {
    let intro = doc.introspector();
    let mut out = Vec::new();
    for block in blocks {
        let Some(label) = Label::new(PicoStr::intern(&format!("b{block}"))) else { continue };
        let Some(loc) = intro.query_label(label).ok().and_then(|c| c.location()) else { continue };
        let Some(pos) = intro.position(loc) else { continue };
        out.push(BlockPos { block, page: pos.page.get() - 1, y_pt: pos.point.y.to_pt() as f32 });
    }
    out.sort_by(|a, b| (a.page, a.y_pt).partial_cmp(&(b.page, b.y_pt)).unwrap());
    out
}

/// Where each footnote's words landed: the label `<n{block}x{k}>` in its body.
fn note_pages(doc: &PagedDocument, parts: &[Arc<Part>]) -> std::collections::HashMap<(u64, usize), usize> {
    let intro = doc.introspector();
    let mut out = std::collections::HashMap::new();
    for p in parts {
        for k in 0..p.notes.len() {
            let Some(label) = Label::new(PicoStr::intern(&crate::text::note_label(p.block, k))) else { continue };
            let Some(loc) = intro.query_label(label).ok().and_then(|c| c.location()) else { continue };
            if let Some(pos) = intro.position(loc) {
                out.insert((p.block, k), pos.page.get() - 1);
            }
        }
    }
    out
}

/// Labels are `<b{id}>`; find each one that appears in the source.
fn block_positions(doc: &PagedDocument, source: &str) -> Vec<BlockPos> {
    let intro = doc.introspector();
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(i) = rest.find("<b") {
        let tail = &rest[i + 2..];
        let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
        rest = &rest[i + 2..];
        if digits.is_empty() || !tail[digits.len()..].starts_with('>') {
            continue;
        }
        let Ok(block) = digits.parse::<u64>() else { continue };
        let Some(label) = Label::new(PicoStr::intern(&format!("b{digits}"))) else { continue };
        if out.iter().any(|b: &BlockPos| b.block == block) {
            continue;
        }
        let Some(loc) = intro.query_label(label).ok().and_then(|c| c.location()) else { continue };
        let Some(pos) = intro.position(loc) else { continue };
        out.push(BlockPos { block, page: pos.page.get() - 1, y_pt: pos.point.y.to_pt() as f32 });
    }
    out.sort_by(|a, b| (a.page, a.y_pt).partial_cmp(&(b.page, b.y_pt)).unwrap());
    out
}
