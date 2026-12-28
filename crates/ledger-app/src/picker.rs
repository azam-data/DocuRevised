//! File dialogs: native in the app, a fake in tests. Moved out of `app.rs`.

use std::path::PathBuf;

/// Asks the user for a file. The real app uses native dialogs; tests use a fake.
pub trait FilePicker {
    fn pick_open(&mut self) -> Option<PathBuf>;
    fn pick_save(&mut self, suggested_name: &str) -> Option<PathBuf>;
    /// Where to write an exported PDF; `None` cancels.
    fn pick_pdf(&mut self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }
    /// Where to write an exported Excel workbook; `None` cancels.
    fn pick_xlsx_save(&mut self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }
    /// Where to write an exported Word file; `None` cancels.
    fn pick_docx_save(&mut self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }
    /// Where to write exported plain text; `None` cancels.
    fn pick_text_save(&mut self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }
    /// Where to export Markdown (P13-S4); `None` cancels.
    fn pick_markdown_save(&mut self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }
    /// The folder to export LaTeX into (P13); `None` cancels.
    fn pick_latex_save(&mut self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }
    /// A workbook or CSV file to link a table to (P12-S3); `None` cancels.
    fn pick_data(&mut self) -> Option<PathBuf> {
        None
    }
    /// The Word document to import (P12-S1); `None` cancels.
    fn pick_docx(&mut self) -> Option<PathBuf> {
        None
    }
    /// The HTML template to import (P12-S5); `None` cancels.
    fn pick_html(&mut self) -> Option<PathBuf> {
        None
    }
    /// The Excel workbook to import; `None` cancels.
    fn pick_xlsx(&mut self) -> Option<PathBuf> {
        None
    }
    /// A picture to insert (P9-S3); `None` cancels.
    fn pick_image(&mut self) -> Option<PathBuf> {
        None
    }
    /// A template to start from (P9-S9); `None` cancels.
    fn pick_template(&mut self) -> Option<PathBuf> {
        None
    }
    /// Where to save a template (P9-S9); `None` cancels.
    fn pick_template_save(&mut self, _suggested_name: &str) -> Option<PathBuf> {
        None
    }
}

/// Native file dialogs.
pub struct NativePicker;

impl FilePicker for NativePicker {
    fn pick_open(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Ledger document", &["ldg"]).pick_file()
    }

    fn pick_save(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Ledger document", &["ldg"]).set_file_name(suggested_name).save_file()
    }

    fn pick_pdf(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(suggested_name).save_file()
    }

    fn pick_text_save(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Text", &["txt"]).set_file_name(suggested_name).save_file()
    }

    fn pick_markdown_save(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Markdown", &["md"]).set_file_name(suggested_name).save_file()
    }

    fn pick_latex_save(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_title("Name of the folder for the LaTeX files").set_file_name(suggested_name).save_file()
    }

    fn pick_xlsx_save(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Excel workbook", &["xlsx"]).set_file_name(suggested_name).save_file()
    }

    fn pick_docx_save(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Word document", &["docx"]).set_file_name(suggested_name).save_file()
    }

    fn pick_data(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Excel or CSV", &["xlsx", "xlsm", "xls", "ods", "csv", "tsv", "txt"]).pick_file()
    }

    fn pick_docx(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Word document", &["docx"]).pick_file()
    }

    fn pick_html(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("HTML template", &["html", "htm"]).pick_file()
    }

    fn pick_xlsx(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Excel workbook", &["xlsx", "xlsm", "xls", "ods"]).pick_file()
    }

    fn pick_image(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg", "svg"]).pick_file()
    }

    fn pick_template(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Ledger template", &["ldgt"]).pick_file()
    }

    fn pick_template_save(&mut self, suggested_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Ledger template", &["ldgt"]).set_file_name(suggested_name).save_file()
    }
}
