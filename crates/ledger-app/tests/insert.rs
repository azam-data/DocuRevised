//! P9-S11: hyperlinks, symbols and shapes.
use std::io::Read;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::more_actions::More;
use ledger_app::{Action, FilePicker, LedgerApp, Session, export};
use ledger_model::links::Link;
use ledger_model::{Block, BlockKind, DocPos, DocRange, Document, Paragraph, Run, ShapeKind, ShapeSpec};

const FIRST: &str = "See the board pack for details.";

fn doc() -> Document {
    let mut doc = Document::new("t");
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Heading { level: 1, para: Paragraph::plain("Liquidity") } });
    for t in [FIRST, "Advances held their level."] {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(t) } });
    }
    doc
}

fn range(s: &Session, b: usize, a: usize, e: usize) -> DocRange {
    let id = s.doc.blocks[b].id;
    DocRange::new(DocPos::new(id, a), DocPos::new(id, e))
}

fn runs(s: &Session, b: usize) -> Vec<Run> {
    match &s.doc.blocks[b].kind {
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => para.runs.clone(),
        _ => vec![],
    }
}

fn zip_text(path: &std::path::Path, name: &str) -> String {
    let mut s = String::new();
    zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap().by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn temp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ledger-insert-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn links_go_to_the_web_files_and_headings_in_pdf_and_word() {
    let mut s = Session::with_document(doc());
    let heading = s.doc.blocks[0].id;
    assert!(s.set_link(range(&s, 1, 8, 18), Link::parse("www.example.com/pack")));
    assert!(s.set_link(range(&s, 2, 0, 8), Some(Link::Heading(heading))));
    let at = s.insert_link(DocPos::new(s.doc.blocks[1].id, 31), " (file)", Link::parse(r"C:\Packs\May.pdf").unwrap()).unwrap();
    assert_eq!(at.offset, 38);
    assert_eq!(s.doc.links.len(), 3);

    // The caret inside a link finds all of it.
    let (r, l) = s.link_at(DocPos::new(s.doc.blocks[1].id, 12)).unwrap();
    assert_eq!((r.anchor.offset, r.focus.offset), (8, 18));
    assert_eq!(l.url().unwrap(), "https://www.example.com/pack");

    let src = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(src.contains("#ledger-link(\"https://www.example.com/pack\")[#\"board pack\"]"), "{src}");
    assert!(src.contains(&format!("#ledger-goto(<b{}>)[#\"Advances\"]", heading.0)));
    assert!(src.contains("ledger-link(\"file:///C:/Packs/May.pdf\")"));

    let dir = temp("links");
    export::export_pdf(&s, &dir.join("l.pdf")).expect("links compile");
    let pdf = std::fs::read(dir.join("l.pdf")).unwrap();
    let has = |n: &[u8]| pdf.windows(n.len()).any(|w| w == n);
    assert!(has(b"/URI") && has(b"example.com/pack"), "web link in the PDF");
    export::export_docx(&s, &dir.join("l.docx")).unwrap();
    let xml = zip_text(&dir.join("l.docx"), "word/document.xml");
    assert!(xml.contains(&format!("w:anchor=\"_Ref{}\"", heading.0)), "heading link");
    assert!(xml.matches("<w:hyperlink").count() == 3, "{xml}");
    let rels = zip_text(&dir.join("l.docx"), "word/_rels/document.xml.rels");
    assert!(rels.contains("https://www.example.com/pack") && rels.contains("TargetMode=\"External\""), "{rels}");
    let text = ledger_layout::plain_text(&s.doc, s.calc());
    assert!(text.contains("See the board pack for details. (file)"));

    // Saved and opened again.
    ledger_io::save(&s.doc, &dir.join("l.ldg")).unwrap();
    let back = ledger_io::open(&dir.join("l.ldg")).unwrap().doc;
    assert_eq!(back.links, s.doc.links);
    let _ = std::fs::remove_dir_all(dir);

    // Remove the link at a caret; clear formatting keeps links; undo brings it back.
    assert!(s.restyle(range(&s, 1, 0, 31), &|st| st.bold = true));
    assert!(s.clear_format(range(&s, 1, 0, 31)));
    assert!(runs(&s, 1).iter().any(|r| matches!(r, Run::Text { style, .. } if style.link.is_some())));
    let r = s.link_at(DocPos::new(s.doc.blocks[1].id, 10)).unwrap().0;
    assert!(s.set_link(r, None));
    assert!(s.link_at(DocPos::new(s.doc.blocks[1].id, 10)).is_none());
    s.undo();
    assert!(s.link_at(DocPos::new(s.doc.blocks[1].id, 10)).is_some());
}

#[test]
fn copied_links_keep_their_target_in_another_document() {
    let mut a = Session::with_document(doc());
    a.set_link(range(&a, 1, 8, 18), Link::parse("https://example.com"));
    let frag = a.copy_range(range(&a, 1, 0, 31)).unwrap();
    let mut b = Session::with_document(doc());
    // The other document already uses link 1 for something else.
    b.set_link(range(&b, 2, 0, 8), Link::parse("https://other.example"));
    let at = DocPos::new(b.doc.blocks[2].id, 26);
    b.paste(at, &frag).unwrap();
    let (_, l) = b.link_at(DocPos::new(b.doc.blocks[2].id, 26 + 10)).unwrap();
    assert_eq!(l, Link::Web("https://example.com".into()));
    assert_eq!(b.doc.links.len(), 2);
    let html = ledger_app::clipboard::html(&a.doc, a.calc(), &frag);
    assert!(html.contains("<a href=\"https://example.com\">board pack</a>"), "{html}");
}

#[test]
fn symbols_type_at_the_caret_and_print() {
    let mut s = Session::with_document(doc());
    for c in ledger_app::symbols::all().map(|(c, _)| c) {
        let at = DocPos::new(s.doc.blocks[2].id, 0);
        s.insert_text(DocRange::caret(at), &c.to_string()).unwrap();
    }
    let Run::Text { text, .. } = &runs(&s, 2)[0] else { panic!() };
    assert!(text.starts_with('◆') && text.contains('৳') && text.ends_with("Advances held their level."));
    // A selection is replaced.
    let at = s.insert_text(range(&s, 1, 0, 3), "৳").unwrap();
    assert_eq!(at.offset, 1);
    let dir = temp("sym");
    export::export_pdf(&s, &dir.join("s.pdf")).expect("symbols compile");
    let pdf = std::fs::read(dir.join("s.pdf")).unwrap();
    assert!(pdf.windows(16).any(|w| w == b"NotoSansBengali-"), "the Taka sign's font is embedded");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn shapes_draw_in_typst_word_and_the_file() {
    let mut s = Session::with_document(doc());
    let mut after = Some(s.doc.blocks[1].id);
    for k in ShapeKind::ALL {
        let spec = ShapeSpec { text: format!("{} text", k.name()), ..ShapeSpec::new(k) };
        after = s.insert_shape(after, spec);
    }
    let id = after.unwrap();
    let mut spec = s.shape_of_block(id).unwrap().clone();
    spec.width_pct = 60;
    spec.fill = None;
    assert!(s.set_shape(id, spec));
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    assert!(src.contains("ledger-shape(\"callout\", 60, 20mm, none, rgb(\"#1F3864\"), \"Callout text\")"), "{src}");
    let dir = temp("shape");
    export::export_pdf(&s, &dir.join("s.pdf")).expect("shapes compile");
    export::export_docx(&s, &dir.join("s.docx")).unwrap();
    let names: Vec<String> = zip::ZipArchive::new(std::fs::File::open(dir.join("s.docx")).unwrap()).unwrap().file_names().map(|n| n.unwrap().to_string()).collect();
    assert!(names.iter().filter(|n| n.starts_with("word/media/")).count() >= 5, "{names:?}");
    ledger_io::save(&s.doc, &dir.join("s.ldg")).unwrap();
    let back = ledger_io::open(&dir.join("s.ldg")).unwrap().doc;
    assert_eq!(back.blocks, s.doc.blocks);
    assert!(zip_text(&dir.join("s.ldg"), "manifest.json").contains("\"minimum_reader_version\": 4"));
    let _ = std::fs::remove_dir_all(dir);
    s.undo();
    assert_eq!(s.shape_of_block(id).unwrap().width_pct, 100);
}

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

#[test]
fn link_symbol_and_shape_dialogs_on_the_page() {
    let app = LedgerApp::new(Session::with_document(doc()), Box::new(NoPicker));
    let mut h = Harness::builder().with_size([1400.0, 900.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.state_mut().set_page_mode(true);
    h.step();
    let end = Instant::now() + Duration::from_secs(60);
    while h.state().preview.page_count() == 0 {
        assert!(Instant::now() < end, "no pages");
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
    let ctx = h.ctx.clone();
    let sel = range(&h.state().session, 1, 8, 18);
    h.state_mut().preview.set_selection(Some(sel));
    h.state_mut().run(&ctx, Action::More(More::Link));
    h.step();
    h.step();
    h.get_by_label("Address").focus();
    h.step();
    h.get_by_label("Address").type_text("www.example.com");
    h.step();
    h.step();
    h.get_by_label("OK").click();
    h.step();
    h.step();
    assert!(h.state().session.link_at(sel.focus).is_some(), "linked from the dialog");

    let caret = range(&h.state().session, 2, 0, 0);
    h.state_mut().preview.set_selection(Some(caret));
    h.state_mut().run(&ctx, Action::More(More::Symbol));
    h.step();
    h.step();
    h.get_by_label("Symbol Taka").click();
    h.step();
    h.step();
    h.get_by_label("Close").click();
    h.step();
    let Run::Text { text, .. } = &runs(&h.state().session, 2)[0] else { panic!() };
    assert!(text.starts_with('৳'), "{text}");

    h.state_mut().run(&ctx, Action::More(More::Shape(ShapeKind::Callout)));
    h.step();
    h.step();
    h.get_by_label("Text").focus();
    h.step();
    h.get_by_label("Text").type_text("Approved");
    h.step();
    h.step();
    h.get_by_label("OK").click();
    h.step();
    let shape = h.state().session.doc.blocks.iter().find_map(|b| match &b.kind {
        BlockKind::Shape { shape } => Some(shape.clone()),
        _ => None,
    });
    assert_eq!(shape.map(|s| (s.kind, s.text)), Some((ShapeKind::Callout, "Approved".to_string())));
}
