use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::chart::ChartSpec;
use crate::document::{Block, BlockKind, Document, PageSetup, Paragraph, Run};
use crate::ids::{BlockId, ChartId, ColId, RowId, TableId};
use crate::table::{Cell, CellInput, Column, Merge, Table, TableKind, TableStyle};
use crate::media::Media;
use crate::styles::StyleSheet;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommandError {
    #[error("no block with id {0:?}")]
    NoBlock(BlockId),
    #[error("no table with id {0:?}")]
    NoTable(TableId),
    #[error("no row {0:?} in this table")]
    NoRow(RowId),
    #[error("no column {0:?} in this table")]
    NoCol(ColId),
    #[error("position {0} is out of range")]
    OutOfRange(usize),
    #[error("a table named \"{0}\" already exists")]
    DuplicateName(String),
    #[error("\"{0}\" is not a valid table name: use letters, digits and _, starting with a letter")]
    InvalidName(String),
    #[error("id {0} is already used")]
    DuplicateId(u64),
    #[error("table blocks are added and removed with AddTable and RemoveTable")]
    TableBlock,
}

/// One undoable change. Applying a command returns its inverse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Command {
    SetTitle { title: String },
    SetPage { page: PageSetup },
    /// The report date (P9-S6), `YYYY-MM-DD`.
    SetReportDate { date: Option<String> },
    /// The document's display unit (P9-S8).
    SetDisplayUnit { unit: Option<crate::DisplayUnit> },
    /// Put (`Some`) or remove (`None`) a picture file (P9-S3). Image blocks
    /// are inserted and removed separately.
    PutMedia { name: String, media: Option<Media> },
    /// Put (`Some`) or remove (`None`) a hyperlink target (P9-S11). Runs
    /// name it through `TextStyle::link`.
    SetLink { id: u32, link: Option<crate::Link> },
    /// Put (`Some`) or remove (`None`) a review comment (P18-S1). Its mark on
    /// text is set separately.
    SetComment { id: u32, comment: Option<Box<crate::comments::Comment>> },
    /// Replace the document's paragraph and character styles (P9-S1).
    SetStyles { styles: Box<StyleSheet> },
    /// Set the spell check language (P16-S2).
    SetLanguage { language: crate::Language },
    /// Add, change or (`None`) remove a named range (P11-S6).
    SetName { name: String, target: Option<String> },
    /// Replace the conditional formatting rules (P11-S7).
    SetRules { rules: Vec<crate::Rule> },
    /// Set or (`None`) clear a table's row filter (P11-S8).
    SetFilter { table: TableId, filter: Option<crate::TableFilter> },
    /// Whether a table is printed (P11-S9).
    SetTablePrint { table: TableId, print: bool },
    InsertBlock { index: usize, block: Block },
    RemoveBlock { id: BlockId },
    MoveBlock { id: BlockId, to: usize },
    /// Replace a block's content (edit a paragraph, change a heading level).
    SetBlock { id: BlockId, kind: BlockKind },
    /// Add a table and the block that shows it.
    AddTable { index: usize, block: BlockId, table: Table },
    RemoveTable { id: TableId },
    /// Add a table that is not on the page (P11-S10).
    AddDataTable { table: Table },
    /// Put an existing table on the page, or take its block away again.
    PlaceTable { index: usize, block: BlockId, id: TableId },
    UnplaceTable { id: TableId },
    SetSource { table: TableId, source: Option<Box<crate::SourceLink>> },
    SetTabs { order: Vec<TableId>, colors: std::collections::BTreeMap<TableId, crate::Rgb> },
    RenameTable { id: TableId, name: String },
    SetTableProps { id: TableId, kind: TableKind, header_rows: u32 },
    InsertRow { table: TableId, at: usize, row: RowId, cells: Vec<(ColId, Cell)> },
    DeleteRow { table: TableId, row: RowId },
    InsertColumn { table: TableId, at: usize, column: Column, cells: Vec<(RowId, Cell)> },
    DeleteColumn { table: TableId, col: ColId },
    /// Move a row to display position `to` (its position after the move).
    MoveRow { table: TableId, row: RowId, to: usize },
    /// Move a column to display position `to` (its position after the move).
    MoveColumn { table: TableId, col: ColId, to: usize },
    SetColumn { table: TableId, column: Column },
    SetTableStyle { id: TableId, style: TableStyle },
    SetMerges { id: TableId, merges: Vec<Merge> },
    /// `None` clears the cell back to blank.
    SetCell { table: TableId, row: RowId, col: ColId, cell: Option<Cell> },
    /// Puts, replaces (`Some`) or removes (`None`) a chart's spec. Its block is
    /// inserted and removed separately.
    SetChart { id: ChartId, chart: Option<Box<ChartSpec>> },
    /// Change the records of tracked changes (P18-S2).
    SetTracks { delta: Box<crate::review::Delta> },
    /// Accept or reject changes (P18-S2): parts of the document replaced at once.
    Swap { swap: Box<crate::review::Swap> },
    /// Several commands as one undoable step, applied in order. If one fails,
    /// those already applied are undone and the document is unchanged.
    Batch(Vec<Command>),
}

/// Table names: a letter first, then letters, digits and `_`.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn table_mut(doc: &mut Document, id: TableId) -> Result<&mut Table, CommandError> {
    doc.tables.get_mut(&id).ok_or(CommandError::NoTable(id))
}

impl Command {
    /// Apply to `doc`. On success returns the command that undoes it; on error
    /// the document is unchanged.
    pub fn apply(self, doc: &mut Document) -> Result<Command, CommandError> {
        use Command::*;
        Ok(match self {
            SetTitle { title } => SetTitle { title: std::mem::replace(&mut doc.meta.title, title) },
            SetPage { page } => SetPage { page: std::mem::replace(&mut doc.page, page) },
            SetReportDate { date } => SetReportDate { date: std::mem::replace(&mut doc.meta.report_date, date) },
            SetDisplayUnit { unit } => SetDisplayUnit { unit: std::mem::replace(&mut doc.meta.display_unit, unit) },
            PutMedia { name, media } => {
                let old = match media {
                    Some(m) => doc.media.insert(name.clone(), m),
                    None => doc.media.remove(&name),
                };
                PutMedia { name, media: old }
            }
            SetLink { id, link } => {
                let old = match link {
                    Some(l) => doc.links.insert(id, l),
                    None => doc.links.remove(&id),
                };
                SetLink { id, link: old }
            }
            SetComment { id, comment } => {
                let old = match comment {
                    Some(c) => doc.comments.insert(id, *c),
                    None => doc.comments.remove(&id),
                };
                SetComment { id, comment: old.map(Box::new) }
            }
            SetStyles { styles } => SetStyles { styles: Box::new(std::mem::replace(&mut doc.styles, *styles)) },
            SetLanguage { language } => SetLanguage { language: std::mem::replace(&mut doc.language, language) },
            SetName { name, target } => {
                let old = match target {
                    Some(target) => {
                        if !crate::formula::valid_range_name(doc, &name) {
                            return Err(CommandError::InvalidName(name));
                        }
                        doc.names.insert(name.clone(), target)
                    }
                    None => doc.names.remove(&name),
                };
                SetName { name, target: old }
            }
            SetRules { rules } => SetRules { rules: std::mem::replace(&mut doc.rules, rules) },
            SetFilter { table, filter } => {
                let old = match filter {
                    Some(f) => doc.filters.insert(table, f),
                    None => doc.filters.remove(&table),
                };
                SetFilter { table, filter: old }
            }
            SetTablePrint { table, print } => {
                let was = !doc.unprinted.contains(&table);
                if print {
                    doc.unprinted.remove(&table);
                } else {
                    doc.unprinted.insert(table);
                }
                SetTablePrint { table, print: was }
            }
            InsertBlock { index, block } => {
                if matches!(block.kind, BlockKind::Table { .. }) {
                    return Err(CommandError::TableBlock);
                }
                if index > doc.blocks.len() {
                    return Err(CommandError::OutOfRange(index));
                }
                if doc.block_index(block.id).is_some() {
                    return Err(CommandError::DuplicateId(block.id.0));
                }
                let id = block.id;
                doc.blocks.insert(index, block);
                RemoveBlock { id }
            }
            RemoveBlock { id } => {
                let index = doc.block_index(id).ok_or(CommandError::NoBlock(id))?;
                if matches!(doc.blocks[index].kind, BlockKind::Table { .. }) {
                    return Err(CommandError::TableBlock);
                }
                InsertBlock { index, block: doc.blocks.remove(index) }
            }
            MoveBlock { id, to } => {
                let from = doc.block_index(id).ok_or(CommandError::NoBlock(id))?;
                if to >= doc.blocks.len() {
                    return Err(CommandError::OutOfRange(to));
                }
                let block = doc.blocks.remove(from);
                doc.blocks.insert(to, block);
                MoveBlock { id, to: from }
            }
            SetBlock { id, kind } => {
                let index = doc.block_index(id).ok_or(CommandError::NoBlock(id))?;
                let is_table = |k: &BlockKind| matches!(k, BlockKind::Table { .. });
                if is_table(&kind) || is_table(&doc.blocks[index].kind) {
                    return Err(CommandError::TableBlock);
                }
                SetBlock { id, kind: std::mem::replace(&mut doc.blocks[index].kind, kind) }
            }
            AddTable { index, block, table } => {
                if index > doc.blocks.len() {
                    return Err(CommandError::OutOfRange(index));
                }
                if !valid_name(&table.name) {
                    return Err(CommandError::InvalidName(table.name));
                }
                if doc.table_by_name(&table.name).is_some() {
                    return Err(CommandError::DuplicateName(table.name));
                }
                if doc.tables.contains_key(&table.id) {
                    return Err(CommandError::DuplicateId(table.id.0));
                }
                if doc.block_index(block).is_some() {
                    return Err(CommandError::DuplicateId(block.0));
                }
                let id = table.id;
                doc.blocks.insert(index, Block { id: block, kind: BlockKind::Table { table: id } });
                doc.tables.insert(id, table);
                RemoveTable { id }
            }
            RemoveTable { id } => {
                let table = doc.tables.remove(&id).ok_or(CommandError::NoTable(id))?;
                match doc.blocks.iter().position(|b| b.kind == BlockKind::Table { table: id }) {
                    Some(index) => {
                        let block = doc.blocks.remove(index).id;
                        AddTable { index, block, table }
                    }
                    None => AddDataTable { table },
                }
            }
            AddDataTable { table } => {
                if !valid_name(&table.name) {
                    return Err(CommandError::InvalidName(table.name));
                }
                if doc.table_by_name(&table.name).is_some() {
                    return Err(CommandError::DuplicateName(table.name));
                }
                if doc.tables.contains_key(&table.id) {
                    return Err(CommandError::DuplicateId(table.id.0));
                }
                let id = table.id;
                doc.tables.insert(id, table);
                RemoveTable { id }
            }
            PlaceTable { index, block, id } => {
                if index > doc.blocks.len() {
                    return Err(CommandError::OutOfRange(index));
                }
                if !doc.tables.contains_key(&id) || doc.blocks.iter().any(|b| b.kind == BlockKind::Table { table: id }) {
                    return Err(CommandError::NoTable(id));
                }
                if doc.block_index(block).is_some() {
                    return Err(CommandError::DuplicateId(block.0));
                }
                doc.blocks.insert(index, Block { id: block, kind: BlockKind::Table { table: id } });
                UnplaceTable { id }
            }
            UnplaceTable { id } => {
                let index = doc
                    .blocks
                    .iter()
                    .position(|b| b.kind == BlockKind::Table { table: id })
                    .ok_or(CommandError::NoTable(id))?;
                let block = doc.blocks.remove(index).id;
                PlaceTable { index, block, id }
            }
            SetSource { table, source } => {
                if !doc.tables.contains_key(&table) {
                    return Err(CommandError::NoTable(table));
                }
                let old = match source {
                    Some(s) => doc.sources.insert(table, *s),
                    None => doc.sources.remove(&table),
                };
                SetSource { table, source: old.map(Box::new) }
            }
            SetTabs { order, colors } => SetTabs {
                order: std::mem::replace(&mut doc.tab_order, order),
                colors: std::mem::replace(&mut doc.tab_colors, colors),
            },
            RenameTable { id, name } => {
                if !valid_name(&name) {
                    return Err(CommandError::InvalidName(name));
                }
                if doc.table_by_name(&name).is_some_and(|t| t.id != id) {
                    return Err(CommandError::DuplicateName(name));
                }
                let t = table_mut(doc, id)?;
                RenameTable { id, name: std::mem::replace(&mut t.name, name) }
            }
            SetTableProps { id, kind, header_rows } => {
                let t = table_mut(doc, id)?;
                let old = SetTableProps { id, kind: t.kind, header_rows: t.header_rows };
                t.kind = kind;
                t.header_rows = header_rows;
                old
            }
            SetChart { id, chart } => {
                let old = match chart {
                    Some(c) => doc.charts.insert(id, ChartSpec { id, ..*c }),
                    None => doc.charts.remove(&id),
                };
                SetChart { id, chart: old.map(Box::new) }
            }
            SetTableStyle { id, style } => {
                let t = table_mut(doc, id)?;
                SetTableStyle { id, style: std::mem::replace(&mut t.style, style) }
            }
            SetMerges { id, merges } => {
                let t = table_mut(doc, id)?;
                SetMerges { id, merges: std::mem::replace(&mut t.merges, merges) }
            }
            InsertRow { table, at, row, cells } => {
                let t = table_mut(doc, table)?;
                if at > t.rows.len() {
                    return Err(CommandError::OutOfRange(at));
                }
                if t.row_index(row).is_some() {
                    return Err(CommandError::DuplicateId(row.0));
                }
                if let Some((c, _)) = cells.iter().find(|(c, _)| t.col_index(*c).is_none()) {
                    return Err(CommandError::NoCol(*c));
                }
                t.rows.insert(at, row);
                for (col, cell) in cells {
                    t.cells.insert((row, col), cell);
                }
                DeleteRow { table, row }
            }
            DeleteRow { table, row } => {
                let t = table_mut(doc, table)?;
                let at = t.row_index(row).ok_or(CommandError::NoRow(row))?;
                t.rows.remove(at);
                let cells = take_where(&mut t.cells, |(r, _)| *r == row)
                    .into_iter()
                    .map(|((_, c), cell)| (c, cell))
                    .collect();
                InsertRow { table, at, row, cells }
            }
            InsertColumn { table, at, column, cells } => {
                let t = table_mut(doc, table)?;
                if at > t.columns.len() {
                    return Err(CommandError::OutOfRange(at));
                }
                if t.col_index(column.id).is_some() {
                    return Err(CommandError::DuplicateId(column.id.0));
                }
                if let Some((r, _)) = cells.iter().find(|(r, _)| t.row_index(*r).is_none()) {
                    return Err(CommandError::NoRow(*r));
                }
                let col = column.id;
                t.columns.insert(at, column);
                for (row, cell) in cells {
                    t.cells.insert((row, col), cell);
                }
                DeleteColumn { table, col }
            }
            DeleteColumn { table, col } => {
                let t = table_mut(doc, table)?;
                let at = t.col_index(col).ok_or(CommandError::NoCol(col))?;
                let column = t.columns.remove(at);
                let cells = take_where(&mut t.cells, |(_, c)| *c == col)
                    .into_iter()
                    .map(|((r, _), cell)| (r, cell))
                    .collect();
                InsertColumn { table, at, column, cells }
            }
            MoveRow { table, row, to } => {
                let t = table_mut(doc, table)?;
                let from = t.row_index(row).ok_or(CommandError::NoRow(row))?;
                if to >= t.rows.len() {
                    return Err(CommandError::OutOfRange(to));
                }
                let r = t.rows.remove(from);
                t.rows.insert(to, r);
                MoveRow { table, row, to: from }
            }
            MoveColumn { table, col, to } => {
                let t = table_mut(doc, table)?;
                let from = t.col_index(col).ok_or(CommandError::NoCol(col))?;
                if to >= t.columns.len() {
                    return Err(CommandError::OutOfRange(to));
                }
                let c = t.columns.remove(from);
                t.columns.insert(to, c);
                MoveColumn { table, col, to: from }
            }
            SetColumn { table, column } => {
                let t = table_mut(doc, table)?;
                let at = t.col_index(column.id).ok_or(CommandError::NoCol(column.id))?;
                SetColumn { table, column: std::mem::replace(&mut t.columns[at], column) }
            }
            SetCell { table, row, col, cell } => {
                let t = table_mut(doc, table)?;
                t.row_index(row).ok_or(CommandError::NoRow(row))?;
                t.col_index(col).ok_or(CommandError::NoCol(col))?;
                let old = match cell {
                    Some(c) => t.cells.insert((row, col), c),
                    None => t.cells.remove(&(row, col)),
                };
                SetCell { table, row, col, cell: old }
            }
            SetTracks { delta } => SetTracks { delta: Box::new(delta.swap(doc)) },
            Swap { swap } => Swap { swap: Box::new(swap.swap(doc)?) },
            Batch(cmds) => {
                let mut inverses = Vec::with_capacity(cmds.len());
                for cmd in cmds {
                    match cmd.apply(doc) {
                        Ok(inv) => inverses.push(inv),
                        Err(e) => {
                            for inv in inverses.into_iter().rev() {
                                inv.apply(doc).expect("an inverse command always applies");
                            }
                            return Err(e);
                        }
                    }
                }
                inverses.reverse();
                Batch(inverses)
            }
        })
    }
}

fn take_where<K: Ord + Copy, V>(
    map: &mut std::collections::BTreeMap<K, V>,
    pred: impl Fn(&K) -> bool,
) -> Vec<(K, V)> {
    let keys: Vec<K> = map.keys().filter(|k| pred(k)).copied().collect();
    keys.into_iter().map(|k| (k, map.remove(&k).unwrap())).collect()
}

/// Undo and redo history is trimmed from the oldest end beyond this many bytes (estimated).
pub const HISTORY_BYTES: usize = 64 * 1024 * 1024;

fn paragraph_bytes(p: &Paragraph) -> usize {
    32 + runs_bytes(&p.runs)
}

pub(crate) fn runs_bytes(runs: &[Run]) -> usize {
    runs.iter()
        .map(|r| match r {
            Run::Text { text, .. } => 48 + text.len(),
            _ => 48,
        })
        .sum::<usize>()
}

pub(crate) fn kind_bytes(kind: &BlockKind) -> usize {
    match kind {
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => paragraph_bytes(para),
        _ => 32,
    }
}

fn cell_bytes(cell: &Cell) -> usize {
    let input = match &cell.input {
        CellInput::Text(t) | CellInput::Formula(t) => t.len(),
        _ => 0,
    };
    48 + input + cell.format.as_ref().map_or(0, String::len)
}

pub(crate) fn table_bytes(t: &Table) -> usize {
    256 + t.name.len() + 16 * (t.rows.len() + t.columns.len() + t.merges.len())
        + t.cells.values().map(|c| 24 + cell_bytes(c)).sum::<usize>()
}

impl Command {
    /// A rough size in bytes of what this command holds, for the history limit.
    /// Cheap (no serialising): it only has to tell a one-cell edit from a whole table.
    pub fn approx_bytes(&self) -> usize {
        use Command::*;
        64 + match self {
            SetTitle { title } => title.len(),
            InsertBlock { block, .. } => kind_bytes(&block.kind),
            SetBlock { kind, .. } => kind_bytes(kind),
            AddTable { table, .. } | AddDataTable { table } => table_bytes(table),
            RenameTable { name, .. } => name.len(),
            InsertRow { cells, .. } => cells.iter().map(|(_, c)| 24 + cell_bytes(c)).sum(),
            InsertColumn { cells, .. } => cells.iter().map(|(_, c)| 24 + cell_bytes(c)).sum(),
            SetCell { cell, .. } => cell.as_ref().map_or(0, cell_bytes),
            SetMerges { merges, .. } => 16 * merges.len(),
            SetComment { comment, .. } => comment.as_ref().map_or(0, |c| c.text.len() + c.replies.iter().map(|r| 48 + r.text.len()).sum::<usize>()),
            SetChart { chart, .. } => chart.as_ref().map_or(0, |_| 512),
            SetTracks { delta } => delta.approx_bytes(),
            Swap { swap } => swap.approx_bytes(),
            Batch(list) => list.iter().map(Command::approx_bytes).sum(),
            _ => 128,
        }
    }
}

/// Undo and redo stacks of inverse commands, trimmed from the oldest end when
/// they hold more than a memory limit (the newest step is always kept).
#[derive(Debug)]
pub struct History {
    undo: VecDeque<(Command, usize)>,
    redo: Vec<(Command, usize)>,
    /// Estimated bytes held by both stacks.
    bytes: usize,
    limit: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::with_limit(HISTORY_BYTES)
    }
}

impl History {
    pub fn with_limit(limit: usize) -> Self {
        Self { undo: VecDeque::new(), redo: Vec::new(), bytes: 0, limit }
    }

    /// Estimated bytes held by the history.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Number of steps that can be undone.
    pub fn undo_steps(&self) -> usize {
        self.undo.len()
    }

    /// Record an edit that was applied outside (P18-S2): `inverse` undoes it.
    /// `merged`: part of the last undo step, as [`History::apply_merged`].
    pub fn applied(&mut self, inverse: Command, merged: bool) {
        if !merged || self.undo.is_empty() {
            self.push_undo(inverse);
        }
        self.clear_redo();
    }

    fn push_undo(&mut self, cmd: Command) {
        let size = cmd.approx_bytes();
        self.bytes += size;
        self.undo.push_back((cmd, size));
        while self.bytes > self.limit && self.undo.len() > 1 {
            if let Some((_, size)) = self.undo.pop_front() {
                self.bytes -= size;
            }
        }
    }

    fn clear_redo(&mut self) {
        self.bytes -= self.redo.iter().map(|(_, s)| s).sum::<usize>();
        self.redo.clear();
    }

    pub fn apply(&mut self, doc: &mut Document, cmd: Command) -> Result<(), CommandError> {
        let inverse = cmd.apply(doc)?;
        self.push_undo(inverse);
        self.clear_redo();
        Ok(())
    }

    /// Apply `cmd` as part of the last undo step instead of as a new one, so that
    /// undo goes back to before both. Used to make a run of typing one step.
    pub fn apply_merged(&mut self, doc: &mut Document, cmd: Command) -> Result<(), CommandError> {
        if self.undo.is_empty() {
            return self.apply(doc, cmd);
        }
        cmd.apply(doc)?;
        self.clear_redo();
        Ok(())
    }

    /// Returns false when there is nothing to undo.
    pub fn undo(&mut self, doc: &mut Document) -> bool {
        match self.undo.pop_back() {
            Some((cmd, size)) => {
                let redo = cmd.apply(doc).expect("an inverse command always applies");
                let redo_size = redo.approx_bytes();
                self.bytes = self.bytes - size + redo_size;
                self.redo.push((redo, redo_size));
                true
            }
            None => false,
        }
    }

    /// Returns false when there is nothing to redo.
    pub fn redo(&mut self, doc: &mut Document) -> bool {
        match self.redo.pop() {
            Some((cmd, size)) => {
                let undo = cmd.apply(doc).expect("a redo command always applies");
                let undo_size = undo.approx_bytes();
                self.bytes = self.bytes - size + undo_size;
                self.undo.push_back((undo, undo_size));
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
