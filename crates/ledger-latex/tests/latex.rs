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

/// Compiles the export with XeLaTeX, twice; fails on any error, overfull box
/// or unresolved reference. Needs TeX Live and poppler: set `LEDGER_XELATEX=1`
/// (the `latex` job of CI does, P13-S3).
fn compile(doc: &Document, name: &str) -> Option<std::path::PathBuf> {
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
        assert!(run.status.success(), "{name}: {}", log.lines().rev().take(40).collect::<Vec<_>>().join("\n"));
    }
    let log = String::from_utf8_lossy(&std::fs::read(dir.join("report.log")).unwrap()).into_owned();
    for bad in ["Overfull", "undefined references", "Reference `", "Missing character"] {
        assert!(!log.contains(bad), "{name}: {bad}\n{log}");
    }
    Some(dir)
}

/// The lines of `pdftotext -layout`, without spaces.
fn pdf_lines(pdf: &std::path::Path) -> Vec<String> {
    let run = std::process::Command::new("pdftotext").args(["-layout"]).arg(pdf).arg("-").output().expect("pdftotext");
    assert!(run.status.success(), "pdftotext {}", pdf.display());
    String::from_utf8_lossy(&run.stdout).lines().map(squash).collect()
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().replace('\u{2019}', "'")
}

/// Every table row reads on one line, cells in order.
fn assert_rows(doc: &Document, lines: &[String], what: &str) {
    let calc = synced(doc);
    for t in doc.tables.values().filter(|t| calc.prints_table(t.id)) {
        if !doc.blocks.iter().any(|b| matches!(b.kind, BlockKind::Table { table } if table == t.id)) {
            continue;
        }
        for row in t.rows.iter().filter(|r| calc.prints_row(t.id, **r)) {
            let cells: Vec<String> =
                t.columns.iter().map(|c| squash(&ledger_calc::show::cell_shown(&calc, t, *row, c.id))).filter(|s| !s.is_empty()).collect();
            let found = lines.iter().any(|line| {
                let mut rest = line.as_str();
                cells.iter().all(|c| rest.find(c.as_str()).map(|i| rest = &rest[i + c.len()..]).is_some())
            });
            assert!(found, "{what}: table {} has no line with {cells:?}\n{}", t.name, lines.join("\n"));
        }
    }
}

/// Table rows read the same from the LaTeX PDF as from Ledger's own.
fn compile_and_compare(doc: &Document, name: &str) {
    let Some(dir) = compile(doc, name) else { return };
    assert_rows(doc, &pdf_lines(&dir.join("report.pdf")), "LaTeX PDF");
    let calc = synced(doc);
    let pdf = ledger_layout::Compiler::new()
        .pdf_with(&ledger_layout::typst_source(doc, &calc), &ledger_layout::Assets::of_media(doc))
        .expect("Typst compiles");
    std::fs::write(dir.join("ledger.pdf"), pdf).unwrap();
    assert_rows(doc, &pdf_lines(&dir.join("ledger.pdf")), "Ledger PDF");
}

#[test]
fn xelatex_compiles_the_sample_and_stress_documents() {
    for (name, doc) in [("sample", ledger_model::sample::document()), ("stress", stress()), ("tables", tables_stress())] {
        compile_and_compare(&doc, name);
    }
}

/// Merged headers, totals, lines and fills, a chart, a shape and two columns.
fn tables_stress() -> Document {
    use ledger_model::{Cell, CellBorders, CellInput, Column, ColumnItem, Edge, LineStyle, Merge, Table, TableKind};
    let mut d = ledger_model::sample::document();
    let id = d.ids.table();
    let cols: Vec<Column> = (0..4).map(|_| Column::new(d.ids.col())).collect();
    let rows: Vec<_> = (0..80).map(|_| d.ids.row()).collect();
    let mut cells = std::collections::BTreeMap::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, col) in cols.iter().enumerate() {
            let input = match (r, c) {
                (0, 1) => CellInput::Text("Outflow & more 100%".into()),
                (0, _) => CellInput::Blank,
                (_, 0) => CellInput::Text(format!("Item_{r} [x]")),
                _ => CellInput::Number((r * 1000 + c) as f64),
            };
            cells.insert((*row, col.id), Cell::new(input));
        }
    }
    let edge = Edge { style: LineStyle::Double, eighths: 6, color: ledger_model::Rgb(200, 0, 0) };
    let cell = cells.get_mut(&(rows[3], cols[2].id)).unwrap();
    cell.borders = CellBorders { bottom: Some(edge), left: Some(Edge { style: LineStyle::Dashed, ..edge }), ..CellBorders::default() };
    cell.fill = Some(ledger_model::Rgb(255, 230, 150));
    let merges = vec![Merge { row: rows[0], col: cols[1].id, span: 3 }];
    let mut t = Table { id, name: "Flows".into(), kind: TableKind::Computational, rows, columns: cols, header_rows: 1, style: Default::default(), merges, cells };
    t.style.total_row = true;
    t.style.total_col = true;
    t.style.unit = Some("figures in taka".into());
    let block = d.ids.block();
    d.tables.insert(id, t);
    d.blocks.push(Block { id: block, kind: BlockKind::Table { table: id } });
    let shape = ledger_model::ShapeSpec {
        kind: ledger_model::ShapeKind::Callout,
        width_pct: 60,
        height_mm: 20,
        fill: Some(ledger_model::Rgb(220, 230, 250)),
        outline: Some(ledger_model::Rgb(30, 60, 120)),
        text: "Note this".into(),
        align: ledger_model::Alignment::Center,
    };
    push(&mut d, BlockKind::Shape { shape });
    let chart = *d.charts.keys().next().unwrap();
    push(&mut d, BlockKind::Columns { left: Some(ColumnItem::Chart(chart)), right: Some(ColumnItem::Chart(chart)) });
    d
}

#[test]
fn tables_become_longtblr_with_measured_widths() {
    let d = tables_stress();
    let out = ledger_latex::export(&d, &synced(&d));
    for want in [r"\begin{longtblr}", "rowhead = 1", "wd=", r"\SetCell[c=3]{halign=c", "figures in taka", r"\includegraphics[width=1\linewidth]{figures/"] {
        assert!(out.tex.contains(want), "missing {want}\n{}", out.tex);
    }
    let figures: Vec<_> = out.files.iter().filter(|(n, _)| n.starts_with("figures/")).collect();
    assert_eq!(figures.len(), 4, "sample chart, shape and two halves");
    assert!(figures.iter().all(|(_, b)| b.starts_with(b"%PDF")));
}

