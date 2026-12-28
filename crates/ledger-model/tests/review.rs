//! P18-S2: Track Changes. Random edits with tracking on: the document is what it
//! would be without tracking, rejecting gives the original (all at once or one
//! by one in any order), accepting keeps the document, and undo restores both.

use ledger_model::review::{self, Change, ChangeKind, Stamp};
use ledger_model::*;
use proptest::prelude::*;

fn para(doc: &mut Document, t: &str) -> BlockId {
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(t) } });
    id
}

fn formula(t: &Table, r0: usize, r1: usize, c0: usize, c1: usize) -> Cell {
    let (a, b) = (t.rows[r0].0, t.rows[r1].0);
    Cell::new(CellInput::Formula(format!("=SUM([t{}!r{a}c{}:r{b}c{}])", t.id.0, t.columns[c0].id.0, t.columns[c1].id.0)))
}

fn table(doc: &mut Document, name: &str) -> Table {
    let mut t = Table {
        id: doc.ids.table(),
        name: name.into(),
        kind: TableKind::Computational,
        rows: (0..6).map(|_| doc.ids.row()).collect(),
        columns: (0..4).map(|_| Column::new(doc.ids.col())).collect(),
        header_rows: 1,
        style: TableStyle::default(),
        merges: vec![],
        cells: Default::default(),
    };
    for r in 0..5 {
        for c in 0..3 {
            t.cells.insert((t.rows[r], t.columns[c].id), Cell::new(CellInput::Number((r * 10 + c) as f64)));
        }
        let f = formula(&t, r, r, 0, 2);
        t.cells.insert((t.rows[r], t.columns[3].id), f);
    }
    for c in 0..4 {
        let f = formula(&t, 1, 4, c, c);
        t.cells.insert((t.rows[5], t.columns[c].id), f);
    }
    t
}

fn base() -> Document {
    let mut doc = Document::new("t");
    para(&mut doc, "Deposits grew this month.");
    para(&mut doc, "Advances held their level, and costs fell.");
    let t = table(&mut doc, "Main");
    let block = doc.ids.block();
    Command::AddTable { index: 2, block, table: t.clone() }.apply(&mut doc).unwrap();
    // A second table whose formulas and a chart, name and rule read the first.
    let mut u = table(&mut doc, "Other");
    u.cells.insert((u.rows[1], u.columns[0].id), formula(&t, 1, 4, 1, 2));
    let block = doc.ids.block();
    Command::AddTable { index: 3, block, table: u }.apply(&mut doc).unwrap();
    para(&mut doc, "The rest is unchanged.");
    let range = format!("[t{}!r{}c{}:r{}c{}]", t.id.0, t.rows[2].0, t.columns[1].id.0, t.rows[4].0, t.columns[2].id.0);
    doc.names.insert("Core".into(), range.clone());
    doc.rules.push(Rule { range, test: Test::Negative, text: None, fill: None });
    let id = doc.ids.chart();
    let mut c = sample::document().charts.values().next().unwrap().clone();
    c.id = id;
    c.range = ChartRange { table: t.id, top: t.rows[1], bottom: t.rows[4], left: t.columns[0].id, right: t.columns[2].id };
    doc.charts.insert(id, c);
    let block = doc.ids.block();
    doc.blocks.push(Block { id: block, kind: BlockKind::Chart { chart: id } });
    doc
}

fn normal(doc: &Document) -> Document {
    let mut d = doc.clone();
    d.ids = Default::default();
    d.review = None;
    for b in &mut d.blocks {
        if let BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } = &mut b.kind {
            let mut runs: Vec<Run> = Vec::new();
            for r in std::mem::take(&mut para.runs) {
                match (runs.last_mut(), r) {
                    (_, Run::Text { text, .. }) if text.is_empty() => {}
                    (Some(Run::Text { text: a, style: s }), Run::Text { text, style }) if *s == style => a.push_str(&text),
                    (_, r) => runs.push(r),
                }
            }
            para.runs = runs;
        }
    }
    d
}

fn brief(b: &Block) -> String {
    let (what, para) = match &b.kind {
        BlockKind::Paragraph { para } => ("p", para),
        BlockKind::Heading { para, .. } => ("h", para),
        k => return format!("{} {k:?}", b.id.0),
    };
    let runs = para.runs.iter().map(|r| match r {
        Run::Text { text, style } => format!("{text}{}{}", if style.bold { "*" } else { "" }, if style.italic { "/" } else { "" }),
        r => format!("{r:?}"),
    });
    format!("{}{what}{:?} {}", b.id.0, para.align, runs.collect::<Vec<_>>().join("|"))
}

/// `None` when equal, else what differs.
fn differs(a: &Document, b: &Document) -> Option<String> {
    let (a, b) = (normal(a), normal(b));
    if a.blocks != b.blocks {
        let brief = |d: &Document| d.blocks.iter().map(brief).collect::<Vec<_>>();
        return Some(format!("blocks\n{:?}\n{:?}", brief(&a), brief(&b)));
    }
    for (id, t) in &a.tables {
        match b.tables.get(id) {
            None => return Some(format!("table {id:?} missing")),
            Some(u) if t != u => {
                let cells: Vec<_> = t.cells.iter().filter(|(k, c)| u.cells.get(k) != Some(c)).map(|(k, c)| (*k, c.input.clone(), u.cells.get(k).map(|c| c.input.clone()))).collect();
                return Some(format!("table {id:?} rows {:?} {:?} header {} {} cells {cells:?}", t.rows, u.rows, t.header_rows, u.header_rows));
            }
            _ => {}
        }
    }
    (a != b).then(|| format!("tables {} {}, charts {}, names {:?} {:?}, rules {}", a.tables.len(), b.tables.len(), a.charts == b.charts, a.names, b.names, a.rules == b.rules))
}

type Op = (u8, u32, u32, u32, bool);

fn pick<T: Clone>(v: &[T], n: u32) -> Option<T> {
    (!v.is_empty()).then(|| v[n as usize % v.len()].clone())
}

/// A position in the document from two numbers.
fn pos(doc: &Document, a: u32, b: u32) -> DocPos {
    let block = &doc.blocks[a as usize % doc.blocks.len()];
    DocPos::new(block.id, b as usize % (block_len(&block.kind) + 1))
}

fn edit(doc: &mut Document, (kind, a, b, c, _): Op) -> Option<Command> {
    let texts: Vec<Block> = doc.blocks.iter().filter(|b| matches!(b.kind, BlockKind::Paragraph { .. } | BlockKind::Heading { .. })).cloned().collect();
    let tables: Vec<Table> = doc.tables.values().cloned().collect();
    let t = pick(&tables, a);
    let mut ids = doc.ids.clone();
    let cmd = match kind % 16 {
        // Typing, deleting and replacing inside a paragraph.
        0..=2 => {
            let b0 = pick(&texts, a)?;
            let n = block_len(&b0.kind);
            let from = b as usize % (n + 1);
            let to = (from + c as usize % 6).min(n);
            let at = DocPos::new(b0.id, from);
            let mut cmds = Vec::new();
            if from < to && kind % 16 != 0 {
                cmds.push(delete_range(doc, &mut ids, DocRange::new(at, DocPos::new(b0.id, to)))?.0);
            }
            if kind % 16 != 1 {
                let mut after = doc.clone();
                Command::Batch(cmds.clone()).apply(&mut after).unwrap();
                let word = ["x", "new ", "costs", "level. "][c as usize % 4];
                let frag = Fragment { pieces: vec![Piece::Text { heading: None, para: Paragraph::plain(word) }], ..Default::default() };
                cmds.push(paste(&after, &mut ids, at, &frag)?.0);
            }
            Some(Command::Batch(cmds))
        }
        3 => delete_range(doc, &mut ids, DocRange::new(pos(doc, a, b), pos(doc, a + c % 3, c))).map(|x| x.0),
        // Copy something and paste it.
        4 => {
            let frag = copy_range(doc, DocRange::new(pos(doc, a, b), pos(doc, a + c % 3, c)))?;
            paste(doc, &mut ids, pos(doc, b, a), &frag).map(|x| x.0)
        }
        // Enter: split a paragraph.
        5 => {
            let b0 = pick(&texts, a)?;
            let i = doc.block_index(b0.id)?;
            let (BlockKind::Paragraph { para } | BlockKind::Heading { para, .. }) = &b0.kind else { return None };
            let at = b as usize % (para.char_len() + 1);
            let kind = |p: Paragraph| match b0.kind {
                BlockKind::Heading { level, .. } => BlockKind::Heading { level, para: p },
                _ => BlockKind::Paragraph { para: p },
            };
            let tail = Block { id: ids.block(), kind: BlockKind::Paragraph { para: para.slice(at, usize::MAX) } };
            let mut cmds = vec![Command::SetBlock { id: b0.id, kind: kind(para.slice(0, at)) }, Command::InsertBlock { index: i + 1, block: tail }];
            if c.is_multiple_of(4) {
                cmds.insert(1, Command::InsertBlock { index: i + 1, block: Block { id: ids.block(), kind: BlockKind::PageBreak } });
                cmds.swap(1, 2);
            }
            Some(Command::Batch(cmds))
        }
        6 => style_range(doc, DocRange::new(pos(doc, a, b), pos(doc, a, c)), [StyleProp::Bold, StyleProp::Italic][c as usize % 2]),
        7 => align_range(doc, DocRange::caret(pos(doc, a, b)), [Alignment::Left, Alignment::Center][c as usize % 2]),
        8 => {
            let b0 = pick(&texts, a)?;
            let (BlockKind::Paragraph { para } | BlockKind::Heading { para, .. }) = b0.kind else { return None };
            Some(Command::SetBlock { id: b0.id, kind: if c % 2 == 0 { BlockKind::Heading { level: 1, para } } else { BlockKind::Paragraph { para } } })
        }
        9 => Some(Command::MoveBlock { id: pick(&doc.blocks, a)?.id, to: b as usize % doc.blocks.len() }),
        10 | 11 => {
            let (t, row, col) = (t.clone()?, pick(&t.as_ref()?.rows, b)?, pick(&t.as_ref()?.columns, c)?.id);
            let cell = match b % 5 {
                0 => None,
                1 => Some(Cell::new(CellInput::Text(format!("n{c}")))),
                2 => {
                    let (x, y) = (a as usize % t.rows.len(), c as usize % t.rows.len());
                    Some(formula(&t, x.min(y), x.max(y), 0, t.columns.len() - 1))
                }
                _ => Some(Cell::new(CellInput::Number(f64::from(c)))),
            };
            Some(Command::SetCell { table: t.id, row, col, cell })
        }
        12 => {
            let t = t?;
            Some(Command::InsertRow { table: t.id, at: b as usize % (t.rows.len() + 1), row: ids.row(), cells: vec![] })
        }
        13 => {
            let t = t?;
            Some(Command::InsertColumn { table: t.id, at: b as usize % (t.columns.len() + 1), column: Column::new(ids.col()), cells: vec![] })
        }
        14 => {
            let t = t?;
            let from = b as usize % t.rows.len();
            let rows = t.rows[from..(from + 1 + c as usize % 2).min(t.rows.len())].to_vec();
            if rows.len() >= t.rows.len() {
                return None;
            }
            let header = rows.iter().filter(|r| t.row_index(**r).unwrap() < t.header_rows as usize).count() as u32;
            let mut cmds = restructure::on_delete(doc, t.id, &rows, &[]);
            cmds.extend(rows.iter().map(|&row| Command::DeleteRow { table: t.id, row }));
            if header > 0 {
                cmds.push(Command::SetTableProps { id: t.id, kind: t.kind, header_rows: t.header_rows - header });
            }
            Some(Command::Batch(cmds))
        }
        _ => {
            let t = t?;
            if t.columns.len() < 2 {
                return None;
            }
            let col = pick(&t.columns, b)?.id;
            let mut cmds = restructure::on_delete(doc, t.id, &[], &[col]);
            cmds.push(Command::DeleteColumn { table: t.id, col });
            Some(Command::Batch(cmds))
        }
    };
    doc.ids = ids;
    cmd
}

fn who(second: bool) -> Stamp {
    if second { Stamp::new("Ben", "2026-12-28T10:00:00Z") } else { Stamp::new("Ann", "2026-12-28T09:00:00Z") }
}

fn track(doc: &mut Document) {
    review::set_tracking(doc, true).apply(doc).unwrap();
}

/// Answer every change, in an order given by `seed`.
fn answer_all(doc: &mut Document, seed: u32, accept: &dyn Fn(usize) -> bool) {
    let mut step = 0;
    loop {
        let list = review::changes(doc);
        if list.is_empty() {
            return;
        }
        let first = seed.wrapping_mul(2_654_435_761).wrapping_add(step as u32 * 7) as usize % list.len();
        let order: Vec<&Change> = list[first..].iter().chain(&list[..first]).collect();
        let answer = |yes: bool| order.iter().find_map(|c| Some((*c, yes, review::resolve(doc, c, yes).ok()?)));
        let (change, yes, cmd) = answer(accept(step)).or_else(|| answer(!accept(step))).expect("every change can be answered");
        let before = doc.clone();
        let undo = cmd.apply(doc).unwrap();
        assert!(*doc != before, "answering {change:?} {yes} did nothing: {:?}", doc.review);
        let mut back = doc.clone();
        undo.apply(&mut back).unwrap();
        assert!(back == before, "undo of an answer");
        step += 1;
        assert!(step < 2000, "answers never end");
    }
}

fn check(ops: Vec<Op>, seed: u32) {
    let start = base();
    let mut doc = start.clone();
    let mut plain = start.clone();
    track(&mut doc);
    let begun = doc.clone();
    let mut inverses = Vec::new();
    for op in ops {
        plain.ids = doc.ids.clone();
        let Some(cmd) = edit(&mut doc, op) else { continue };
        if cmd.clone().apply(&mut plain).is_err() {
            continue;
        }
        inverses.push(review::apply(&mut doc, cmd, &who(op.4), &|_| "shown".into()).unwrap());
        assert_eq!(differs(&plain, &doc), None, "tracking changed the edit");
    }
    let json = serde_json::to_string(&doc.review).unwrap();
    assert!(serde_json::from_str::<Option<Box<review::Review>>>(&json).unwrap() == doc.review, "saved and read");

    let mut all = doc.clone();
    review::resolve_all(&doc, false).unwrap().apply(&mut all).unwrap();
    // Charts whose block went stay in the document, as when tracking is off.
    let same_charts = |d: &mut Document| d.charts.retain(|k, _| start.charts.contains_key(k));
    same_charts(&mut all);
    assert_eq!(differs(&start, &all), None, "reject all");
    assert!(all.review.as_ref().unwrap().is_clean(), "{:?}", all.review);

    let mut kept = doc.clone();
    review::resolve_all(&doc, true).unwrap().apply(&mut kept).unwrap();
    assert_eq!(differs(&doc, &kept), None, "accept all");

    let mut one = doc.clone();
    answer_all(&mut one, seed, &|_| false);
    same_charts(&mut one);
    assert_eq!(differs(&start, &one), None, "reject one by one");
    assert!(one.review.as_ref().unwrap().is_clean(), "{:?}", one.review);

    let mut one = doc.clone();
    answer_all(&mut one, seed, &|_| true);
    assert_eq!(differs(&doc, &one), None, "accept one by one");
    assert!(one.review.as_ref().unwrap().is_clean(), "{:?}", one.review);

    let mut mixed = doc.clone();
    answer_all(&mut mixed, seed, &|i| (i as u32 + seed).is_multiple_of(3));
    assert!(mixed.review.as_ref().unwrap().is_clean(), "{:?}", mixed.review);

    let after = doc.clone();
    let mut redo = Vec::new();
    for inv in inverses.into_iter().rev() {
        redo.push(inv.apply(&mut doc).unwrap());
    }
    doc.ids = begun.ids.clone();
    assert!(doc == begun, "undo everything");
    for r in redo.into_iter().rev() {
        r.apply(&mut doc).unwrap();
    }
    doc.ids = after.ids.clone();
    assert!(doc == after, "redo everything");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, max_shrink_iters: 400, ..ProptestConfig::default() })]
    #[test]
    fn random_edits(ops in prop::collection::vec(any::<(u8, u32, u32, u32, bool)>(), 1..25), seed in any::<u32>()) {
        check(ops, seed);
    }
}

/// A longer search on every core for `FUZZ_SECS` seconds, the shortest failure
/// reported: `cargo test -p ledger-model --release --test review -- --ignored`.
#[test]
#[ignore]
fn long_search() {
    let secs = std::env::var("FUZZ_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    let worst = std::sync::Mutex::new(None::<(usize, u64, String)>);
    let runs = std::sync::atomic::AtomicU64::new(0);
    std::panic::set_hook(Box::new(|_| {}));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            s.spawn(|| {
                while std::time::Instant::now() < end {
                    let n = runs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let mut x = n.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
                    let mut next = || {
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                        (x >> 16) as u32
                    };
                    let limit = worst.lock().unwrap().as_ref().map_or(25, |w| w.0 - 1);
                    if limit == 0 {
                        return;
                    }
                    let len = next() as usize % limit + 1;
                    let ops: Vec<Op> = (0..len).map(|_| (next() as u8, next() % 1000, next() % 1000, next() % 1000, next() % 2 == 0)).collect();
                    let seed = next();
                    if let Err(e) = std::panic::catch_unwind(|| check(ops.clone(), seed)) {
                        let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                        let mut w = worst.lock().unwrap();
                        if w.as_ref().is_none_or(|w| ops.len() < w.0) {
                            *w = Some((ops.len(), n, format!("{ops:?} seed {seed}\n{why}")));
                        }
                    }
                }
            });
        }
    });
    let _ = std::panic::take_hook();
    println!("{runs:?} runs");
    if let Some((_, _, why)) = worst.into_inner().unwrap() {
        panic!("{why}");
    }
}

fn kinds(doc: &Document) -> Vec<(ChangeKind, String)> {
    review::changes(doc).into_iter().map(|c| (c.kind, c.text)).collect()
}

fn run(doc: &mut Document, cmd: Command) {
    review::apply(doc, cmd, &who(false), &|_| "30".into()).unwrap();
}

#[test]
fn splitting_and_joining_paragraphs_keep_the_text() {
    let mut doc = base();
    track(&mut doc);
    let mut n = |k, a, b, c| {
        let cmd = edit(&mut doc, (k, a, b, c, false)).unwrap();
        run(&mut doc, cmd);
        kinds(&doc)
    };
    assert_eq!(n(5, 0, 8, 1), [(ChangeKind::Inserted, "¶".into())], "only the paragraph mark is new");
    // Delete the space the second half starts with.
    let list = n(1, 1, 0, 1);
    assert_eq!(list, [(ChangeKind::Inserted, "¶".into()), (ChangeKind::Deleted, " ".into())]);
    // The first two paragraphs of the original joined: the mark is gone, no text is.
    let mut doc = base();
    track(&mut doc);
    let (a, b) = (doc.blocks[0].id, doc.blocks[1].id);
    let end = block_len(&doc.blocks[0].kind);
    let mut ids = doc.ids.clone();
    let cmd = delete_range(&doc, &mut ids, DocRange::new(DocPos::new(a, end), DocPos::new(b, 0))).unwrap().0;
    run(&mut doc, cmd);
    assert_eq!(kinds(&doc), [(ChangeKind::Deleted, "¶".into())]);
}

#[test]
fn bringing_back_a_row_puts_it_back_into_every_total() {
    let mut doc = base();
    track(&mut doc);
    let (main, other) = (doc.tables.values().next().unwrap().clone(), doc.tables.values().nth(1).unwrap().clone());
    let total = (main.rows[5], main.columns[0].id);
    let before = (doc.tables[&main.id].cells[&total].clone(), doc.charts.clone(), doc.names.clone(), doc.rules.clone());
    // The last row of the ranges, then the one above it.
    for r in [4, 3] {
        let rows = [main.rows[r]];
        let mut cmds = restructure::on_delete(&doc, main.id, &rows, &[]);
        cmds.push(Command::DeleteRow { table: main.id, row: rows[0] });
        run(&mut doc, Command::Batch(cmds));
    }
    assert!(doc.tables[&main.id].cells[&total] != before.0);
    // The pulled-in totals are no changes of their own.
    assert_eq!(kinds(&doc), [(ChangeKind::RowsDeleted, "2 rows".into())]);
    // A formula typed while the deletion waits is a change, and also gets the row back.
    let key = (other.rows[2], other.columns[1].id);
    let now = doc.tables[&main.id].cells[&total].clone();
    run(&mut doc, Command::SetCell { table: other.id, row: key.0, col: key.1, cell: Some(now) });
    let row = review::changes(&doc).into_iter().find(|c| c.kind == ChangeKind::RowsDeleted).unwrap();
    review::resolve(&doc, &row, false).unwrap().apply(&mut doc).unwrap();
    assert!(before == (doc.tables[&main.id].cells[&total].clone(), doc.charts.clone(), doc.names.clone(), doc.rules.clone()));
    assert_eq!(kinds(&doc), [(ChangeKind::CellChanged, "30".into())]);
}

#[test]
fn a_cell_changed_back_is_no_change_and_the_last_author_counts() {
    let mut doc = base();
    track(&mut doc);
    let t = doc.tables.values().next().unwrap().clone();
    let (row, col) = (t.rows[1], t.columns[1].id);
    let set = |v: f64| Command::SetCell { table: t.id, row, col, cell: Some(Cell::new(CellInput::Number(v))) };
    review::apply(&mut doc, set(5.0), &who(false), &|_| "11".into()).unwrap();
    review::apply(&mut doc, set(6.0), &who(true), &|_| "5".into()).unwrap();
    let list = review::changes(&doc);
    assert_eq!((list.len(), list[0].author.as_str(), list[0].text.as_str()), (1, "Ben", "11"));
    run(&mut doc, set(11.0));
    assert!(review::changes(&doc).is_empty());
}

#[test]
fn edits_with_tracking_off_are_no_changes() {
    let mut doc = base();
    track(&mut doc);
    let cmd = edit(&mut doc, (2, 0, 3, 2, false)).unwrap();
    run(&mut doc, cmd);
    let n = kinds(&doc);
    assert!(!n.is_empty());
    review::set_tracking(&doc, false).apply(&mut doc).unwrap();
    // Type elsewhere, delete a row, change a cell: the list stays as it was.
    for op in [(0, 1, 5, 1, false), (14, 0, 3, 0, false), (10, 1, 3, 3, false), (5, 2, 4, 1, false)] {
        let cmd = edit(&mut doc, op).unwrap();
        run(&mut doc, cmd);
        assert_eq!(kinds(&doc), n);
    }
    let now = doc.clone();
    review::resolve_all(&doc, false).unwrap().apply(&mut doc).unwrap();
    assert!(doc.review.is_none());
    assert_eq!(doc.tables, now.tables);
    assert_eq!(doc.blocks.len(), now.blocks.len());
}
