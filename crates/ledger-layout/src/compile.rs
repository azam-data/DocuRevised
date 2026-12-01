//! Compile the generated Typst source in-process and render pages (P4-S2).
//! No egui here: pages come out as RGBA pixels plus block positions.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use typst::diag::{FileError, FileResult};
use typst::introspection::Introspector;
use typst::foundations::{Bytes, Datetime, Label};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::{LazyHash, PicoStr};
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;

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
    library: LazyHash<Library>,
    fonts: &'a FontStore,
    main: Source,
    assets: &'a Assets,
}

impl World for LayoutWorld<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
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

/// Compiles documents, keeping the font store between runs.
pub struct Compiler {
    fonts: FontStore,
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
        Self { fonts }
    }

    fn compile(&self, source: &str, assets: &Assets) -> Result<PagedDocument, Vec<String>> {
        let id = RootedPath::new(VirtualRoot::Project, VirtualPath::new("main.typ").expect("path")).intern();
        let world = LayoutWorld {
            library: LazyHash::new(Library::default()),
            fonts: &self.fonts,
            main: Source::new(id, source.to_string()),
            assets,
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
}

impl Compiler {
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
