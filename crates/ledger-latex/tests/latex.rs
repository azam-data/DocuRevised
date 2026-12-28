use ledger_calc::Calc;
use ledger_model::{
    Block, BlockKind, CaptionKind, Document, ListItem, ListKind, PageSetup, Paragraph, Run, TextStyle,
};

fn synced(doc: &Document) -> Calc {
    Calc::new(doc)
}

fn push(doc: &mut Document, kind: BlockKind) -> ledger_model::BlockId {
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind });
    id
}

/// Text, styles, lists, notes, references and two sections.
fn stress() -> Document {
    let mut d = Document::new("Stress {report} & more");
    d.page.running.header = "{title}".into();
    d.page.running.page_numbers = true;
    d.page.running.first_page_different = true;
    d.page.watermark = "DRAFT".into();
    push(&mut d, BlockKind::Contents { contents: ledger_model::ContentsKind::Headings });
    push(&mut d, BlockKind::Contents { contents: ledger_model::ContentsKind::Tables });
    let h = push(&mut d, BlockKind::Heading { level: 1, para: Paragraph::plain("Costs & [fees] 100% #1") });
    let nasty = r#"a\b {c} $5 & #7 50% x_y ~ ^ -- --- '' `` "q" << >> [1] * ৳ 10"#;
    push(&mut d, BlockKind::Paragraph { para: Paragraph::plain(nasty) });
    let mut styles = vec![];
    for (i, word) in ["bold", "italic", "under", "strike", "high", "red", "big", "sans", "up", "down"].iter().enumerate() {
        let mut s = TextStyle::default();
        match i {
            0 => s.bold = true,
            1 => s.italic = true,
            2 => s.underline = true,
            3 => s.strike = true,
            4 => s.highlight = Some(ledger_model::Rgb(255, 255, 0)),
            5 => s.color = Some(ledger_model::Rgb(200, 0, 0)),
            6 => s.half_pt = Some(32),
            7 => s.font = Some(ledger_model::FontFamily::Sans),
            8 => s.script = Some(ledger_model::Script::Super),
            _ => s.script = Some(ledger_model::Script::Sub),
        }
        styles.push(Run::Text { text: format!("{word} "), style: s });
    }
    styles.push(Run::Note { text: "A note with 5% & more.".into() });
    styles.push(Run::Ref { block: h, page: false });
    styles.push(Run::Ref { block: h, page: true });
    push(&mut d, BlockKind::Paragraph { para: Paragraph { runs: styles, ..Paragraph::default() } });
    for (level, kind) in [(0, ListKind::Bullet), (2, ListKind::Number), (1, ListKind::Number), (0, ListKind::Number)] {
        let para = Paragraph { list: Some(ListItem { level, ..ListItem::new(kind) }), ..Paragraph::plain("item [x]") };
        push(&mut d, BlockKind::Paragraph { para });
    }
    for style in ["Title", "Subtitle", "Quote", "Note"] {
        push(&mut d, BlockKind::Paragraph { para: Paragraph { style: Some(style.into()), ..Paragraph::plain(style) } });
    }
    let mut boxed = Paragraph::plain("Shaded, centred and justified");
    boxed.align = ledger_model::Alignment::Center;
    boxed.format.shading = Some(ledger_model::Rgb(230, 230, 230));
    boxed.format.border = true;
    boxed.format.before_pt = Some(6);
    push(&mut d, BlockKind::Paragraph { para: boxed });
    let cap = push(&mut d, BlockKind::Paragraph { para: Paragraph { caption: Some(CaptionKind::Table), ..Paragraph::plain("Fees") } });
    push(&mut d, BlockKind::Paragraph { para: Paragraph { runs: vec![Run::Ref { block: cap, page: false }], ..Paragraph::default() } });
    let landscape = PageSetup { landscape: true, ..d.page.clone() };
    push(&mut d, BlockKind::SectionBreak { page: Box::new(landscape), restart_at: Some(1) });
    push(&mut d, BlockKind::Heading { level: 2, para: Paragraph::plain("Wide part") });
    d
}

#[test]
fn text_is_escaped_and_structure_maps_to_latex() {
    let d = stress();
    let tex = ledger_latex::source(&d, &synced(&d));
    for want in [
        r"a\textbackslash{}b \{c\} \$5 \& \#7 50\% x\_y \textasciitilde{} \textasciicircum{} -{}- -{}-{}- '{}'",
        r"\tableofcontents",
        r"\listoftables",
        r"\begin{itemize}",
        r"\begin{enumerate}",
        r"\captionof{table}[Fees]{Fees}",
        r"Table~\ref{b",
        r"\footnote{A note with 5\% \& more.}",
        r"\pageref{b",
        r"\newgeometry{layoutwidth=297mm, layoutheight=210mm",
        r"\renewcommand{\lwatermark}{DRAFT}",
        r"\fancyhead[L]",
        r"\thispagestyle{ledgerfirst}",
        r"\begin{lsTitlepar}",
    ] {
        assert!(tex.contains(want), "missing {want}\n{tex}");
    }
}

#[test]
fn the_export_is_a_folder_with_fonts() {
    let doc = ledger_model::sample::document();
    let out = ledger_latex::export(&doc, &synced(&doc));
    let names: Vec<&str> = out.files.iter().map(|(n, _)| n.as_str()).collect();
    for f in ["README.txt", "fonts/LibertinusSerif-Regular.otf", "fonts/LibertinusSerif-BoldItalic.otf", "fonts/SourceSans3-It.ttf"] {
        assert!(names.contains(&f), "{f} not in {names:?}");
    }
    assert_eq!(names.iter().filter(|n| n.starts_with("fonts/Libertinus")).count(), 4);
}

/// Compiles the export with XeLaTeX. Needs TeX Live: set `LEDGER_XELATEX=1`
/// (CI does, P13-S3).
pub fn compile(doc: &Document, name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("LEDGER_XELATEX")?;
    let dir = std::env::temp_dir().join(format!("ledger-latex-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ledger_latex::write(&ledger_latex::export(doc, &synced(doc)), &dir).unwrap();
    for _ in 0..2 {
        let run = std::process::Command::new("xelatex")
            .args(["-interaction=nonstopmode", "-halt-on-error", "report.tex"])
            .current_dir(&dir)
            .output()
            .expect("xelatex");
        let log = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success(), "{name}: {}", &log[log.len().saturating_sub(3000)..]);
    }
    Some(dir)
}

#[test]
fn xelatex_compiles_the_export() {
    for (name, doc) in [("sample", ledger_model::sample::document()), ("stress", stress())] {
        if let Some(dir) = compile(&doc, name) {
            println!("{}", dir.display());
        }
    }
}
