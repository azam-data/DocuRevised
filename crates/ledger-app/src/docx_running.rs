//! Running header and footer of the Word export, as in the PDF (P4-S3): header text
//! on the left at the top; footer text on the left and "Page x of y" on the right.
//! The page numbers are Word fields (PAGE, NUMPAGES), so Word fills them in.

use docx_rs::{
    Docx, FieldCharType, Footer, Header, InstrNUMPAGES, InstrPAGE, InstrText, Paragraph, Run, Tab, TabValueType,
};
use ledger_model::HeaderFooter;

/// 9 pt, as in the PDF.
const HALF_PT: usize = 18;
const GREY: &str = "5A5A5A";

fn run(text: &str) -> Run {
    Run::new().add_text(text).size(HALF_PT).color(GREY)
}

/// A field run: begin, instruction, separate, a placeholder Word replaces, end.
fn field(instr: InstrText) -> Run {
    Run::new()
        .size(HALF_PT)
        .color(GREY)
        .add_field_char(FieldCharType::Begin, true)
        .add_instr_text(instr)
        .add_field_char(FieldCharType::Separate, false)
        .add_text("1")
        .add_field_char(FieldCharType::End, false)
}

fn footer(r: &HeaderFooter, text_w: i32) -> Footer {
    let mut p = Paragraph::new().add_tab(Tab::new().val(TabValueType::Right).pos(text_w.max(0) as usize));
    if !r.footer.trim().is_empty() {
        p = p.add_run(run(&r.footer));
    }
    if r.page_numbers {
        p = p
            .add_run(run("").add_tab())
            .add_run(run("Page "))
            .add_run(field(InstrText::PAGE(InstrPAGE::new())))
            .add_run(run(" of "))
            .add_run(field(InstrText::NUMPAGES(InstrNUMPAGES::new())));
    }
    Footer::new().add_paragraph(p)
}

/// `d` with the document's running header and footer. `text_w` is the text width in
/// twips, where the page number is right aligned. Nothing is added when none is set.
pub fn add_running(mut d: Docx, r: &HeaderFooter, text_w: i32) -> Docx {
    let has_header = !r.header.trim().is_empty();
    let has_footer = !r.footer.trim().is_empty() || r.page_numbers;
    if has_header {
        d = d.header(Header::new().add_paragraph(Paragraph::new().add_run(run(&r.header))));
    }
    if has_footer {
        d = d.footer(footer(r, text_w));
    }
    if has_header && r.first_page_different {
        // The first page gets its own (empty) header; it needs its own footer too,
        // or Word shows none there.
        d = d.first_header(Header::new());
        if has_footer {
            d = d.first_footer(footer(r, text_w));
        }
    }
    d
}
