//! Write the sample document as a PDF: `cargo run -p ledger-layout --example sample_pdf -- out.pdf`
//! (for checking `pdftotext -layout` by hand, P10-S1).
use ledger_calc::Calc;
use ledger_layout::{Compiler, pdf_attachments, typst_source};
use ledger_model::sample;

fn main() {
    let path = std::env::args().nth(1).expect("output path");
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let source = typst_source(&doc, &calc) + &pdf_attachments(&doc, &calc);
    let pdf = Compiler::new().pdf(&source).expect("compiles");
    std::fs::write(path, pdf).unwrap();
}
