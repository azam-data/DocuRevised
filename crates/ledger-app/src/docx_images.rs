//! Pictures in the Word export (P9-S3): PNG and JPEG as they are (Word gets
//! PNG), SVG drawn to PNG, at the picture's width share and aspect.

use docx_rs::{Paragraph, Pic, Run};
use ledger_model::{Document, ImageFormat, ImageSpec};

const EMU_PER_TWIP: u32 = 635;

/// Width and height in pixels (or SVG user units) from the file itself.
pub fn image_size(bytes: &[u8]) -> Option<(f32, f32)> {
    match ImageFormat::sniff(bytes)? {
        ImageFormat::Png => {
            let b = bytes.get(16..24)?;
            Some((u32::from_be_bytes(b[0..4].try_into().ok()?) as f32, u32::from_be_bytes(b[4..8].try_into().ok()?) as f32))
        }
        ImageFormat::Jpeg => jpeg_size(bytes),
        ImageFormat::Svg => {
            let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
            Some((tree.size().width(), tree.size().height()))
        }
    }
}

/// A JPEG's size from its first start-of-frame marker.
fn jpeg_size(b: &[u8]) -> Option<(f32, f32)> {
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let marker = b[i + 1];
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
            let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as f32;
            let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as f32;
            return Some((w, h));
        }
        i += 2 + len;
    }
    None
}

/// The picture as PNG bytes Word can show.
fn png_of(bytes: &[u8], px_width: u32) -> Option<Vec<u8>> {
    match ImageFormat::sniff(bytes)? {
        ImageFormat::Png | ImageFormat::Jpeg => Some(bytes.to_vec()),
        ImageFormat::Svg => crate::docx_export::svg_png(std::str::from_utf8(bytes).ok()?, px_width),
    }
}

/// The header's logo, 7 mm high as in the PDF.
pub(crate) fn logo(doc: &Document) -> Option<Run> {
    let media = doc.media.get(doc.page.running.logo.as_ref()?)?;
    let (pw, ph) = image_size(&media.0).filter(|(w, h)| *w > 0.0 && *h > 0.0)?;
    let h = (7.0 * 56.692_9) as u32;
    let w = (h as f32 * pw / ph) as u32;
    let png = png_of(&media.0, (w as f32 * 200.0 / 1440.0).round().clamp(64.0, 2400.0) as u32)?;
    let pic = std::panic::catch_unwind(|| Pic::new(&png)).ok()?;
    Some(Run::new().add_image(pic.size(w * EMU_PER_TWIP, h * EMU_PER_TWIP)))
}

/// A paragraph holding the picture, `avail_twips` being the width it may use.
pub fn image_paragraph(doc: &Document, spec: &ImageSpec, avail_twips: i32) -> Paragraph {
    let p = Paragraph::new().align(crate::docx_export::jc(spec.align));
    let missing = || Paragraph::new().add_run(Run::new().add_text("[picture missing]"));
    let Some(media) = doc.media.get(&spec.media) else { return missing() };
    let Some((pw, ph)) = image_size(&media.0).filter(|(w, h)| *w > 0.0 && *h > 0.0) else { return missing() };
    let w = (avail_twips.max(1) as u32) * u32::from(spec.width_pct.clamp(5, 100)) / 100;
    let h = (w as f32 * ph / pw) as u32;
    let px = (w as f32 * 200.0 / 1440.0).round() as u32;
    let Some(png) = png_of(&media.0, px.clamp(64, 2400)) else { return missing() };
    // `Pic::new` decodes the file and panics on one it cannot read.
    match std::panic::catch_unwind(|| Pic::new(&png)) {
        Ok(pic) => p.add_run(Run::new().add_image(pic.size(w * EMU_PER_TWIP, h * EMU_PER_TWIP))),
        Err(_) => missing(),
    }
}


/// A shape (P9-S11) as a picture, at its width share; its text as alternative text.
pub fn shape_paragraph(spec: &ledger_model::ShapeSpec, avail_twips: i32) -> Paragraph {
    let p = Paragraph::new().align(crate::docx_export::jc(spec.align));
    let w = (avail_twips.max(1) as u32) * u32::from(spec.width_pct.clamp(5, 100)) / 100;
    let w_mm = w as f32 / 56.692_9;
    let h = (crate::shapes::height_mm(spec) * 56.692_9) as u32;
    let px = (w as f32 * 200.0 / 1440.0).round() as u32;
    match crate::docx_export::svg_png(&crate::shapes::svg(spec, w_mm), px.clamp(64, 2400)) {
        Some(png) => p.add_run(Run::new().add_image(Pic::new(&png).size(w * EMU_PER_TWIP, h * EMU_PER_TWIP))),
        None => p.add_run(Run::new().add_text(spec.text.clone())),
    }
}
