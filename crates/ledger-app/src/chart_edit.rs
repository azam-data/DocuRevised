//! Chart operations on a [`Session`] (P5-S2): insert from a cell selection,
//! change a chart, put two charts side by side. No egui; every change is a
//! command, so it can be undone.

use ledger_model::{ColumnItem, 
    Block, BlockId, BlockKind, ChartId, ChartKind, ChartRange, ChartSpec, ColId, Command, RowId, TableId,
};

use crate::session::{Caret, Notice, Session};

/// Which chart of a block: the chart block itself, or a side of a two-column row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Only,
    Left,
    Right,
}

impl Session {
    /// The chart a block holds on `side`.
    pub fn chart_of_block(&self, block: BlockId, side: Side) -> Option<ChartId> {
        match (&self.doc.blocks.get(self.doc.block_index(block)?)?.kind, side) {
            (BlockKind::Chart { chart }, Side::Only) => Some(*chart),
            (BlockKind::Columns { left, .. }, Side::Left) => left.as_ref()?.chart(),
            (BlockKind::Columns { right, .. }, Side::Right) => right.as_ref()?.chart(),
            _ => None,
        }
    }

    /// A column chart of the cells `rows` x `cols` (first column = categories),
    /// as a new block after `after`. Returns the block.
    pub fn insert_chart(&mut self, after: Option<BlockId>, table: TableId, rows: &[RowId], cols: &[ColId]) -> Option<BlockId> {
        let t = self.doc.tables.get(&table)?;
        let (top, bottom, left, right) = (*rows.first()?, *rows.last()?, *cols.first()?, *cols.last()?);
        let title = t.name.clone();
        let index = match after.and_then(|a| self.doc.block_index(a)) {
            Some(i) => i + 1,
            None => self.doc.blocks.len(),
        };
        let chart = self.doc.ids.chart();
        let block = self.doc.ids.block();
        let range = ChartRange { table, top, bottom, left, right };
        let spec = ChartSpec::new(chart, title, ChartKind::Column, range);
        let cmds = vec![
            Command::SetChart { id: chart, chart: Some(Box::new(spec)) },
            Command::InsertBlock { index, block: Block { id: block, kind: BlockKind::Chart { chart } } },
        ];
        self.apply(Command::Batch(cmds)).ok()?;
        Some(block)
    }

    /// Replace a chart's settings. Returns true if anything changed.
    pub fn set_chart(&mut self, spec: ChartSpec) -> bool {
        if self.doc.charts.get(&spec.id) == Some(&spec) {
            return false;
        }
        let id = spec.id;
        self.apply(Command::SetChart { id, chart: Some(Box::new(spec)) }).is_ok()
    }

    /// Join chart or picture block `block` and the chart or picture block after
    /// it into one two-column row.
    pub fn charts_side_by_side(&mut self, block: BlockId) -> Option<Caret> {
        let i = self.doc.block_index(block)?;
        let pair = match (column_item(&self.doc.blocks[i].kind), self.doc.blocks.get(i + 1)) {
            (Some(l), Some(next)) => column_item(&next.kind).map(|r| (l, r, next.id)),
            _ => None,
        };
        let Some((left, right, next_id)) = pair else {
            self.notice = Some(Notice::Error("Select a chart or picture that has another one right below it.".into()));
            return None;
        };
        let cmds = vec![
            Command::SetBlock { id: block, kind: BlockKind::Columns { left: Some(left), right: Some(right) } },
            Command::RemoveBlock { id: next_id },
        ];
        self.apply(Command::Batch(cmds)).ok()?;
        Some(Caret::Block(block))
    }

    /// Split a two-column row back into separate blocks.
    pub fn split_columns(&mut self, block: BlockId) -> Option<Caret> {
        let i = self.doc.block_index(block)?;
        let BlockKind::Columns { left, right } = self.doc.blocks[i].kind.clone() else {
            return None;
        };
        let mut cmds = vec![];
        match (left, right) {
            (Some(l), Some(r)) => {
                let second = Block { id: self.doc.ids.block(), kind: block_of(r) };
                cmds.push(Command::SetBlock { id: block, kind: block_of(l) });
                cmds.push(Command::InsertBlock { index: i + 1, block: second });
            }
            (Some(c), None) | (None, Some(c)) => {
                cmds.push(Command::SetBlock { id: block, kind: block_of(c) });
            }
            (None, None) => cmds.push(Command::RemoveBlock { id: block }),
        }
        self.apply(Command::Batch(cmds)).ok()?;
        self.doc.block_index(block).map(|_| Caret::Block(block))
    }
}

/// A chart or picture block as one side of a two-column row.
fn column_item(kind: &BlockKind) -> Option<ColumnItem> {
    match kind {
        BlockKind::Chart { chart } => Some(ColumnItem::Chart(*chart)),
        BlockKind::Image { image } => Some(ColumnItem::Image(image.clone())),
        _ => None,
    }
}

/// One side of a two-column row as a block of its own.
fn block_of(item: ColumnItem) -> BlockKind {
    match item {
        ColumnItem::Chart(chart) => BlockKind::Chart { chart },
        ColumnItem::Image(image) => BlockKind::Image { image },
    }
}
