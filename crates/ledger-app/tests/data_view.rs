//! P11-S10: data tables, their tabs and the data view. Made-up figures.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::more_actions::More;
use ledger_app::{Action, FilePicker, LedgerApp, Session};
use ledger_calc::show;
use ledger_model::{Document, Rgb, TableId};

fn set(s: &mut Session, t: TableId, r: usize, c: usize, text: &str) {
    let table = &s.doc.tables[&t];
    let (row, col) = (table.rows[r], table.columns[c].id);
    s.set_cell_text(t, row, col, text);
}

fn shown(s: &Session, t: TableId, r: usize, c: usize) -> String {
    let table = &s.doc.tables[&t];
    show::cell_shown(s.calc(), table, table.rows[r], table.columns[c].id)
}

#[test]
fn a_data_table_calculates_is_placed_and_says_who_uses_it() {
    let mut s = Session::with_document(Document::new("Data"));
    let rates = s.new_data_table().unwrap();
    let sums = s.new_data_table().unwrap();
    assert!(!s.is_placed(rates) && s.doc.blocks.is_empty());
    assert!(s.rename_table(rates, "Rates"));
    set(&mut s, rates, 1, 0, "7");
    set(&mut s, sums, 1, 0, "=Rates!A2*3");
    assert_eq!(shown(&s, sums, 1, 0), "21");
    assert_eq!(s.users_of(rates), ["formulas in Data2"]);
    assert_eq!(s.users_of(sums), Vec::<String>::new());

    assert_eq!(s.tabs(), [rates, sums]);
    assert!(s.move_tab(sums, false));
    assert!(s.color_tab(sums, Some(Rgb(1, 2, 3))));
    assert_eq!(s.tabs(), [sums, rates]);

    let block = s.place_table(rates, None).unwrap();
    assert_eq!(s.block_of_table(rates), Some(block));
    assert!(s.place_table(rates, None).is_none());
    s.undo();
    assert!(!s.is_placed(rates));

    let path = std::env::temp_dir().join(format!("ledger-data-{}.ldg", std::process::id()));
    ledger_io::save(&s.doc, &path).unwrap();
    let back = ledger_io::open(&path).unwrap().doc;
    assert!(back.tables == s.doc.tables && back.tab_order == s.doc.tab_order && back.tab_colors == s.doc.tab_colors);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(ledger_io::backup_path(&path));

    assert!(s.delete_table(rates));
    s.undo();
    assert_eq!(shown(&s, sums, 1, 0), "21");
}

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _suggested: &str) -> Option<std::path::PathBuf> {
        None
    }
}

#[test]
fn the_data_view_adds_a_table_and_places_it_on_the_page() {
    let app = LedgerApp::new(Session::with_document(Document::new("Data")), Box::new(NoPicker));
    let mut h = Harness::builder()
        .with_size([1100.0, 700.0])
        .build_ui_state(|ui, app: &mut LedgerApp| app.show(ui), app);
    let ctx = h.ctx.clone();
    h.state_mut().run(&ctx, Action::More(More::DataView));
    h.run();
    h.get_by_label("+ New table").click();
    h.run();
    h.get_by_label("Data1 (data only)");
    h.get_by_label("Sheet cell A1");
    h.get_by_label("Place on page").click();
    h.run();
    h.get_by_label("Data1 (on page)");
    h.get_by_label("Close data view").click();
    h.run();
    assert!(h.query_by_label("Sheet cell A1").is_none());
}
