//! Export PDF (P4-S3): the document as Typst source, compiled and written to a file.
//! No egui here, so it is testable without a window.

use std::path::Path;

use ledger_layout::PdfSettings;
use ledger_model::{BlockKind, ColumnItem, Document};

use crate::session::Session;

/// Compile the session's document and write the PDF to `path` (through a temp file, so a
/// failed export never leaves half a PDF). The error is one line for the status bar.
pub fn export_pdf(session: &Session, path: &Path) -> Result<usize, String> {
    export_pdf_with(session, path, &PdfSettings::default())
}

/// [`export_pdf`] with the options of File > PDF options (P10-S2).
pub fn export_pdf_with(session: &Session, path: &Path, settings: &PdfSettings) -> Result<usize, String> {
    let doc = with_alt_text(&session.doc);
    // With tracked changes drawn in (P18-S3); attachments stay the document itself.
    let marked = settings.changes.then(|| with_alt_text(&ledger_model::review::markup(&session.doc)));
    let page_doc = marked.as_ref().unwrap_or(&doc);
    // Every table also goes into the PDF as CSV (P10-S1): the exact values for readers that cannot extract the page's text well.
    let mut source = if settings.markdown {
        ledger_layout::typst_source_marked(page_doc, session.calc())
    } else {
        ledger_layout::typst_source(page_doc, session.calc())
    };
    let title = match doc.meta.title.trim() {
        "" => "Report",
        t => t,
    };
    source.push_str(&format!("#set document(title: {})\n", ledger_layout::str_lit(title)));
    let mut attachments = ledger_layout::pdf_attachments(&doc, session.calc());
    if settings.markdown {
        // The exact Markdown too: the text layer is only as good as the reader's text extraction.
        let md = ledger_layout::markdown(&doc, session.calc(), "report_files").text;
        attachments.push_str(&format!(
            "#pdf.attach(\"report.md\", bytes({}), mime-type: \"text/markdown\", relationship: \"alternative\", description: \"The document as Markdown\")\n",
            ledger_layout::str_lit(&md)
        ));
    }
    let settings = PdfSettings { attachments: !attachments.is_empty(), ..settings.clone() };
    source.push_str(&attachments);
    let bytes = ledger_layout::Compiler::new()
        .pdf_export(&source, &ledger_layout::Assets::of_media(&doc), &settings)
        .map_err(|errs| format!("Could not make the PDF: {}", errs.first().cloned().unwrap_or_default()))?;
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not write {}: {e}", path.display())
    })?;
    Ok(bytes.len())
}

/// Export every table (and chart) to an .xlsx workbook. Returns the number of sheets.
pub fn export_xlsx(session: &Session, path: &Path) -> Result<usize, String> {
    ledger_io::xlsx_export::export_xlsx(&session.doc, session.calc(), path)
}

/// Export the document to a .docx file. Returns the number of blocks written.
pub fn export_docx(session: &Session, path: &Path) -> Result<usize, String> {
    crate::docx_export::export_docx(&session.doc, session.calc(), path)
}

/// Export the document as plain text with aligned tables (P10-S1). Returns the bytes written.
pub fn export_text(session: &Session, path: &Path) -> Result<usize, String> {
    let text = ledger_layout::plain_text(&session.doc, session.calc());
    std::fs::write(path, &text).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(text.len())
}

/// Export the document as Markdown (P13-S4): `report.md` and, when it has
/// pictures or charts, `report_files/` beside it. Returns the files written.
pub fn export_markdown(session: &Session, path: &Path) -> Result<usize, String> {
    let stem = path.file_stem().map_or_else(|| "report".into(), |s| s.to_string_lossy().into_owned());
    // Spaces would break a Markdown link.
    let folder = format!("{}_files", stem.replace([' ', '(', ')'], "_"));
    let md = ledger_layout::markdown(&session.doc, session.calc(), &folder);
    let dir = path.with_file_name(&folder);
    let fail = |p: &Path, e: std::io::Error| format!("Could not write {}: {e}", p.display());
    if !md.assets.is_empty() {
        std::fs::create_dir_all(&dir).map_err(|e| fail(&dir, e))?;
    }
    for asset in &md.assets {
        let bytes = match &asset.source {
            ledger_layout::AssetSource::Media(name) => session.doc.media.get(name).map(|m| m.0.to_vec()),
            ledger_layout::AssetSource::Chart(id) => session.doc.charts.get(id).and_then(|c| {
                let svg = ledger_chart::chart_svg(&session.doc, session.calc(), c);
                crate::chart_view::png(&svg, 1600)
            }),
        };
        let file = dir.join(&asset.name);
        let bytes = bytes.ok_or_else(|| format!("Could not make {}", asset.name))?;
        std::fs::write(&file, bytes).map_err(|e| fail(&file, e))?;
    }
    std::fs::write(path, &md.text).map_err(|e| fail(path, e))?;
    Ok(md.assets.len() + 1)
}

/// A copy of the document where every picture and chart has alternative text
/// for the PDF's tags: its own, else the caption next to it, else its kind.
fn with_alt_text(doc: &Document) -> Document {
    let labels = ledger_model::captions::caption_labels(doc);
    let caption = |i: usize| {
        // The caption usually follows; some go above.
        [Some(i + 1), i.checked_sub(1)].into_iter().flatten().find_map(|j| {
            let b = doc.blocks.get(j)?;
            let label = labels.get(&b.id)?;
            let BlockKind::Paragraph { para } = &b.kind else { return None };
            Some(format!("{label}: {}", ledger_model::captions::plain_text(para)))
        })
    };
    let mut out = doc.clone();
    for (i, block) in out.blocks.iter_mut().enumerate() {
        let mut charts = Vec::new();
        match &mut block.kind {
            BlockKind::Image { image } if image.alt.trim().is_empty() => {
                image.alt = caption(i).unwrap_or_else(|| "Picture".into());
            }
            BlockKind::Chart { chart } => charts.push(*chart),
            BlockKind::Columns { left, right } => {
                for side in [left, right].into_iter().flatten() {
                    match side {
                        ColumnItem::Chart(c) => charts.push(*c),
                        ColumnItem::Image(image) if image.alt.trim().is_empty() => {
                            image.alt = caption(i).unwrap_or_else(|| "Picture".into());
                        }
                        ColumnItem::Image(_) => {}
                    }
                }
            }
            _ => {}
        }
        for id in charts {
            if let Some(c) = out.charts.get_mut(&id).filter(|c| c.title.trim().is_empty()) {
                c.title = caption(i).unwrap_or_else(|| "Chart".into());
            }
        }
    }
    out
}
