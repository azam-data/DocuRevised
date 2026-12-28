//! Carrying a calculation over an edit gives what a new calculation gives
//! (P15-S2): random edits, row and column changes, filters and undo on tables
//! that refer to each other. Made-up figures.

use ledger_calc::Calc;
use ledger_model::formula::from_a1;
use ledger_model::*;

/// A small repeatable number stream.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

const FORMULAS: &[&str] = &[
    "=SUM(A1:A4)",
    "=B2*2+C1",
    "=SUM(T1!A1:B5)",
    "=T2!B2/T3!C3",
    "=AVERAGE(T3!A1:C3)",
    "=SUBTOTAL(109,A1:A5)",
    "=ROW()+COLUMN()",
    "=INDIRECT(\"T1!B2\")",
    "=IF(T1!A1>50,T2!A1,\"low\")",
    "=IFERROR(VLOOKUP(A1,T1!A1:C5,2,FALSE),0)",
    "=ROWS(T2!A1:A5)",
    "=COUNTBLANK(A1:C3)",
];
/// Formulas that fill cells: their tables are calculated from the start.
const FILLING: &[&str] = &["=SEQUENCE(2)", "=T1!A1:A2"];

fn document() -> (Document, Vec<TableId>) {
    let mut doc = Document::new("t");
    let mut tables = vec![];
    for name in ["T1", "T2", "T3"] {
        let id = doc.ids.table();
        let table = Table {
            id,
            name: name.into(),
            kind: TableKind::Computational,
            rows: (0..6).map(|_| doc.ids.row()).collect(),
            columns: (0..4).map(|_| Column::new(doc.ids.col())).collect(),
            header_rows: 0,
            style: TableStyle::default(),
            merges: vec![],
            cells: Default::default(),
        };
        let block = doc.ids.block();
        Command::AddTable { index: doc.blocks.len(), block, table }.apply(&mut doc).unwrap();
        tables.push(id);
    }
    (doc, tables)
}

fn step(doc: &mut Document, table: TableId, rng: &mut Lcg, filling: bool) -> Command {
    let (rows, cols) = (doc.tables[&table].rows.clone(), doc.tables[&table].columns.clone());
    let (row, col) = (rows[rng.below(rows.len())], cols[rng.below(cols.len())].id);
    match rng.below(16) {
        0 | 1 => Command::InsertRow { table, at: rng.below(rows.len() + 1), row: doc.ids.row(), cells: vec![(col, Cell::new(CellInput::Number(7.0)))] },
        2 if rows.len() > 5 => Command::DeleteRow { table, row },
        3 => Command::MoveRow { table, row, to: rng.below(rows.len()) },
        4 => Command::InsertColumn { table, at: rng.below(cols.len() + 1), column: Column::new(doc.ids.col()), cells: vec![] },
        5 if cols.len() > 3 => Command::DeleteColumn { table, col },
        6 => Command::MoveColumn { table, col, to: rng.below(cols.len()) },
        7 => {
            let limit = rng.below(100).to_string();
            let filter = (rng.below(3) > 0).then(|| TableFilter { columns: vec![(cols[0].id, Condition::Above(limit))], print_all: false });
            Command::SetFilter { table, filter }
        }
        k => {
            let input = match k {
                8..=11 => CellInput::Number(rng.below(100) as f64),
                12 => CellInput::Text("note".into()),
                _ => {
                    let list = if filling && rng.below(6) == 0 { FILLING } else { FORMULAS };
                    CellInput::Formula(from_a1(doc, table, list[rng.below(list.len())]))
                }
            };
            Command::SetCell { table, row, col, cell: Some(Cell::new(input)) }
        }
    }
}

fn run(seed: u64, steps: usize, filling: bool) {
    let mut rng = Lcg(seed);
    let (mut doc, tables) = document();
    let mut history = History::default();
    let mut calc = Calc::new(&doc);
    for n in 0..steps {
        if rng.below(8) == 0 {
            if rng.below(3) == 0 { history.redo(&mut doc) } else { history.undo(&mut doc) };
        } else {
            let table = tables[rng.below(tables.len())];
            let cmd = step(&mut doc, table, &mut rng, filling);
            history.apply(&mut doc, cmd).unwrap();
        }
        calc.sync(&doc);
        let fresh = Calc::new(&doc);
        assert_eq!(calc.values(), fresh.values(), "seed {seed}, step {n}");
        for t in doc.tables.values() {
            for r in &t.rows {
                assert_eq!(calc.is_hidden(t.id, *r), fresh.is_hidden(t.id, *r), "seed {seed}, step {n}");
            }
        }
    }
}

#[test]
fn random_edits_equal_a_new_calculation() {
    for seed in 0..24 {
        run(seed, 60, false);
    }
}

#[test]
fn random_edits_with_filling_formulas_equal_a_new_calculation() {
    for seed in 100..112 {
        run(seed, 60, true);
    }
}
