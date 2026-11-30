//! Export PDF (P4-S3): the document as Typst source, compiled and written to a file.
//! No egui here, so it is testable without a window.

use std::path::Path;

use crate::session::Session;

/// Compile the session's document and write the PDF to `path` (through a temp file, so a
/// failed export never leaves half a PDF). The error is one line for the status bar.
pub fn export_pdf(session: &Session, path: &Path) -> Result<usize, String> {
    let source = ledger_layout::typst_source(&session.doc, session.calc());
    let bytes = ledger_layout::Compiler::new()
        .pdf(&source)
        .map_err(|errs| format!("Could not lay out the document: {}", errs.first().cloned().unwrap_or_default()))?;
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
