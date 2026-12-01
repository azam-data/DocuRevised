//! The threads behind the page view (P8-S2). No egui widgets here.
//!
//! - **window**: for the newest source, lays out only the pages around the edit
//!   (`Compiler::layout_window`), a few milliseconds at any document length,
//!   so the page being typed on is current right away;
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

enum WindowJob {
    Edit(u64, Arc<DocSource>),
    /// Warm the cache around a block the caret was put in.
    Warm(Arc<DocSource>, u64),
}

pub struct Workers {
    window: Sender<WindowJob>,
    full: Sender<(u64, Arc<DocSource>)>,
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
        // The last full layout, which window compiles compare against.
        let last: Arc<Mutex<Option<Arc<Layout>>>> = Arc::new(Mutex::new(None));

        let (window, jobs) = mpsc::channel::<WindowJob>();
        let (tx, w, l) = (done.clone(), wake.clone(), last.clone());
        spawn("page-window", move || {
            let mut compiler = Compiler::new();
            while let Ok(mut job) = jobs.recv() {
                while let Ok(newer) = jobs.try_recv() {
                    job = newer;
                }
                let Some(prev) = l.lock().ok().and_then(|g| g.clone()) else { continue };
                match job {
                    WindowJob::Warm(src, block) => compiler.warm_window(&src, &prev, block),
                    WindowJob::Edit(rev, src) => {
                        if let Some(Ok(window)) = compiler.layout_window(&src, &prev) {
                            if tx.send(Done::Window { rev, window: Arc::new(window) }).is_err() {
                                break;
                            }
                            w();
                        }
                    }
                }
            }
        })?;

        let (full, jobs) = mpsc::channel::<(u64, Arc<DocSource>)>();
        let (tx, w) = (done.clone(), wake.clone());
        spawn("page-full", move || {
            let mut compiler = Compiler::new();
            while let Ok(mut job) = jobs.recv() {
                while let Ok(newer) = jobs.try_recv() {
                    job = newer;
                }
                let t = Instant::now();
                let result = compiler.layout(&job.1).map(Arc::new);
                if let (Ok(l), Ok(mut g)) = (&result, last.lock()) {
                    *g = Some(l.clone());
                }
                if tx.send(Done::Full { rev: job.0, result, took: t.elapsed() }).is_err() {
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
    pub fn edit(&self, rev: u64, src: Arc<DocSource>, first: bool) {
        if !first {
            let _ = self.window.send(WindowJob::Edit(rev, src.clone()));
        }
        let _ = self.full.send((rev, src));
    }

    pub fn warm(&self, src: Arc<DocSource>, block: u64) {
        let _ = self.window.send(WindowJob::Warm(src, block));
    }

    /// The pages wanted now, replacing any earlier wish.
    pub fn render(&self, jobs: Vec<RenderJob>) {
        let _ = self.raster.send(jobs);
    }
}
