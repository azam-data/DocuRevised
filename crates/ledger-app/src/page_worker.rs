//! The threads behind the page view (P8-S2). No egui widgets here.
//!
//! - **window**: for the newest source, lays out only the pages around the edit
//!   (`Compiler::layout_window`), a few milliseconds at any document length,
//!   so the page being typed on is current right away.
//!   Until the first full layout of a document is there, the window thread lays
//!   out its first pages instead (`Compiler::layout_head`, P15-S2);
//! - **full**: lays out the whole document after it, which replaces the window
//!   and corrects anything further down (page numbers, later page breaks);
//! - **raster**: turns the pages on screen into pixels, newest request first,
//!   only for pages whose look changed.
//!
//! Each thread drops all but the newest job, so typing never queues work.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ledger_layout::{Compiler, DocSource, Layout, PageImage, Window};

/// Big documents recurse deeply in Typst; the default thread stack is too small.
const STACK: usize = 64 << 20;

pub enum Done {
    /// The first pages of a document whose full layout is still to come.
    Head { rev: u64, layout: Arc<Layout> },
    Window { rev: u64, window: Arc<Window> },
    Full { rev: u64, result: Result<Arc<Layout>, Vec<String>>, took: Duration },
    Page { hash: u128, image: PageImage },
}

/// A page to rasterise: the layout holding it, its index there and its look.
pub struct RenderJob {
    pub layout: Arc<Layout>,
    pub page: usize,
    pub hash: u128,
}

/// A version of a document to lay out.
#[derive(Clone)]
pub struct Version {
    /// Which document (`Session::first_revision`): layouts of another one are no use.
    pub doc: u64,
    pub rev: u64,
    pub src: Arc<DocSource>,
}

/// A document and its last full layout.
type Laid = (u64, Arc<Layout>);

enum WindowJob {
    Edit(Version),
    /// Warm the cache around a block the caret was put in.
    Warm(Version, u64),
}

pub struct Workers {
    window: Sender<WindowJob>,
    full: Sender<Version>,
    raster: Sender<Vec<RenderJob>>,
    pub rx: Receiver<Done>,
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new().name(name.into()).stack_size(STACK).spawn(f).map(|_| ()).map_err(|e| e.to_string())
}

impl Workers {
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let wake = Arc::new(wake);
        let (done, rx) = mpsc::channel::<Done>();
        // The last full layout and its document, which window compiles compare against.
        let last: Arc<Mutex<Option<Laid>>> = Arc::new(Mutex::new(None));

        let (window, jobs) = mpsc::channel::<WindowJob>();
        let (tx, w, l) = (done.clone(), wake.clone(), last.clone());
        spawn("page-window", move || {
            let mut compiler = Compiler::new();
            while let Ok(mut job) = jobs.recv() {
                while let Ok(newer) = jobs.try_recv() {
                    // Warming can wait; an edit cannot.
                    if matches!((&job, &newer), (WindowJob::Edit(_), WindowJob::Warm(..))) {
                        continue;
                    }
                    job = newer;
                }
                let (WindowJob::Edit(v) | WindowJob::Warm(v, _)) = &job;
                let prev = l.lock().ok().and_then(|g| g.clone()).filter(|(doc, _)| *doc == v.doc).map(|(_, l)| l);
                let done = match (&job, prev) {
                    (WindowJob::Warm(v, block), Some(prev)) => {
                        compiler.warm_window(&v.src, &prev, *block);
                        None
                    }
                    (WindowJob::Edit(v), Some(prev)) => match compiler.layout_window(&v.src, &prev) {
                        Some(Ok(window)) => Some(Done::Window { rev: v.rev, window: Arc::new(window) }),
                        _ => None,
                    },
                    (WindowJob::Edit(v), None) => match compiler.layout_head(&v.src) {
                        Some(Ok(layout)) => Some(Done::Head { rev: v.rev, layout: Arc::new(layout) }),
                        _ => None,
                    },
                    (WindowJob::Warm(..), None) => None,
                };
                if let Some(done) = done {
                    if tx.send(done).is_err() {
                        break;
                    }
                    w();
                }
            }
        })?;

        let (full, jobs) = mpsc::channel::<Version>();
        let (tx, w) = (done.clone(), wake.clone());
        spawn("page-full", move || {
            let mut compiler = Compiler::new();
            while let Ok(mut job) = jobs.recv() {
                while let Ok(newer) = jobs.try_recv() {
                    job = newer;
                }
                let t = Instant::now();
                let result = compiler.layout(&job.src).map(Arc::new);
                if let (Ok(l), Ok(mut g)) = (&result, last.lock()) {
                    *g = Some((job.doc, l.clone()));
                }
                if tx.send(Done::Full { rev: job.rev, result, took: t.elapsed() }).is_err() {
                    break;
                }
                w();
            }
        })?;

        let (raster, jobs) = mpsc::channel::<Vec<RenderJob>>();
        spawn("page-raster", move || {
            while let Ok(mut list) = jobs.recv() {
                // Only the newest list of wanted pages counts.
                while let Ok(newer) = jobs.try_recv() {
                    list = newer;
                }
                for j in list {
                    let image = j.layout.render_page(j.page, crate::preview::PX_PER_PT);
                    if done.send(Done::Page { hash: j.hash, image }).is_err() {
                        return;
                    }
                    wake();
                }
            }
        })?;
        Ok(Self { window, full, raster, rx })
    }

    /// A new version of the document: window first, then the full layout.
    pub fn edit(&self, v: Version) {
        self.window(v.clone());
        let _ = self.full.send(v);
    }

    /// Only the pages around what changed since the last full layout.
    pub fn window(&self, v: Version) {
        let _ = self.window.send(WindowJob::Edit(v));
    }

    pub fn warm(&self, v: Version, block: u64) {
        let _ = self.window.send(WindowJob::Warm(v, block));
    }

    /// The pages wanted now, replacing any earlier wish.
    pub fn render(&self, jobs: Vec<RenderJob>) {
        let _ = self.raster.send(jobs);
    }
}
