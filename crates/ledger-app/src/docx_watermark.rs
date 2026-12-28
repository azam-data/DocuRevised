//! The page watermark in Word export (P14-S3). docx-rs has no shapes, so
//! Word's own text watermark is put into the header parts of the packed file.

use std::io::{Cursor, Read, Seek, Write};

use docx_rs::Docx;
use zip::write::SimpleFileOptions;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The run Word's "Custom watermark" makes: grey text, turned, behind the page.
fn run(text: &str) -> String {
    format!(
        "<w:r><w:pict>\
<v:shapetype id=\"_x0000_t136\" coordsize=\"21600,21600\" o:spt=\"136\" path=\"m,l21600,em,21600l21600,21600e\">\
<v:path textpathok=\"t\"/><v:textpath on=\"t\" fitshape=\"t\"/></v:shapetype>\
<v:shape id=\"PowerPlusWaterMarkObject\" type=\"#_x0000_t136\" style=\"position:absolute;margin-left:0;margin-top:0;width:460pt;height:115pt;rotation:325;z-index:-251655168;\
mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\" fillcolor=\"#e4e4e4\" stroked=\"f\">\
<v:textpath style=\"font-family:&quot;Calibri&quot;;font-size:1pt\" string=\"{}\"/>\
</v:shape></w:pict></w:r>",
        escape(text)
    )
}

/// `xml` (a header part) with the watermark in its first paragraph.
fn marked(xml: &str, text: &str) -> String {
    match xml.find("</w:p>") {
        Some(at) => format!("{}{}{}", &xml[..at], run(text), &xml[at..]),
        None => xml.replacen("</w:hdr>", &format!("<w:p>{}</w:p></w:hdr>", run(text)), 1),
    }
}

/// Pack `d` to `out`, with `text` as the watermark of every header.
pub(crate) fn pack(d: Docx, text: &str, out: impl Write + Seek) -> Result<(), String> {
    let mut plain = Cursor::new(Vec::new());
    d.build().pack(&mut plain).map_err(|e| e.to_string())?;
    let mut src = zip::ZipArchive::new(plain).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(out);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..src.len() {
        let mut part = src.by_index(i).map_err(|e| e.to_string())?;
        let name = part.name().map_err(|e| e.to_string())?.to_string();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if name.starts_with("word/header") && name.ends_with(".xml") {
            bytes = marked(&String::from_utf8_lossy(&bytes), text).into_bytes();
        }
        zip.start_file(&name, options).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}
