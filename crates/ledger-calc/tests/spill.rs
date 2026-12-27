//! P11-S4 (decision D8): results that fill cells, `A1#`, OFFSET and INDIRECT,
//! and functions of today's date. All figures are made up.

use ledger_calc::{Calc, Value, show};
use ledger_model::formula::{from_a1, to_a1};
use ledger_model::*;

struct Doc {
    doc: Document,
    calc: Calc,
}

impl Doc {
    fn new() -> Self {
        let doc = Document::default();
        let calc = Calc::new(&doc);
        Self { doc, calc }
    }

    fn table(&mut self, name: &str, rows: usize, cols: usize) -> TableId {
        let id = self.doc.ids.table();
        let t = Table {
            id,
            name: name.into(),
            kind: TableKind::Computational,
            rows: (0..rows).map(|_| self.doc.ids.row()).collect(),
            columns: (0..cols).map(|_| Column::new(self.doc.ids.col())).collect(),
            header_rows: 0,
            style: TableStyle::default(),
            merges: vec![],
            cells: Default::default(),
        };
        let block = self.doc.ids.block();
        self.apply(Command::AddTable { index: self.doc.blocks.len(), block, table: t });
        id
    }

    fn apply(&mut self, c: Command) {
        c.apply(&mut self.doc).unwrap();
        self.calc.sync(&self.doc);
        // Whatever the edits before, a file opened again shows the same.
        assert_eq!(self.calc.values(), Calc::new(&self.doc).values());
    }

    fn at(&self, t: TableId, a1: &str) -> (RowId, ColId) {
        let t = &self.doc.tables[&t];
        let col = (a1.as_bytes()[0] - b'A') as usize;
        (t.rows[a1[1..].parse::<usize>().unwrap() - 1], t.columns[col].id)
    }

    fn set(&mut self, t: TableId, a1: &str, text: &str) {
        self.set_as(t, a1, text, None);
    }

    fn set_as(&mut self, table: TableId, a1: &str, text: &str, format: Option<&str>) {
        let (row, col) = self.at(table, a1);
        let input = match text {
            "" => CellInput::Blank,
            f if f.starts_with('=') => CellInput::Formula(from_a1(&self.doc, table, f)),
            s => s.parse().map(CellInput::Number).unwrap_or_else(|_| CellInput::Text(s.into())),
        };
        let cell = Cell { format: format.map(String::from), ..Cell::new(input) };
        self.apply(Command::SetCell { table, row, col, cell: (!cell.is_empty()).then_some(cell) });
    }

    /// What the cells of `A1:A3` show, down each column in turn.
    fn shows(&self, t: TableId, range: &str) -> Vec<String> {
        let (a, b) = range.split_once(':').unwrap_or((range, range));
        let row = |s: &str| s[1..].parse::<usize>().unwrap();
        let mut out = vec![];
        for c in a.as_bytes()[0]..=b.as_bytes()[0] {
            for r in row(a)..=row(b) {
                let (row, col) = self.at(t, &format!("{}{r}", c as char));
                out.push(show::cell_shown(&self.calc, &self.doc.tables[&t], row, col));
            }
        }
        out
    }

    fn note(&self, t: TableId, a1: &str) -> String {
        let (row, col) = self.at(t, a1);
        match self.calc.value(t, row, col) {
            Some(Value::Error(e)) => e.message.clone(),
            v => panic!("{a1}: expected an error, got {v:?}"),
        }
    }
}

/// `A1:A5` = 5, 3, 9, 1, 7 in a table of 8 rows and 4 columns.
fn list() -> (Doc, TableId) {
    let mut d = Doc::new();
    let t = d.table("Rates", 8, 4);
    for (i, n) in ["5", "3", "9", "1", "7"].iter().enumerate() {
        d.set(t, &format!("A{}", i + 1), n);
    }
    (d, t)
}

#[test]
fn a_result_fills_blank_cells_and_leaves_them_blank_in_the_document() {
    let (mut d, t) = list();
    d.set(t, "B1", "=SORT(A1:A5)");
    assert_eq!(d.shows(t, "B1:B6"), ["1", "3", "5", "7", "9", ""]);
    let (row, col) = d.at(t, "B3");
    assert!(d.doc.tables[&t].cell(row, col).is_none());
    let (r1, c1) = d.at(t, "B1");
    assert_eq!(d.calc.filled_from(t, row, col).map(|a| (a.row, a.col)), Some((r1, c1)));
    // Other formulas read the filled cells, and see them change.
    d.set(t, "C1", "=SUM(B2:B5)");
    d.set(t, "C2", "=B5*2");
    d.set(t, "A4", "20");
    assert_eq!(d.shows(t, "B1:C2"), ["3", "5", "41", "40"]);
    d.set(t, "B1", "");
    assert_eq!(d.shows(t, "B1:C2"), ["", "", "0", "0"]);
}

#[test]
fn a_cell_in_the_way_gives_spill_and_says_which() {
    let (mut d, t) = list();
    d.set(t, "B1", "=SORT(A1:A5)");
    d.set(t, "C1", "=SUM(B1#)");
    d.set(t, "B4", "note");
    assert_eq!(d.shows(t, "B1:B5"), ["#SPILL!", "", "", "note", ""]);
    assert_eq!(d.shows(t, "C1"), ["#SPILL!"]);
    let want = "the result does not fit in the blank cells here (below, B4 is in use; to the right, C1 is in use)";
    assert_eq!(d.note(t, "B1"), want);
    assert_eq!(d.note(t, "C1"), want);
    d.set(t, "B4", "");
    assert_eq!(d.shows(t, "B1:C1"), ["1", "25"]);
}

#[test]
fn a_result_stays_inside_the_table() {
    let (mut d, t) = list();
    d.set(t, "C5", "=SORT(A1:A5)");
    assert_eq!(d.shows(t, "C5:C8"), ["#SPILL!", "", "", ""]);
    assert!(d.note(t, "C5").contains("below, the table ends; to the right, the table ends"));
    d.set(t, "C5", "=SEQUENCE(1,3)");
    assert_eq!(d.shows(t, "C5:D5"), ["#SPILL!", ""]);
    d.set(t, "C5", "=SEQUENCE(4,2)");
    assert_eq!(d.shows(t, "C5:D8"), ["1", "3", "5", "7", "2", "4", "6", "8"]);
    // A new row gives room again.
    d.set(t, "C5", "=SORT(A1:A5)");
    let row = d.doc.ids.row();
    d.apply(Command::InsertRow { table: t, at: 8, row, cells: vec![] });
    assert_eq!(d.shows(t, "C5:C9"), ["1", "3", "5", "7", "9"]);
}

#[test]
fn a_list_stops_at_the_total_row_but_a_total_row_can_fill_itself() {
    let (mut d, t) = list();
    d.set(t, "B4", "=SORT(A1:A5)");
    assert_eq!(d.shows(t, "B4:B8"), ["1", "3", "5", "7", "9"]);
    let style = TableStyle { total_row: true, ..d.doc.tables[&t].style.clone() };
    d.apply(Command::SetTableStyle { id: t, style });
    assert_eq!(d.shows(t, "B4:B8"), ["#SPILL!", "", "", "", ""]);
    assert!(d.note(t, "B4").contains("below, the total row is in the way"));
    d.set(t, "B4", "");
    d.set(t, "B8", "=SEQUENCE(1,3)");
    assert_eq!(d.shows(t, "B8:D8"), ["1", "2", "3"]);
}

#[test]
fn two_results_that_want_the_same_cells_do_not_depend_on_the_order_of_typing() {
    let (mut d, t) = list();
    d.set(t, "B3", "=SEQUENCE(1,2)");
    d.set(t, "C1", "=SEQUENCE(4)"); // `apply` compares with a fresh start
    d.set(t, "B3", "");
    assert_eq!(d.shows(t, "C1:C4"), ["1", "2", "3", "4"]);
}

#[test]
fn rounding_and_format_follow_the_formula_cell() {
    let (mut d, t) = list();
    d.set_as(t, "B1", "=A1:A3/7*1000", Some("#,##0.0"));
    assert_eq!(d.shows(t, "B1:B3"), ["714.3", "428.6", "1,285.7"]);
    d.set(t, "C1", "=SUM(B1#)");
    assert_eq!(d.shows(t, "C1"), ["2428.6"]);
    // A filled cell's own format is used to show it.
    d.set_as(t, "B3", "", Some("0.00"));
    assert_eq!(d.shows(t, "B1:B3"), ["714.3", "428.6", "1285.70"]);
}

#[test]
fn the_hash_reference_is_kept_by_id_and_grows_with_the_result() {
    let (mut d, t) = list();
    d.set(t, "B1", "=FILTER(A1:A5,A1:A5>4)");
    let u = d.table("Totals", 2, 2);
    d.set(u, "A1", "=SUM(Rates!B1#)");
    d.set(u, "B1", "=ROWS(Rates!B1#)");
    assert_eq!(d.shows(u, "A1:B1"), ["21", "3"]);
    d.set(t, "A2", "6");
    assert_eq!(d.shows(u, "A1:B1"), ["27", "4"]);
    // The formula cell moves: the reference goes with it.
    let row = d.doc.ids.row();
    d.apply(Command::InsertRow { table: t, at: 0, row, cells: vec![] });
    assert_eq!(d.shows(u, "A1:B1"), ["27", "4"]);
    let (r, c) = d.at(u, "A1");
    let CellInput::Formula(f) = &d.doc.tables[&u].cell(r, c).unwrap().input else { panic!() };
    assert_eq!(to_a1(&d.doc, u, f), "=SUM(Rates!B2#)");
    d.set(u, "A2", "=SUM(Rates!A2#)");
    assert_eq!(d.shows(u, "A2"), ["#REF!"]);
}

#[test]
fn indirect_reads_table_names_as_shown_and_follows_changes() {
    let (mut d, t) = list();
    let u = d.table("Totals", 4, 2);
    d.set(u, "A1", "=SUM(INDIRECT(\"rates!A1:A\"&B1))");
    d.set(u, "B1", "2");
    d.set(u, "A2", "=INDIRECT(\"B1\")");
    d.set(u, "A3", "=INDIRECT(\"Prices!A3\")");
    d.set(u, "A4", "=INDIRECT(\"Rates!R3C1\",FALSE)");
    assert_eq!(d.shows(u, "A1:A4"), ["8", "2", "#REF!", "9"]);
    // The text stays as it is when a row is added above; what it names changes.
    let row = d.doc.ids.row();
    d.apply(Command::InsertRow { table: t, at: 0, row, cells: vec![] });
    assert_eq!(d.shows(u, "A1"), ["5"]);
    d.apply(Command::RenameTable { id: t, name: "Prices".into() });
    assert_eq!(d.shows(u, "A1:A3"), ["#REF!", "2", "3"]);
}

#[test]
fn offset_and_indirect_past_the_edge_are_ref_not_zero() {
    let (mut d, t) = list();
    let u = d.table("Totals", 3, 3);
    for (f, want) in [
        ("=OFFSET(Rates!A1,2,0)", "9"),
        ("=OFFSET(Rates!A1,7,3)", "0"), // the last cell, blank
        ("=OFFSET(Rates!A1,8,0)", "#REF!"),
        ("=OFFSET(Rates!A1,0,4)", "#REF!"),
        ("=OFFSET(Rates!A1,-1,0)", "#REF!"),
        ("=SUM(OFFSET(Rates!A2,,,99,1))", "20"),
        ("=SUMIF(OFFSET(Rates!A1,0,0,5),\">4\")", "21"),
        ("=OFFSET(OFFSET(Rates!A1,4,0),4,0)", "#REF!"),
        ("=INDIRECT(\"Rates!D8\")", "0"),
        ("=INDIRECT(\"Rates!A9\")", "#REF!"),
        ("=INDIRECT(\"'Rates'!E1\")", "#REF!"),
        ("=INDIRECT(\"D1\")", "#REF!"),
        ("=SUM(INDIRECT(\"Rates!A4:A99\"))", "8"),
        ("=ROWS(INDIRECT(\"Rates!A1:A5\"))", "5"),
        ("=IFERROR(INDIRECT(\"Rates!A9\"),\"none\")", "none"),
    ] {
        d.set(u, "A1", f);
        assert_eq!(d.shows(u, "A1"), [want], "{f}");
        d.set_as(u, "A1", f, Some("0.0"));
        let want = want.parse::<f64>().map_or(want.to_string(), |n| format!("{n:.1}"));
        assert_eq!(d.shows(u, "A1"), [want], "{f} with fixed decimals");
    }
    d.set(t, "A1", "");
}

#[test]
fn today_is_the_report_date_or_this_computers_date() {
    let mut d = Doc::new();
    let t = d.table("Dates", 3, 2);
    d.set(t, "A1", "=TODAY( )");
    d.set(t, "A2", "=NOW()-TODAY()");
    let now: f64 = d.shows(t, "A2")[0].parse().unwrap();
    assert!((0.0..1.0).contains(&now), "{now}");
    let days: f64 = d.shows(t, "A1")[0].parse().unwrap();
    assert!(days > 46000.0, "{days}");
    d.doc.meta.report_date = Some("2026-01-31".into());
    d.set(t, "B1", "=SEQUENCE(3,1,TODAY())");
    assert_eq!(d.shows(t, "A1:B3"), ["46053", "0", "", "46053", "46054", "46055"]);
}

#[test]
fn formulatext_shows_what_was_typed() {
    let (mut d, t) = list();
    let u = d.table("Totals", 4, 2);
    d.set_as(t, "B1", "=OFFSET(A1,2,0)", Some("0.00"));
    d.set(u, "A1", "=FORMULATEXT(Rates!B1)");
    d.set(u, "A2", "=FORMULATEXT(Rates!A1)");
    assert_eq!(d.shows(u, "A1:A2"), ["=OFFSET(A1,2,0)", "#N/A"]);
    d.set(t, "B1", "=INDIRECT(\"A1\")");
    assert_eq!(d.shows(u, "A1"), ["=INDIRECT(\"A1\")"]);
}
