//! Charts in the editor (P5-S2): the SVG from `ledger-chart` rasterised with
//! `resvg` into a texture, kept until the SVG changes.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, OnceLock};

use eframe::egui::{self, Color32, ColorImage, Rect, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use ledger_chart::{HEIGHT, WIDTH};
use ledger_model::{BlockKind, ChartId};

use crate::session::Session;

/// Space between the two charts of a two-column row, in points of the text width.
pub const GUTTER_PX: f32 = 12.0;

fn fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        for data in typst_assets::fonts() {
            db.load_font_data(data.to_vec());
        }
        for data in ledger_layout::fonts::all() {
            db.load_font_data(data.to_vec());
        }
        db.set_serif_family("Libertinus Serif");
        db.set_sans_serif_family("Source Sans 3");
        Arc::new(db)
    })
    .clone()
}

/// Rasterise `svg` to `px_width` pixels wide. `None` if it does not parse.
pub fn rasterize(svg: &str, px_width: u32) -> Option<ColorImage> {
    let pm = pixmap(svg, px_width)?;
    Some(ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data()))
}

/// The drawing as a PNG file (Markdown export).
pub fn png(svg: &str, px_width: u32) -> Option<Vec<u8>> {
    pixmap(svg, px_width)?.encode_png().ok()
}

fn pixmap(svg: &str, px_width: u32) -> Option<resvg::tiny_skia::Pixmap> {
    let opt = resvg::usvg::Options { fontdb: fontdb(), ..Default::default() };
    let tree = resvg::usvg::Tree::from_str(svg, &opt).ok()?;
    let size = tree.size();
    let scale = px_width.max(1) as f32 / size.width();
    let (w, h) = (px_width.max(1), (size.height() * scale).ceil().max(1.0) as u32);
    let mut pm = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pm.as_mut());
    Some(pm)
}

#[derive(Clone, Default)]
struct Cache(HashMap<u64, TextureHandle>);

/// The texture for `svg` at `px_width`, from the cache or freshly rendered.
fn texture(ctx: &egui::Context, svg: &str, px_width: f32) -> Option<TextureHandle> {
    // Render at twice the display width (capped) so zoomed text stays sharp.
    let px = ((px_width * 2.0) as u32).clamp(64, 2400);
    let mut h = DefaultHasher::new();
    (svg, px).hash(&mut h);
    let key = h.finish();
    let mut cache: Cache = ctx.data_mut(|d| d.get_temp(egui::Id::unique("chart_cache")).unwrap_or_default());
    if let Some(t) = cache.0.get(&key) {
        return Some(t.clone());
    }
    let img = rasterize(svg, px)?;
    if cache.0.len() > 24 {
        cache.0.clear();
    }
    let t = ctx.load_texture("chart", img, TextureOptions::LINEAR);
    cache.0.insert(key, t.clone());
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("chart_cache"), cache));
    Some(t)
}

/// Paint chart `svg` centred in `rect`, `pct` percent of its width.
pub fn paint_svg(ui: &Ui, rect: Rect, svg: &str, pct: u8) {
    let w = rect.width() * f32::from(pct) / 100.0;
    let h = w * (HEIGHT / WIDTH) as f32;
    let img = Rect::from_min_size(egui::pos2(rect.center().x - w / 2.0, rect.top()), Vec2::new(w, h));
    match texture(ui.ctx(), svg, w) {
        Some(t) => {
            ui.painter().image(t.id(), img, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            ui.painter().rect_stroke(img, 4.0, Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Inside);
        }
    }
}

fn svg_of(session: &Session, chart: Option<ChartId>) -> Option<(String, u8)> {
    let c = session.doc.charts.get(&chart?)?;
    Some((ledger_chart::chart_svg(&session.doc, session.calc(), c), c.width_pct))
}

/// A chart block, or a two-column row of two. Returns the block's rectangle.
pub fn block(ui: &mut Ui, session: &Session, kind: &BlockKind, width: f32) -> Rect {
    let h = |w: f32, pct: u8| w * f32::from(pct) / 100.0 * (HEIGHT / WIDTH) as f32;
    let sides: Vec<Option<ChartId>> = match kind {
        BlockKind::Chart { chart } => vec![Some(*chart)],
        BlockKind::Columns { left, right } => vec![left.as_ref().and_then(|c| c.chart()), right.as_ref().and_then(|c| c.chart())],
        _ => vec![],
    };
    let col_w = if sides.len() == 2 { (width - GUTTER_PX) / 2.0 } else { width };
    let items: Vec<Option<(String, u8)>> = sides.iter().map(|c| svg_of(session, *c)).collect();
    let height = items.iter().flatten().map(|(_, p)| h(col_w, *p)).fold(h(col_w, 100) * 0.2, f32::max);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    for (i, item) in items.iter().enumerate() {
        let x = rect.left() + i as f32 * (col_w + GUTTER_PX);
        let cell = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(col_w, height));
        if let Some((svg, pct)) = item {
            paint_svg(ui, cell, svg, *pct);
        }
    }
    rect
}

/// A shape block (P9-S11): the same picture Word gets, at its width share.
pub fn shape(ui: &mut Ui, session: &Session, s: &ledger_model::ShapeSpec, width: f32) -> Rect {
    let pct = f32::from(s.width_pct.clamp(5, 100)) / 100.0;
    let mm = (session.doc.page.text_width_mm() * pct).max(1.0);
    let svg = crate::shapes::svg(s, mm);
    let w = width * pct;
    let h = (w * crate::shapes::height_mm(s) / mm).max(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let x = match s.align {
        ledger_model::Alignment::Center => rect.center().x - w / 2.0,
        ledger_model::Alignment::Right => rect.right() - w,
        _ => rect.left(),
    };
    let img = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(w, h));
    if let Some(t) = texture(ui.ctx(), &svg, w) {
        ui.painter().image(t.id(), img, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    rect
}
