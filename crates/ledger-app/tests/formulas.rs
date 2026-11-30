//! P3-S2: formula editing. Error notes and Show formulas on the session, then
//! pointing at cells and the formula bar through the real window. Made-up figures.

use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::table_edit::edit_text;
use ledger_app::{FilePicker, LedgerApp, Session};
use ledger_model::{BlockKind, CellInput, Document, TableId, sample};

fn table(doc: &Document, name: &str) -> TableId {
    doc.tables.values().find(|t| t.name == name).unwrap().id
}

/// What the user typed in cell (r, c), formulas as A1 text.
fn typed(s: &Session, id: TableId, r: usize, c: usize) -> String {
    let t = &s.doc.tables[&id];
    t.cell_at(r, c)
        .map(|c| edit_text(&s.doc, id, &c.input))
        .unwrap_or_default()
}

fn shown(s: &Session, id: TableId, r: usize, c: usize) -> String {
    let t = &s.doc.tables[&id];
    let (row, col) = (t.rows[r], t.columns[c].id);
    let input = t
        .cell(row, col)
        .map(|c| c.input.clone())
        .unwrap_or(CellInput::Blank);
    s.cell_text(t, row, col, &input)
}

fn set(s: &mut Session, id: TableId, r: usize, c: usize, text: &str) {
    let t = &s.doc.tables[&id];
    let (row, col) = (t.rows[r], t.columns[c].id);
    assert!(s.set_cell_text(id, row, col, text));
}

fn note(s: &Session, id: TableId, r: usize, c: usize) -> Option<String> {
    let t = &s.doc.tables[&id];
    s.error_note(id, t.rows[r], t.columns[c].id)
}

// ---- Session ----------------------------------------------------------

#[test]
fn errors_name_their_cell_and_reason() {
    let mut s = Session::with_document(sample::document());
    let rates = table(&s.doc, "Rates");
    // F6 divides by a blank cell; Deposits C4 picks the error up from Rates.
    set(&mut s, rates, 5, 5, "=B2/D6");
    assert_eq!(shown(&s, rates, 5, 5), "#DIV/0!");
    let own = note(&s, rates, 5, 5).unwrap();
    assert!(own.starts_with("#DIV/0! in this cell: "), "{own}");
    let deposits = table(&s.doc, "Deposits");
    set(&mut s, deposits, 3, 2, "=Rates!F6*2");
    assert!(
        note(&s, deposits, 3, 2)
            .unwrap()
            .starts_with("#DIV/0! from Rates!F6: ")
    );
    assert_eq!(note(&s, rates, 1, 1), None, "a number has no note");

    // A cycle, an unknown function, and a deleted row.
    set(&mut s, rates, 5, 3, "=F6+D6");
    assert!(note(&s, rates, 5, 3).unwrap().starts_with("#CYCLE!"));
    set(&mut s, rates, 5, 4, "=NOSUCH(1)");
    assert!(note(&s, rates, 5, 4).unwrap().starts_with("#NAME?"));
    set(&mut s, deposits, 3, 2, "=Rates!B2");
    let row = s.doc.tables[&rates].rows[1];
    assert!(s.delete_rows(rates, &[row]));
    assert_eq!(shown(&s, deposits, 3, 2), "#REF!");
    assert!(note(&s, deposits, 3, 2).unwrap().starts_with("#REF!"));
}

#[test]
fn show_formulas_shows_the_typed_text() {
    let mut s = Session::with_document(sample::document());
    let rates = table(&s.doc, "Rates");
    assert_eq!(shown(&s, rates, 5, 1), "10,97,141.55");
    s.show_formulas = true;
    assert_eq!(shown(&s, rates, 5, 1), "=SUM(B2:B5)");
    assert_eq!(
        shown(&s, rates, 1, 1),
        "4,52,310.25",
        "numbers keep their format"
    );
    s.show_formulas = false;
    assert_eq!(shown(&s, rates, 5, 1), "10,97,141.55");
}

// ---- Window -----------------------------------------------------------

struct NoFiles;

impl FilePicker for NoFiles {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<std::path::PathBuf> {
        None
    }
}

fn harness() -> Harness<'static, LedgerApp> {
    let app = LedgerApp::new(
        Session::with_document(sample::document()),
        Box::new(NoFiles),
    );
    let mut h = Harness::builder()
        .with_size([1000.0, 2400.0])
        .build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    h.run();
    h
}

/// Click cell `name` (`B2`) of table `t`, with Shift if asked. Cell names repeat
/// across tables, so count the tables drawn before `t` that have such a cell.
fn click(h: &mut Harness<'_, LedgerApp>, t: &str, name: &str, shift: bool) {
    let doc = &h.state().session.doc;
    let col = name.chars().next().unwrap() as usize - 'A' as usize;
    let row: usize = name[1..].parse::<usize>().unwrap() - 1;
    let target = table(doc, t);
    let i = doc
        .blocks
        .iter()
        .filter_map(|b| {
            if let BlockKind::Table { table } = b.kind {
                doc.tables.get(&table)
            } else {
                None
            }
        })
        .take_while(|x| x.id != target)
        .filter(|x| x.rows.len() > row && x.columns.len() > col)
        .count();
    let label = format!("Cell {name}");
    let node = h.query_all_by_label(&label).nth(i).unwrap();
    node.click_modifiers(if shift {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    });
    h.run();
}

fn typ(h: &mut Harness<'_, LedgerApp>, text: &str) {
    h.event(Event::Text(text.into()));
    h.run();
}

fn key(h: &mut Harness<'_, LedgerApp>, k: Key) {
    h.key_press_modifiers(Modifiers::NONE, k);
    h.run();
}

fn editor_text(h: &Harness<'_, LedgerApp>) -> String {
    h.state()
        .editor
        .grid
        .as_ref()
        .and_then(|g| g.editing.as_ref())
        .map(|e| e.text.clone())
        .unwrap_or_default()
}

#[test]
fn clicking_cells_while_typing_a_formula_inserts_references() {
    let mut h = harness();
    let (rates, deposits) = (
        table(&h.state().session.doc, "Rates"),
        table(&h.state().session.doc, "Deposits"),
    );
    // Rates F6 is blank. Type "=SUM(" and click a Deposits cell (another table).
    click(&mut h, "Rates", "F6", false);
    typ(&mut h, "=SUM(");
    click(&mut h, "Deposits", "B2", false);
    assert_eq!(editor_text(&h), "=SUM(Deposits!B2");
    // Another click replaces the reference; Shift+click makes it a range.
    click(&mut h, "Deposits", "B3", false);
    assert_eq!(editor_text(&h), "=SUM(Deposits!B3");
    click(&mut h, "Deposits", "B2", true);
    assert_eq!(editor_text(&h), "=SUM(Deposits!B2:B3");
    // Typing goes on in the cell; then a same-table reference.
    typ(&mut h, ")+");
    click(&mut h, "Rates", "B2", false);
    assert_eq!(editor_text(&h), "=SUM(Deposits!B2:B3)+B2");
    key(&mut h, Key::Enter);
    let s = &h.state().session;
    assert_eq!(typed(s, rates, 5, 5), "=SUM(Deposits!B2:B3)+B2");
    assert!(!shown(s, rates, 5, 5).is_empty() && !shown(s, rates, 5, 5).starts_with('#'));

    // After an operand a click leaves the formula: it is stored and the clicked cell selected.
    // Pointing also works into a table drawn after the one being edited.
    click(&mut h, "Deposits", "C4", false);
    typ(&mut h, "=Rates!B6+");
    click(&mut h, "Rates", "B3", false);
    assert_eq!(editor_text(&h), "=Rates!B6+Rates!B3");
    typ(&mut h, "*2");
    click(&mut h, "Rates", "B2", false);
    assert!(
        h.state()
            .editor
            .grid
            .as_ref()
            .is_some_and(|g| g.table == rates && g.editing.is_none())
    );
    assert_eq!(
        typed(&h.state().session, deposits, 3, 2),
        "=Rates!B6+Rates!B3*2"
    );
}

#[test]
fn the_formula_bar_shows_and_edits_the_selected_cell() {
    let mut h = harness();
    let rates = table(&h.state().session.doc, "Rates");
    click(&mut h, "Rates", "B6", false);
    let value = h.get_by_label("Formula bar").value();
    assert_eq!(value.as_deref(), Some("=SUM(B2:B5)"));
    assert!(
        h.query_by_label("Rates!B6").is_some(),
        "the cell's name beside the bar"
    );

    // Click into the bar on blank F6, type with a pointed reference, Enter stores it.
    click(&mut h, "Rates", "F6", false);
    h.get_by_label("Formula bar").click();
    h.run();
    typ(&mut h, "=B6*");
    click(&mut h, "Rates", "C2", false);
    assert_eq!(editor_text(&h), "=B6*C2");
    key(&mut h, Key::Enter);
    assert_eq!(typed(&h.state().session, rates, 5, 5), "=B6*C2");
    assert!(
        h.state()
            .editor
            .grid
            .as_ref()
            .is_some_and(|g| g.editing.is_none())
    );

    // Escape in the bar cancels.
    click(&mut h, "Rates", "A2", false);
    h.get_by_label("Formula bar").click();
    h.run();
    typ(&mut h, "xyz");
    key(&mut h, Key::Escape);
    assert_eq!(typed(&h.state().session, rates, 1, 0), "Savings");
}

#[test]
fn view_menu_toggles_show_formulas() {
    let mut h = harness();
    h.get_by_label("View").click();
    h.run();
    h.get_by_label("Show formulas").click();
    h.run();
    assert!(h.state().session.show_formulas);
    h.get_by_label("View").click();
    h.run();
    h.get_by_label("Show formulas").click();
    h.run();
    assert!(!h.state().session.show_formulas);
}
