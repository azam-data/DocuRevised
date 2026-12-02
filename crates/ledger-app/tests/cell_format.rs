//! P9-S12: cell formatting buttons: number steps, fill, edge lines, painter.
use std::io::Read;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::cell_format::{EdgeSet, NumStep};
use ledger_app::cells_ui::CellCmd;
use ledger_app::more_actions::More;
use ledger_app::{Action, FilePicker, LedgerApp, Session, export};
use ledger_model::{Edge, LineStyle, Rgb, Table, sample};

fn deposits(s: &Session) -> Table {
    s.doc.tables.values().find(|t| t.name == "Deposits").expect("sample table").clone()
}

fn zip_text(path: &std::path::Path, name: &str) -> String {
    let mut s = String::new();
    zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap().by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn buttons_format_fill_and_line_cells_everywhere() {
    let mut s = Session::with_document(sample::document());
    let t = deposits(&s);
    let (rows, cols) = (t.rows[1..3].to_vec(), vec![t.columns[1].id]);
    let shown = |s: &Session, r: usize| {
        let t = deposits(s);
        let cell = t.cell(t.rows[r], t.columns[1].id).unwrap().clone();
        ledger_app::number_format::shown(s.calc(), &t, t.rows[r], t.columns[1].id, &cell.input)
    };
    assert!(s.number_step(t.id, &rows, &cols, NumStep::Currency));
    assert!(shown(&s, 1).starts_with("৳ "), "{}", shown(&s, 1));
    assert!(s.number_step(t.id, &rows, &cols, NumStep::FewerDecimals));
    assert!(s.number_step(t.id, &rows, &cols, NumStep::FewerDecimals));
    assert!(!shown(&s, 1).contains('.'), "{}", shown(&s, 1));
    assert!(s.number_step(t.id, &rows, &cols, NumStep::Lakh));
    assert!(shown(&s, 1).contains(",23,45,"), "lakh grouping: {}", shown(&s, 1));

    // Fill and lines: a total underline (single top, double bottom) on the total row.
    let total = vec![*t.rows.last().unwrap()];
    let all_cols: Vec<_> = t.columns.iter().map(|c| c.id).collect();
    assert!(s.set_cell_fill(t.id, &rows, &cols, Some(Rgb(221, 235, 247))));
    assert!(s.set_cell_borders(t.id, &total, &all_cols, EdgeSet::Top, Edge::THIN));
    let double = Edge { style: LineStyle::Double, eighths: 4, color: Rgb(0, 0, 0) };
    assert!(s.set_cell_borders(t.id, &total, &all_cols, EdgeSet::Bottom, double));
    let dashed = Edge { style: LineStyle::Dashed, eighths: 12, color: Rgb(192, 0, 0) };
    assert!(s.set_cell_borders(t.id, &rows, &all_cols, EdgeSet::Outside, dashed));
    let t2 = deposits(&s);
    let first = t2.cell(t2.rows[1], t2.columns[0].id).unwrap();
    assert_eq!((first.borders.top, first.borders.left, first.borders.right), (Some(dashed), Some(dashed), None));

    let src = ledger_layout::typst_source(&s.doc, s.calc());
    for want in ["fill: rgb(\"#DDEBF7\")", "bottom: (paint: rgb(\"#000000\"), thickness: 0.5pt)", "(bottom: 0.5pt + rgb(\"#000000\"))", "dash: \"dashed\""] {
        assert!(src.contains(want), "{want} missing");
    }
    let dir = std::env::temp_dir().join(format!("ledger-cells-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    export::export_pdf(&s, &dir.join("c.pdf")).expect("cell looks compile");
    export::export_docx(&s, &dir.join("c.docx")).unwrap();
    let xml = zip_text(&dir.join("c.docx"), "word/document.xml");
    for want in ["w:fill=\"DDEBF7\"", "w:val=\"double\"", "w:val=\"dashed\""] {
        assert!(xml.contains(want), "Word: {want} missing");
    }
    export::export_xlsx(&s, &dir.join("c.xlsx")).unwrap();
    let styles = zip_text(&dir.join("c.xlsx"), "xl/styles.xml");
    for want in ["FFDDEBF7", "style=\"double\"", "style=\"mediumDashed\"", "৳"] {
        assert!(styles.contains(want), "Excel: {want} missing");
    }
    ledger_io::save(&s.doc, &dir.join("c.ldg")).unwrap();
    assert_eq!(ledger_io::open(&dir.join("c.ldg")).unwrap().doc.tables, s.doc.tables);
    let _ = std::fs::remove_dir_all(dir);

    // The painter carries format, fill and lines; undo takes one step back.
    let look = s.cell_look(t.id, t.rows[1], t.columns[1].id).unwrap();
    assert!(s.paste_cell_look(t.id, &[t.rows[1]], &[t.columns[2].id], &look));
    assert_eq!(s.cell_look(t.id, t.rows[1], t.columns[2].id).unwrap(), look);
    s.undo();
    assert_ne!(s.cell_look(t.id, t.rows[1], t.columns[2].id).unwrap(), look);
    assert!(s.set_cell_borders(t.id, &rows, &all_cols, EdgeSet::None, Edge::THIN));
    assert!(deposits(&s).cell(t.rows[1], t.columns[0].id).unwrap().borders.is_empty());
}

struct NoFiles;
impl FilePicker for NoFiles {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

#[test]
fn table_design_buttons_and_fill_dialog() {
    let app = LedgerApp::new(Session::with_document(sample::document()), Box::new(NoFiles));
    let mut h = Harness::builder().with_size([1400.0, 800.0]).build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    h.query_all_by_label("Cell B2").next().unwrap().click();
    h.run();
    let ctx = h.ctx.clone();
    let run = |h: &mut Harness<'_, LedgerApp>, c: CellCmd| {
        h.state_mut().run(&ctx, Action::More(More::Cell(c)));
        h.run();
    };
    run(&mut h, CellCmd::Num(NumStep::Percent));
    let t = deposits(&h.state().session);
    let cell = |h: &Harness<'_, LedgerApp>| deposits(&h.state().session).cell(t.rows[1], t.columns[1].id).unwrap().clone();
    assert_eq!(cell(&h).format.as_deref(), Some("0%"));
    run(&mut h, CellCmd::FillDialog);
    h.get_by_label("Colour FFF2CC").click();
    h.run();
    assert_eq!(cell(&h).fill, Some(Rgb(255, 242, 204)));
    run(&mut h, CellCmd::Edges(EdgeSet::Bottom));
    assert_eq!(cell(&h).borders.bottom, Some(Edge::THIN));
}
