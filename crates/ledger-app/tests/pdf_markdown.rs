//! P10-S3 (D9): with the Markdown text layer on, `pdftotext` reads the PDF as
//! Markdown, `report.md` is attached, and the tag tree and pages are unchanged.
use std::path::Path;
use std::process::Command;

use ledger_app::export::export_pdf_with;
use ledger_app::session::Session;
use ledger_layout::PdfSettings;
use ledger_model::{Block, BlockKind, ListItem, ListKind, Paragraph, Run, TextStyle, sample};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

fn have_poppler() -> bool {
    let ok = Command::new("pdftotext").arg("-v").output().is_ok();
    assert!(ok || std::env::var_os("CI").is_none(), "poppler-utils is not installed (CI needs it)");
    ok
}

fn run(program: &str, args: &[&str], pdf: &Path, after: &[&str]) -> String {
    let out = Command::new(program).args(args).arg(pdf).args(after).output().expect("poppler runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The extracted text as a Markdown reader would be given it: indentation
/// gone, and no blank lines inside a table.
fn as_markdown(text: &str) -> String {
    let mut out = String::new();
    let mut table = false;
    for line in text.lines().map(str::trim) {
        if table && line.is_empty() {
            continue;
        }
        if table && !line.starts_with('|') {
            out.push('\n');
        }
        table = line.starts_with('|');
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn document() -> ledger_model::Document {
    let mut doc = sample::document();
    let push = |doc: &mut ledger_model::Document, para: Paragraph| {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para } });
    };
    let mut bold = Paragraph::plain("");
    bold.runs = vec![
        Run::Text { text: "Some words before ".into(), style: TextStyle::default() },
        Run::Text { text: "bold words".into(), style: TextStyle { bold: true, ..Default::default() } },
        Run::Text { text: " and after it.".into(), style: TextStyle::default() },
    ];
    push(&mut doc, bold);
    let mut item = Paragraph::plain("A bulleted item");
    item.list = Some(ListItem::new(ListKind::Bullet));
    push(&mut doc, item);
    doc
}

#[test]
fn text_from_the_pdf_reads_as_markdown() {
    let s = Session::with_document(document());
    let dir = tempfile::tempdir().unwrap();
    let (off, on) = (dir.path().join("off.pdf"), dir.path().join("on.pdf"));
    let base = PdfSettings { archive: true, ..Default::default() };
    export_pdf_with(&s, &off, &base).unwrap();
    export_pdf_with(&s, &on, &PdfSettings { markdown: true, ..base.clone() }).unwrap();
    export_pdf_with(&s, &dir.path().join("ua.pdf"), &PdfSettings { markdown: true, accessible: true, ..Default::default() }).unwrap();
    if !have_poppler() {
        return;
    }
    assert!(run("pdfdetach", &["-list"], &on, &[]).contains("report.md"));
    assert!(!run("pdfdetach", &["-list"], &off, &[]).contains("report.md"));
    // Screen readers and the tags see no difference.
    // Screen readers and the tags see the same, but for the bullet drawn as a shape.
    let tree = |pdf: &Path| {
        let text = run("pdfinfo", &["-struct-text"], pdf, &[]);
        let text = text.replace("      Span (inline):\n         /Placement /Block\n        \"•\"\n", "");
        // Words split into two pieces (around a mark) read the same.
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        lines.join("\n").replace("\"\n\"", "")
    };
    assert_eq!(tree(&off), tree(&on));

    let md = as_markdown(&run("pdftotext", &["-layout"], &on, &["-"]));
    let events: Vec<Event> = Parser::new_ext(&md, Options::ENABLE_TABLES).collect();
    let text_of = |end: fn(&TagEnd) -> bool| {
        let (mut out, mut current) = (Vec::new(), String::new());
        for e in &events {
            match e {
                Event::Text(t) => current.push_str(t),
                Event::End(t) if end(t) => out.push(current.trim().to_string()),
                Event::Start(_) => current.clear(),
                _ => {}
            }
        }
        out
    };
    let headings = text_of(|t| matches!(t, TagEnd::Heading(_)));
    assert_eq!(headings, ["Deposits", "Rates and maturity"], "{md}");
    assert!(events.iter().any(|e| matches!(e, Event::Start(Tag::Strong))), "{md}");
    assert!(md.contains("before **bold words** and after"), "{md}");
    assert!(text_of(|t| matches!(t, TagEnd::Item)).iter().any(|i| i == "A bulleted item"), "{md}");
    let tables = events.iter().filter(|e| matches!(e, Event::Start(Tag::Table(_)))).count();
    let want = s.doc.blocks.iter().filter(|b| matches!(b.kind, BlockKind::Table { .. })).count();
    assert_eq!(tables, want, "{md}");
    let cells = text_of(|t| matches!(t, TagEnd::TableCell));
    for c in ["Branch", "1,23,45,678.90", "Sylhet", "Savings", "4,52,310.25", "Up to 1 month"] {
        assert!(cells.iter().any(|x| x == c), "{c} not a cell in\n{md}");
    }
}
