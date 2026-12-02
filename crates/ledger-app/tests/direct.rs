//! P9-S10: direct text and paragraph formatting on top of the styles.
use std::io::Read;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::format_ui::Direct;
use ledger_app::more_actions::More;
use ledger_app::{Action, FilePicker, LedgerApp, Session, export};
use ledger_model::direct::Case;
use ledger_model::{Block, BlockKind, DocPos, DocRange, Document, FontFamily, ParaFormat, Paragraph, Rgb, Run, Script};

const FIRST: &str = "Liquidity stayed steady this month.";

fn doc() -> Document {
    let mut doc = Document::new("t");
    for t in [FIRST, "Advances held their level."] {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(t) } });
    }
    doc
}

fn range(s: &Session, a: (usize, usize), b: (usize, usize)) -> DocRange {
    DocRange::new(DocPos::new(s.doc.blocks[a.0].id, a.1), DocPos::new(s.doc.blocks[b.0].id, b.1))
}

fn para(s: &Session, i: usize) -> &Paragraph {
    match &s.doc.blocks[i].kind {
        BlockKind::Paragraph { para } => para,
        _ => panic!(),
    }
}

#[test]
fn letters_and_paragraphs_take_direct_formatting_and_clear_returns_to_the_style() {
    let mut s = Session::with_document(doc());
    let r = range(&s, (0, 0), (0, 9)); // "Liquidity"
    assert!(s.restyle(r, &|st| {
        st.font = Some(FontFamily::Sans);
        st.half_pt = Some(28);
        st.color = Some(Rgb(192, 0, 0));
        st.highlight = Some(Rgb(255, 240, 80));
        st.strike = true;
    }));
    assert!(s.restyle(range(&s, (1, 0), (1, 8)), &|st| st.script = Some(Script::Super)));
    assert!(s.para_format(range(&s, (0, 3), (1, 2)), &|f| {
        f.line_pct = Some(150);
        f.before_pt = Some(12);
        f.indent_mm = Some(10);
        f.first_mm = Some(5);
        f.shading = Some(Rgb(242, 242, 242));
        f.border = true;
    }));
    assert_eq!(para(&s, 1).format.line_pct, Some(150), "every paragraph the range touches");
    let src = ledger_layout::typst_source(&s.doc, s.calc());
    for want in ["font: \"Source Sans 3\"", "size: 14pt", "fill: rgb(\"#C00000\")", "highlight(fill: rgb(\"#FFF050\"))", "#strike[", "#super[", "above: 12pt", "#pad(left: 10mm)", "first-line-indent: (amount: 5mm, all: true)", "stroke: 0.5pt"] {
        assert!(src.contains(want), "{want} missing");
    }
    let dir = std::env::temp_dir().join(format!("ledger-direct-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    export::export_pdf(&s, &dir.join("d.pdf")).expect("Typst takes the formatting");
    export::export_docx(&s, &dir.join("d.docx")).unwrap();
    let mut xml = String::new();
    zip::ZipArchive::new(std::fs::File::open(dir.join("d.docx")).unwrap()).unwrap().by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    for want in ["w:strike", "w:color w:val=\"C00000\"", "w:sz w:val=\"28\"", "Source Sans 3", "w:vertAlign w:val=\"superscript\"", "w:line=\"360\"", "w:before=\"240\""] {
        assert!(xml.contains(want), "Word: {want} missing");
    }
    let _ = std::fs::remove_dir_all(dir);

    // Clear formatting over both paragraphs: one step back to the styles.
    assert!(s.clear_format(range(&s, (0, 0), (1, 26))));
    assert!(para(&s, 0).runs.iter().all(|r| matches!(r, Run::Text { style, .. } if *style == Default::default())));
    assert_eq!(para(&s, 0).format, ParaFormat::default());
    s.undo();
    assert_eq!(para(&s, 1).format.line_pct, Some(150));
}

#[test]
fn change_case_keeps_the_length() {
    let mut s = Session::with_document(doc());
    assert!(s.change_case(range(&s, (0, 0), (0, 16)), Case::Upper));
    assert!(ledger_model::captions::plain_text(para(&s, 0)).starts_with("LIQUIDITY STAYED steady"));
    assert!(s.change_case(range(&s, (0, 0), (0, 35)), Case::Title));
    assert_eq!(ledger_model::captions::plain_text(para(&s, 0)), "Liquidity Stayed Steady This Month.");
    assert!(s.change_case(range(&s, (0, 0), (0, 35)), Case::Lower));
    assert_eq!(ledger_model::captions::plain_text(para(&s, 0)), "liquidity stayed steady this month.");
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
fn grow_and_the_format_painter_on_the_page() {
    let app = LedgerApp::new(Session::with_document(doc()), Box::new(NoPicker));
    let mut h = Harness::builder().with_size([1400.0, 900.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.state_mut().preview.open = true;
    h.step();
    let end = Instant::now() + Duration::from_secs(60);
    while h.state().preview.page_count() == 0 {
        assert!(Instant::now() < end, "no pages");
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
    let pos = h.get_by_label(FIRST).rect().left_center() + egui::vec2(12.0, 0.0);
    h.event(egui::Event::PointerMoved(pos));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.step();
    }
    let ctx = h.ctx.clone();
    let sel = |h: &Harness<'_, LedgerApp>, b: usize, a: usize, e: usize| {
        let id = h.state().session.doc.blocks[b].id;
        DocRange::new(DocPos::new(id, a), DocPos::new(id, e))
    };
    let first = sel(&h, 0, 0, 9);
    h.state_mut().preview.set_selection(Some(first));
    h.state_mut().run(&ctx, Action::More(More::Direct(Direct::Grow)));
    h.state_mut().run(&ctx, Action::More(More::Direct(Direct::Grow)));
    h.step();
    let size = |h: &Harness<'_, LedgerApp>, b: usize| match &h.state().session.doc.blocks[b].kind {
        BlockKind::Paragraph { para } => match &para.runs[0] {
            Run::Text { style, .. } => style.half_pt,
            _ => None,
        },
        _ => None,
    };
    assert_eq!(size(&h, 0), Some(28), "11 pt grows to 12, then 14 pt");
    let caret = sel(&h, 0, 2, 2);
    h.state_mut().preview.set_selection(Some(caret));
    h.state_mut().run(&ctx, Action::More(More::Direct(Direct::CopyFormat)));
    let second = sel(&h, 1, 0, 8);
    h.state_mut().preview.set_selection(Some(second));
    h.state_mut().run(&ctx, Action::More(More::Direct(Direct::PasteFormat)));
    h.step();
    assert_eq!(size(&h, 1), Some(28), "the painter copied the look");
}
