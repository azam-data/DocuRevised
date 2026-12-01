//! P7-S2: random edits through `Session`. After every step, and after undo all and
//! redo all, the calculated values equal those of a fresh `Calc::new`.

use ledger_app::Session;
use ledger_app::table_edit::{NewTable, TableProps};
use ledger_calc::Calc;
use ledger_model::{Document, TableKind, sample};
use proptest::prelude::*;

type Op = (u8, u16, u16, u16);

fn same(a: &Document, b: &Document) -> bool {
    let mut b = b.clone();
    b.ids = a.ids.clone();
    *a == b
}

fn pick<T: Clone>(items: &[T], n: u16) -> Option<T> {
    if items.is_empty() { None } else { Some(items[n as usize % items.len()].clone()) }
}

const FORMULAS: [&str; 8] = ["=B2*2", "=SUM(B2:B4)", "=A1&\"x\"", "=1/0", "=Deposits!B2+1", "=C3", "=IF(B2>10,1,0)", "=SUM(B:B)"];

/// Carry out one random step. Returns false when the step did nothing.
fn step(s: &mut Session, (kind, a, b, c): Op) -> bool {
    let tables: Vec<_> = s.doc.tables.keys().copied().collect();
    let Some(table) = pick(&tables, a) else { return false };
    let t = s.doc.tables[&table].clone();
    let (Some(row), Some(col)) = (pick(&t.rows, b), pick(&t.columns, c).map(|c| c.id)) else { return false };
    let blocks: Vec<_> = s.doc.blocks.iter().map(|b| b.id).collect();
    match kind % 17 {
        0 => s.set_cell_text(table, row, col, &format!("{}", b % 1000)),
        1 | 2 => s.set_cell_text(table, row, col, FORMULAS[c as usize % FORMULAS.len()]),
        3 => s.set_cell_text(table, row, col, "some text"),
        4 => s.clear_cells(table, &[row], &[col]),
        5 => s.insert_row(table, b as usize % (t.rows.len() + 1)).is_some(),
        6 => s.insert_column(table, c as usize % (t.columns.len() + 1)).is_some(),
        7 => s.delete_rows(table, &[row]),
        8 => s.delete_columns(table, &[col]),
        9 => s.move_rows(table, b as usize % t.rows.len(), b as usize % t.rows.len(), a.is_multiple_of(2)),
        10 => s.move_columns(table, c as usize % t.columns.len(), c as usize % t.columns.len(), a.is_multiple_of(2)),
        11 => {
            let spec = NewTable { name: format!("T{}", b % 6), kind: TableKind::Computational, rows: 3, cols: 2, header_rows: 1 };
            s.insert_table(pick(&blocks, c), &spec).is_some()
        }
        12 => s.insert_chart(pick(&blocks, c), table, &t.rows, &t.columns.iter().map(|c| c.id).collect::<Vec<_>>()).is_some(),
        13 => {
            let kind = if a.is_multiple_of(2) { TableKind::Presentation } else { TableKind::Computational };
            s.set_table_props(table, &TableProps { name: t.name.clone(), kind, header_rows: (b % 3) as u32 })
        }
        14 | 15 => {
            let n = c % 3 + 1;
            (0..n).all(|_| s.undo())
        }
        _ => s.redo(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    #[test]
    fn values_stay_equal_to_a_fresh_calculation_through_undo_and_redo(
        ops in prop::collection::vec((any::<u8>(), any::<u16>(), any::<u16>(), any::<u16>()), 1..25)
    ) {
        let mut s = Session::with_document(sample::document());
        let original = s.doc.clone();
        for op in ops {
            step(&mut s, op);
            prop_assert_eq!(s.calc().values(), Calc::new(&s.doc).values());
        }
        // Go to the newest state, then all the way back and forward again.
        while s.redo() {}
        let end = s.doc.clone();
        while s.undo() {}
        prop_assert!(same(&original, &s.doc), "undo all did not restore the original");
        prop_assert_eq!(s.calc().values(), Calc::new(&original).values());
        while s.redo() {}
        prop_assert!(same(&end, &s.doc), "redo all did not reach the end state");
        prop_assert_eq!(s.calc().values(), Calc::new(&end).values());
    }
}

/// The generator must reach every kind of step, or the test above proves little.
#[test]
fn every_kind_of_step_does_something() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let strategy = prop::collection::vec((any::<u8>(), any::<u16>(), any::<u16>(), any::<u16>()), 1..25);
    let mut runner = TestRunner::deterministic();
    let mut done = [0u32; 17];
    for _ in 0..100 {
        let mut s = Session::with_document(sample::document());
        for op in strategy.new_tree(&mut runner).unwrap().current() {
            if step(&mut s, op) {
                done[(op.0 % 17) as usize] += 1;
            }
        }
    }
    for (kind, n) in done.iter().enumerate() {
        assert!(*n >= 10, "step kind {kind} did something only {n} times");
    }
}
