//! Data tables (P11-S10): tables with no place on the page, their tab order and
//! colours, placing one, and who uses a table.

use ledger_model::formula::map_refs;
use ledger_model::{BlockId, BlockKind, CellInput, Column, Command, Rgb, Run, Table, TableId, TableKind};

use super::Session;

impl Session {
    pub fn is_placed(&self, table: TableId) -> bool {
        self.doc.blocks.iter().any(|b| b.kind == BlockKind::Table { table })
    }

    /// The tables on the page in document order, then the data tables (with
    /// the block id 0, which no block has).
    pub fn tables_in_order(&self) -> Vec<(BlockId, TableId)> {
        let mut out: Vec<(BlockId, TableId)> = self
            .doc
            .blocks
            .iter()
            .filter_map(|b| match b.kind {
                BlockKind::Table { table } => Some((b.id, table)),
                _ => None,
            })
            .collect();
        out.extend(self.tabs().into_iter().filter(|&t| !self.is_placed(t)).map(|t| (BlockId(0), t)));
        out
    }

    /// Every table, in the order of the data view's tabs.
    pub fn tabs(&self) -> Vec<TableId> {
        let mut out: Vec<TableId> =
            self.doc.tab_order.iter().copied().filter(|id| self.doc.tables.contains_key(id)).collect();
        let rest: Vec<TableId> = self.doc.tables.keys().copied().filter(|id| !out.contains(id)).collect();
        out.extend(rest);
        out
    }

    /// A new table that is not on the page.
    pub fn new_data_table(&mut self) -> Option<TableId> {
        let name = (1..).map(|i| format!("Data{i}")).find(|n| self.doc.table_by_name(n).is_none())?;
        let ids = &mut self.doc.ids;
        let table = Table {
            id: ids.table(),
            name,
            kind: TableKind::Computational,
            rows: (0..30).map(|_| ids.row()).collect(),
            columns: (0..8).map(|_| Column::new(ids.col())).collect(),
            header_rows: 1,
            style: Default::default(),
            merges: vec![],
            cells: Default::default(),
        };
        let id = table.id;
        self.apply(Command::AddDataTable { table }).ok()?;
        Some(id)
    }

    /// Put a data table on the page, after `after` or at the end.
    pub fn place_table(&mut self, table: TableId, after: Option<BlockId>) -> Option<BlockId> {
        if self.is_placed(table) || !self.doc.tables.contains_key(&table) {
            return None;
        }
        let index = after.and_then(|a| self.doc.block_index(a)).map_or(self.doc.blocks.len(), |i| i + 1);
        let block = self.doc.ids.block();
        self.apply(Command::PlaceTable { index, block, id: table }).ok()?;
        Some(block)
    }

    /// Move a tab one place left (`false`) or right.
    pub fn move_tab(&mut self, table: TableId, right: bool) -> bool {
        let mut order = self.tabs();
        let Some(i) = order.iter().position(|&t| t == table) else { return false };
        let to = if right { i + 1 } else { i.wrapping_sub(1) };
        if to >= order.len() {
            return false;
        }
        order.swap(i, to);
        self.apply(Command::SetTabs { order, colors: self.doc.tab_colors.clone() }).is_ok()
    }

    pub fn color_tab(&mut self, table: TableId, color: Option<Rgb>) -> bool {
        let mut colors = self.doc.tab_colors.clone();
        match color {
            Some(c) => colors.insert(table, c),
            None => colors.remove(&table),
        };
        colors != self.doc.tab_colors && self.apply(Command::SetTabs { order: self.tabs(), colors }).is_ok()
    }

    pub fn rename_table(&mut self, table: TableId, name: &str) -> bool {
        if self.doc.tables.get(&table).is_none_or(|t| t.name == name) {
            return false;
        }
        if let Some(problem) = self.table_name_problem(name, Some(table)) {
            self.notice = Some(super::Notice::Error(problem));
            return false;
        }
        self.apply(Command::RenameTable { id: table, name: name.into() }).is_ok()
    }

    pub fn delete_table(&mut self, table: TableId) -> bool {
        self.apply(Command::RemoveTable { id: table }).is_ok()
    }

    /// What would break if `table` were deleted, in words.
    pub fn users_of(&self, table: TableId) -> Vec<String> {
        let uses = |own: Option<TableId>, text: &str| {
            let mut found = false;
            map_refs(text, |r| {
                found |= r.table.or(own) == Some(table);
                String::new()
            });
            found
        };
        let mut out: Vec<String> = vec![];
        for t in self.doc.tables.values().filter(|t| t.id != table) {
            let formula = t.cells.values().any(|c| matches!(&c.input, CellInput::Formula(f) if uses(Some(t.id), f)));
            if formula {
                out.push(format!("formulas in {}", t.name));
            }
        }
        out.extend(self.doc.names.iter().filter(|(_, r)| uses(None, r)).map(|(n, _)| format!("the name {n}")));
        let charts = self.doc.charts.values().filter(|c| c.range.table == table).count();
        if charts > 0 {
            out.push(format!("{charts} chart(s)"));
        }
        let field = self.doc.blocks.iter().any(|b| match &b.kind {
            BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => {
                para.runs.iter().any(|r| matches!(r, Run::Field { table: t, .. } if *t == table))
            }
            _ => false,
        });
        if field {
            out.push("fields in the text".into());
        }
        out
    }

    /// The data tables the formula of a cell refers to.
    pub fn data_tables_used(&self, table: TableId, formula: &str) -> Vec<TableId> {
        let mut out = vec![];
        map_refs(formula, |r| {
            if let Some(t) = r.table.filter(|&t| t != table && !self.is_placed(t) && self.doc.tables.contains_key(&t))
                && !out.contains(&t)
            {
                out.push(t);
            }
            String::new()
        });
        out
    }
}
