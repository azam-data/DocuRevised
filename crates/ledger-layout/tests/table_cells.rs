//! P8-S6: table cells found on the page, from the prelude's row marks.
use ledger_calc::Calc;
use ledger_layout::{Compiler, SourceCache};
use ledger_model::{BlockKind, sample};

#[test]
fn sample_tables_have_a_box_per_row_and_column() {
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let src = SourceCache::new().build(&doc, &calc);
    let layout = Compiler::new().layout(&src).expect("compiles");
    let mut found = 0;
    for page in 0..layout.page_count() {
        for tb in layout.tables(page) {
            found += 1;
            let block = doc.blocks.iter().find(|b| b.id.0 == tb.block).expect("block");
            let BlockKind::Table { table } = &block.kind else { panic!("not a table") };
            let t = &doc.tables[table];
            eprintln!("{} rows {:?}", t.name, tb.rows.iter().map(|r| (r.top, r.bottom)).collect::<Vec<_>>());
            eprintln!("  cols {:?}", tb.cols.iter().map(|c| (c.x0, c.x1)).collect::<Vec<_>>());
            assert_eq!(tb.cols.len(), t.columns.len());
            assert_eq!(tb.rows.len(), t.rows.len(), "all rows on one page");
            assert!(tb.rows.windows(2).all(|w| (w[0].bottom - w[1].top).abs() < 0.6), "rows touch");
            assert!(tb.cols.windows(2).all(|w| (w[0].x1 - w[1].x0).abs() < 0.01), "columns touch");
            assert!(tb.rows.iter().all(|r| r.bottom - r.top > 8.0));
            for (rb, row) in tb.rows.iter().zip(&t.rows) {
                assert_eq!(rb.row, *row);
            }
        }
    }
    assert_eq!(found, 3);
}

/// A table over several pages repeats its header row: each page has a box
/// for it, at the top of that page's part, and clicks on it find the header.
#[test]
fn repeated_header_rows_are_found_on_every_page() {
    use ledger_model::{Block, Cell, CellInput, Column, Document, Table, TableKind};
    let mut doc = Document::new("t");
    let id = doc.ids.table();
    let cols: Vec<Column> = (0..3).map(|_| Column::new(doc.ids.col())).collect();
    let rows: Vec<_> = (0..120).map(|_| doc.ids.row()).collect();
    let mut cells = std::collections::BTreeMap::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, col) in cols.iter().enumerate() {
            let text = if r == 0 { format!("Head {c}") } else { format!("{}", r * 10 + c) };
            cells.insert((*row, col.id), Cell::new(CellInput::Text(text)));
        }
    }
    // Leave one cell empty: it is found all the same.
    cells.remove(&(rows[5], cols[1].id));
    let t = Table {
        id,
        name: "Long".into(),
        kind: TableKind::Presentation,
        rows: rows.clone(),
        columns: cols.clone(),
        header_rows: 1,
        style: Default::default(),
        merges: vec![],
        cells,
    };
    doc.tables.insert(id, t);
    let bid = doc.ids.block();
    doc.blocks.push(Block { id: bid, kind: BlockKind::Table { table: id } });
    let calc = Calc::new(&doc);
    let layout = Compiler::new().layout(&SourceCache::new().build(&doc, &calc)).expect("compiles");
    assert!(layout.page_count() >= 3);
    let mut seen = 0;
    for page in 0..layout.page_count() {
        let tbs = layout.tables(page);
        assert_eq!(tbs.len(), 1, "one part per page");
        let tb = &tbs[0];
        assert_eq!(tb.rows[0].row, rows[0], "page {page} starts with the header row");
        seen += tb.rows.len() - 1;
        // A click in the middle of the header cell on this page finds it.
        let (x, y) = ((tb.cols[2].x0 + tb.cols[2].x1) / 2.0, (tb.rows[0].top + tb.rows[0].bottom) / 2.0);
        assert_eq!(layout.hit(page, x, y), Some(ledger_layout::Hit::Cell { block: bid.0, row: rows[0], col: cols[2].id }));
    }
    assert_eq!(seen, 119, "every body row once");
    // The empty cell.
    let (page, tb) = (0..layout.page_count()).find_map(|p| {
        layout.tables(p).into_iter().find(|t| t.rows.iter().any(|r| r.row == rows[5])).map(|t| (p, t))
    }).unwrap();
    let rb = tb.rows.iter().find(|r| r.row == rows[5]).unwrap();
    let (x, y) = ((tb.cols[1].x0 + tb.cols[1].x1) / 2.0, (rb.top + rb.bottom) / 2.0);
    assert_eq!(layout.hit(page, x, y), Some(ledger_layout::Hit::Cell { block: bid.0, row: rows[5], col: cols[1].id }));
}
