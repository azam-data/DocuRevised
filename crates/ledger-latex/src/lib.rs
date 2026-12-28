//! The document as a folder XeLaTeX compiles (P13, D6): `report.tex`, the
//! fonts and pictures it uses, and a README. Text, styles and page setup map
//! to standard packages; every value is the text Ledger shows.

mod blocks;
mod escape;
mod pages;
mod preamble;
mod figures;
mod tables;
mod text;

use std::fmt::Write as _;
use std::path::Path;

use ledger_calc::Calc;
use ledger_model::{BlockKind, Document};

pub use escape::escape;

pub struct Latex {
    /// `report.tex`.
    pub tex: String,
    /// Every other file, by its path inside the folder.
    pub files: Vec<(String, Vec<u8>)>,
}

/// A number with at most two decimals and no trailing zeros.
pub(crate) fn num(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

const README: &str = "Exported by Ledger.\n\n\
Compile in this folder with XeLaTeX (LuaLaTeX also works). Run it twice so that\n\
contents, references and page counts are right:\n\n\
    xelatex report.tex\n    xelatex report.tex\n\n\
The fonts are in fonts/ under the SIL Open Font License.\n";

/// `report.tex` and the figures it includes; `calc` must be synced with `doc`.
fn build(doc: &Document, calc: &Calc) -> (String, Vec<(String, Vec<u8>)>) {
    let compiler = ledger_layout::Compiler::new();
    let drawn = figures::draw(doc, calc, &compiler);
    let cx = text::Ctx {
        doc,
        calc,
        labels: ledger_model::captions::caption_labels(doc),
        tables: figures::measure(doc, calc),
        figures: drawn.paths,
    };
    let markers = ledger_model::lists::markers(doc);
    let mut out = String::from("% Made by Ledger. Compile twice with XeLaTeX: xelatex report.tex\n\\documentclass{article}\n");
    out.push_str(&pages::geometry(&doc.page));
    out.push_str(&preamble::preamble(&doc.styles));
    out.push_str("\\newcommand{\\ledgerlink}[1]{\\textcolor[HTML]{1F4E9C}{\\uline{#1}}}\n");
    let _ = writeln!(out, "\n\\begin{{document}}\n\\RaggedRight\n\\{}", preamble::style_command(ledger_model::NORMAL));
    out.push_str(&pages::page_style(&doc.page, doc, 0, true));
    let mut lists = blocks::Lists::default();
    let mut page = doc.page.clone();
    let mut section = 0;
    for b in &doc.blocks {
        if let BlockKind::SectionBreak { page: next, restart_at } = &b.kind {
            lists.close(&mut out);
            section += 1;
            let _ = write!(out, "\n% block {}: section break\n", b.id.0);
            out.push_str(&pages::new_section(next, &page));
            out.push_str(&pages::page_style(next, doc, section, false));
            if let Some(n) = restart_at {
                let _ = writeln!(out, "\\setcounter{{page}}{{{n}}}");
            }
            page = (**next).clone();
            continue;
        }
        blocks::block(&cx, b, &markers, &mut lists, &mut out);
    }
    lists.close(&mut out);
    let _ = write!(out, "\n\\label{{{}}}\n\\end{{document}}\n", pages::END_LABEL);
    (out, drawn.files)
}

/// `report.tex` alone.
pub fn source(doc: &Document, calc: &Calc) -> String {
    build(doc, calc).0
}

/// The whole export.
pub fn export(doc: &Document, calc: &Calc) -> Latex {
    let mut files: Vec<(String, Vec<u8>)> = ledger_layout::font_files().into_iter().map(|(n, b)| (format!("fonts/{n}"), b)).collect();
    files.push(("README.txt".into(), README.as_bytes().to_vec()));
    for (name, media) in &doc.media {
        if !name.ends_with(".svg") {
            files.push((format!("media/{name}"), media.0.to_vec()));
        }
    }
    let (tex, figures) = build(doc, calc);
    files.extend(figures);
    Latex { tex, files }
}

/// Writes the export into `dir`, which is made if needed. Returns the files written.
pub fn write(latex: &Latex, dir: &Path) -> Result<usize, String> {
    let fail = |p: &Path, e: std::io::Error| format!("Could not write {}: {e}", p.display());
    let all = latex.files.iter().map(|(n, b)| (n.as_str(), b.as_slice())).chain([("report.tex", latex.tex.as_bytes())]);
    let mut count = 0;
    for (name, bytes) in all {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| fail(parent, e))?;
        }
        std::fs::write(&path, bytes).map_err(|e| fail(&path, e))?;
        count += 1;
    }
    Ok(count)
}
