//! Shapes (P9-S11) outside Typst: the session operations, and an SVG of a
//! shape for the Word export (Word gets a picture, as it does for charts).
//! No egui.

use ledger_model::{Block, BlockId, BlockKind, Command, Rgb, ShapeKind, ShapeSpec};

use crate::session::Session;

impl Session {
    /// Insert a shape after block `after` (at the start without one).
    pub fn insert_shape(&mut self, after: Option<BlockId>, shape: ShapeSpec) -> Option<BlockId> {
        if self.is_read_only() {
            return None;
        }
        let index = after.and_then(|a| self.doc.block_index(a)).map_or(0, |i| i + 1);
        let id = self.doc.ids.block();
        self.apply(Command::InsertBlock { index, block: Block { id, kind: BlockKind::Shape { shape } } }).ok()?;
        Some(id)
    }

    pub fn shape_of_block(&self, id: BlockId) -> Option<&ShapeSpec> {
        match &self.doc.blocks.get(self.doc.block_index(id)?)?.kind {
            BlockKind::Shape { shape } => Some(shape),
            _ => None,
        }
    }

    pub fn set_shape(&mut self, id: BlockId, shape: ShapeSpec) -> bool {
        if self.is_read_only() || self.shape_of_block(id).is_none_or(|s| *s == shape) {
            return false;
        }
        self.apply(Command::SetBlock { id, kind: BlockKind::Shape { shape } }).is_ok()
    }
}

/// Millimetres from the shape's top to the bottom of what it draws.
pub fn height_mm(s: &ShapeSpec) -> f32 {
    let label = if s.text.trim().is_empty() { 0.0 } else { 6.0 * s.text.lines().count() as f32 };
    match s.kind {
        ShapeKind::Line => label + 2.0,
        ShapeKind::Arrow => label + 4.0,
        ShapeKind::Callout => f32::from(s.height_mm) + 5.0,
        _ => f32::from(s.height_mm),
    }
}

fn hex(c: Option<Rgb>) -> String {
    c.map_or("none".to_string(), |c| format!("#{}", c.hex()))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The shape `w` millimetres wide as SVG (in millimetres), the way Typst draws it.
pub fn svg(s: &ShapeSpec, w: f32) -> String {
    let h = height_mm(s);
    let box_h = f32::from(s.height_mm);
    let (fill, stroke) = (hex(s.fill), hex(s.outline));
    let ink = format!("#{}", s.stroke().hex());
    let lines: Vec<&str> = s.text.lines().collect();
    let text = |cx: f32, top: f32| {
        let mut out = String::new();
        for (i, l) in lines.iter().enumerate() {
            let y = top + 4.5 * (i as f32 + 1.0);
            out.push_str(&format!(
                "<text x=\"{cx}\" y=\"{y}\" font-family=\"Libertinus Serif\" font-size=\"3.53\" text-anchor=\"middle\">{}</text>",
                escape(l)
            ));
        }
        out
    };
    let middle = |height: f32| (height - 4.5 * lines.len() as f32) / 2.0 - 1.0;
    let body = match s.kind {
        ShapeKind::Rectangle | ShapeKind::Rounded => {
            let r = if s.kind == ShapeKind::Rounded { 3.0 } else { 0.0 };
            format!(
                "<rect x=\"0.2\" y=\"0.2\" width=\"{}\" height=\"{}\" rx=\"{r}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"0.35\"/>{}",
                w - 0.4,
                box_h - 0.4,
                text(w / 2.0, middle(box_h))
            )
        }
        ShapeKind::Callout => {
            let (x, y) = (w - 0.2, box_h);
            format!(
                "<path d=\"M0.2 0.2 L{x} 0.2 L{x} {y} L14 {y} L6 {} L8 {y} L0.2 {y} Z\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"0.35\"/>{}",
                box_h + 5.0,
                text(w / 2.0, middle(box_h))
            )
        }
        ShapeKind::Line => {
            let y = h - 1.0;
            format!("{}<line x1=\"0\" y1=\"{y}\" x2=\"{w}\" y2=\"{y}\" stroke=\"{ink}\" stroke-width=\"0.42\"/>", text(w / 2.0, -1.0))
        }
        ShapeKind::Arrow => {
            let y = h - 2.0;
            format!(
                "{}<line x1=\"0\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{ink}\" stroke-width=\"0.42\"/><path d=\"M{} {} L{w} {y} L{} {} Z\" fill=\"{ink}\"/>",
                text(w / 2.0, -1.0),
                w - 3.0,
                w - 3.0,
                y - 1.5,
                w - 3.0,
                y + 1.5
            )
        }
    };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">{body}</svg>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_makes_an_svg_resvg_reads() {
        for k in ShapeKind::ALL {
            let s = ShapeSpec { text: "Board <approval>\nneeded".into(), ..ShapeSpec::new(k) };
            let svg = svg(&s, 120.0);
            assert!(svg.contains("&lt;approval&gt;"), "{k:?}");
            assert!(crate::chart_view::rasterize(&svg, 400).is_some(), "{k:?}: {svg}");
        }
    }
}
