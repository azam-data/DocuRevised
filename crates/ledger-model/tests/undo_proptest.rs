//! P7-S2: random command sequences. Undo of every step restores the document
//! before it, redo restores the document after it, a refused command changes nothing.

use ledger_model::*;
use proptest::prelude::*;

/// Compare documents ignoring the id generator, which never goes backwards.
fn same(a: &Document, b: &Document) -> bool {
    let mut b = b.clone();
    b.ids = a.ids.clone();
    *a == b
}

/// One abstract step: a kind and three numbers the interpreter turns into ids and positions.
type Op = (u8, u32, u32, u32);

fn pick<T: Clone>(items: &[T], n: u32) -> Option<T> {
    if items.is_empty() { None } else { Some(items[n as usize % items.len()].clone()) }
}

fn cell_for(doc: &Document, table: TableId, n: u32, m: u32) -> Option<Cell> {
    let t = &doc.tables[&table];
    match n % 6 {
        0 => None,
        1 => Some(Cell::new(CellInput::Number(f64::from(m % 100_000) / 100.0))),
        2 => Some(Cell::new(CellInput::Text(format!("text {m}")))),
        3 => Some(Cell::new(CellInput::Bool(m.is_multiple_of(2)))),
        // A formula that points at another cell of the table by id.
        4 => {
            let r = pick(&t.rows, m)?;
            let c = pick(&t.columns, m / 7)?.id;
            Some(Cell::new(CellInput::Formula(format!("=[t{}!r{}c{}]*2", table.0, r.0, c.0))))
        }
        _ => Some(Cell::new(CellInput::Formula(format!("=SUM(A1:A{})", m % 5 + 1)))),
    }
}

fn new_table(doc: &mut Document, n: u32) -> Table {
    let (rows, cols) = (n as usize % 4 + 1, (n as usize / 4) % 3 + 1);
    Table {
        id: doc.ids.table(),
        name: format!("N{}", doc.ids.row().0),
        kind: if n.is_multiple_of(2) { TableKind::Computational } else { TableKind::Presentation },
        rows: (0..rows).map(|_| doc.ids.row()).collect(),
        columns: (0..cols).map(|_| Column::new(doc.ids.col())).collect(),
        header_rows: 1,
        style: TableStyle::default(),
        merges: vec![],
        cells: Default::default(),
    }
}

/// Turn an abstract step into a command that is usually valid and sometimes not.
fn command(doc: &mut Document, (kind, a, b, c): Op) -> Option<Command> {
    let tables: Vec<TableId> = doc.tables.keys().copied().collect();
    let table = pick(&tables, a);
    let t = table.map(|id| doc.tables[&id].clone());
    let row = t.as_ref().and_then(|t| pick(&t.rows, b));
    let col = t.as_ref().and_then(|t| pick(&t.columns, c).map(|c| c.id));
    let blocks: Vec<BlockId> = doc.blocks.iter().map(|b| b.id).collect();
    let block = pick(&blocks, b);
    let text = || Paragraph::plain(format!("p{a}-{b}-{c}"));
    Some(match kind % 24 {
        0 => Command::SetTitle { title: format!("title {a}") },
        1 => Command::SetPage { page: PageSetup { landscape: a.is_multiple_of(2), paper: if b.is_multiple_of(2) { Paper::A4 } else { Paper::Letter }, ..doc.page.clone() } },
        2 => Command::InsertBlock {
            index: b as usize % (doc.blocks.len() + 2),
            block: Block { id: doc.ids.block(), kind: BlockKind::Paragraph { para: text() } },
        },
        3 => Command::RemoveBlock { id: block? },
        4 => Command::MoveBlock { id: block?, to: c as usize % (doc.blocks.len() + 1) },
        5 | 6 => Command::SetBlock { id: block?, kind: BlockKind::Heading { level: (c % 3 + 1) as u8, para: text() } },
        7 => Command::SetBlock { id: block?, kind: BlockKind::Paragraph { para: text() } },
        8 => {
            let table = new_table(doc, a);
            Command::AddTable { index: b as usize % (doc.blocks.len() + 1), block: doc.ids.block(), table }
        }
        9 => Command::RemoveTable { id: table? },
        10 => Command::RenameTable { id: table?, name: format!("R{}", b % 5) },
        11 => Command::SetTableProps { id: table?, kind: if b.is_multiple_of(2) { TableKind::Computational } else { TableKind::Presentation }, header_rows: c % 3 },
        12 => Command::InsertRow { table: table?, at: b as usize % (t?.rows.len() + 2), row: doc.ids.row(), cells: vec![] },
        13 => Command::DeleteRow { table: table?, row: row? },
        14 => Command::InsertColumn { table: table?, at: b as usize % (t?.columns.len() + 2), column: Column::new(doc.ids.col()), cells: vec![] },
        15 => Command::DeleteColumn { table: table?, col: col? },
        16 => Command::MoveRow { table: table?, row: row?, to: c as usize % (t?.rows.len() + 1) },
        17 => Command::MoveColumn { table: table?, col: col?, to: b as usize % (t?.columns.len() + 1) },
        18 | 19 => {
            let cell = cell_for(doc, table?, b, c);
            Command::SetCell { table: table?, row: row?, col: col?, cell }
        }
        20 => Command::SetMerges { id: table?, merges: vec![Merge { row: row?, col: col?, span: c % 3 + 1 }] },
        21 => {
            let t = t?;
            let range = ChartRange { table: t.id, top: *t.rows.first()?, bottom: *t.rows.last()?, left: t.columns.first()?.id, right: t.columns.last()?.id };
            let id = doc.charts.keys().copied().nth(b as usize % (doc.charts.len() + 1)).unwrap_or_else(|| doc.ids.chart());
            let kind = [ChartKind::Column, ChartKind::Line, ChartKind::Pie][c as usize % 3];
            Command::SetChart { id, chart: Some(Box::new(ChartSpec::new(id, format!("chart {a}"), kind, range))) }
        }
        22 => Command::SetChart { id: doc.charts.keys().copied().nth(b as usize % (doc.charts.len() + 1))?, chart: None },
        // Several steps in one, so that undo has to reverse them together.
        _ => {
            let first = Command::SetTitle { title: format!("batch {a}") };
            let second = Command::SetCell { table: table?, row: row?, col: col?, cell: cell_for(doc, table?, b, c) };
            Command::Batch(vec![first, second])
        }
    })
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec((any::<u8>(), any::<u32>(), any::<u32>(), any::<u32>()), 1..40)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, ..ProptestConfig::default() })]

    #[test]
    fn undo_and_redo_walk_through_every_state(ops in ops()) {
        let original = sample::document();
        let mut doc = original.clone();
        let mut history = History::default();
        // states[i] is the document after i successful commands.
        let mut states = vec![doc.clone()];
        for op in ops {
            let Some(cmd) = command(&mut doc, op) else { continue };
            let before = doc.clone();
            match history.apply(&mut doc, cmd) {
                Ok(()) => states.push(doc.clone()),
                Err(_) => prop_assert!(same(&before, &doc), "a refused command changed the document"),
            }
        }
        // Undo one step at a time: each step restores the state before it.
        for i in (0..states.len() - 1).rev() {
            prop_assert!(history.undo(&mut doc));
            prop_assert!(same(&states[i], &doc), "undo did not restore state {}", i);
        }
        prop_assert!(!history.undo(&mut doc));
        prop_assert!(same(&original, &doc));
        // Redo one step at a time.
        for state in &states[1..] {
            prop_assert!(history.redo(&mut doc));
            prop_assert!(same(state, &doc), "redo did not reach the recorded state");
        }
        prop_assert!(!history.redo(&mut doc));
    }
}

/// The generator must reach every kind of command, or the test above proves little.
#[test]
fn every_kind_of_command_is_applied_by_the_generator() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let mut applied = [0u32; 24];
    for _ in 0..300 {
        let mut doc = sample::document();
        let mut history = History::default();
        for op in ops().new_tree(&mut runner).unwrap().current() {
            if let Some(cmd) = command(&mut doc, op)
                && history.apply(&mut doc, cmd).is_ok()
            {
                applied[(op.0 % 24) as usize] += 1;
            }
        }
    }
    for (kind, n) in applied.iter().enumerate() {
        assert!(*n >= 20, "command kind {kind} was applied only {n} times");
    }
}

#[test]
fn history_is_capped_by_memory_and_keeps_working() {
    let mut doc = sample::document();
    let original = doc.clone();
    // A small limit: about 300 one-line edits.
    let mut history = History::with_limit(300 * 200);
    let block = doc.blocks[0].id;
    for i in 0..5_000 {
        let kind = BlockKind::Paragraph { para: Paragraph::plain(format!("edit {i} {}", "x".repeat(100))) };
        history.apply(&mut doc, Command::SetBlock { id: block, kind }).unwrap();
        assert!(history.bytes() <= 300 * 200 + 400, "history grew to {} bytes", history.bytes());
    }
    let steps = history.undo_steps();
    assert!((100..5_000).contains(&steps), "kept {steps} steps");
    while history.undo(&mut doc) {}
    // The oldest steps are gone, so the document is not the original, but it
    // is a state the user went through, and redo still reaches the end.
    assert!(!same(&original, &doc));
    while history.redo(&mut doc) {}
    let BlockKind::Paragraph { para } = &doc.blocks[0].kind else { panic!("not a paragraph") };
    assert!(matches!(&para.runs[0], Run::Text { text, .. } if text.starts_with("edit 4999 ")));

    // One huge step (a removed table) is still kept, so Undo can bring the table back.
    let mut history = History::with_limit(1_000);
    let table = *doc.tables.keys().next().unwrap();
    history.apply(&mut doc, Command::RemoveTable { id: table }).unwrap();
    assert!(history.undo(&mut doc));
    assert!(doc.tables.contains_key(&table));
}
