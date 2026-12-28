//! Track Changes (P18-S2).
//!
//! The document always holds the text and figures as they are *now*, so
//! calculation, layout and every other command need not know about revisions.
//! [`Review`] holds what is needed to get back: for each block a [`Track`]
//! that says which of its characters are new and which were taken away, for
//! each table the rows and columns added and removed, and for each changed cell
//! what it held. Hence accepting everything only drops the records, and
//! rejecting everything gives the document tracking began with.
//!
//! Records are net: a letter typed and deleted again leaves nothing, and a cell
//! changed back to what it held is no change.
//!
//! - `text.rs` keeps the text records in step with an edit,
//! - `tables.rs` those of rows, columns and cells, `ranges.rs` the ranges they pull in,
//! - `resolve.rs` lists, accepts and rejects changes.
//!
//! **Automatic range changes.** Deleting a row pulls the corners of ranges off
//! it (`restructure`). That is no change of the user's: `full_*` keep such a
//! range as it would be without the pending deletions, and bringing a row back
//! puts it back into every range it was in.
//!
//! Not tracked: page setup, styles, table looks, number formats, column widths,
//! chart settings, moved rows and columns, data tables added or removed.

mod markup;
mod ranges;
mod resolve;
mod tables;
mod text;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::chart::{ChartRange, ChartSpec};
use crate::ids::{BlockId, ChartId, ColId, RowId, TableId};
use crate::{Block, BlockKind, Cell, CellInput, Column, Command, CommandError, Document, Rule, Run, Table, TextStyle};

pub use markup::{COLORS, CellMarkup, Markup, markup};
pub use resolve::{Change, ChangeKind, Place, Refused, changes, original, resolve, resolve_all};

/// Who made a change and when (`YYYY-MM-DDTHH:MM:SSZ`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "Who", into = "Who")]
pub struct Stamp(Arc<Who>);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Who {
    pub author: String,
    pub at: String,
}

impl Stamp {
    pub fn new(author: impl Into<String>, at: impl Into<String>) -> Self {
        Self(Arc::new(Who { author: author.into(), at: at.into() }))
    }

    pub fn author(&self) -> &str {
        &self.0.author
    }

    pub fn at(&self) -> &str {
        &self.0.at
    }
}

impl From<Who> for Stamp {
    fn from(w: Who) -> Self {
        Self(Arc::new(w))
    }
}

impl From<Stamp> for Who {
    fn from(s: Stamp) -> Self {
        (*s.0).clone()
    }
}

/// A stretch of a block's text, in order. Characters still in the document are
/// only counted; what was taken away is kept here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Seg {
    Live {
        len: usize,
        /// Set when these characters are new.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ins: Option<Stamp>,
        /// The look they had before someone changed it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<(Stamp, TextStyle)>,
    },
    Gone { by: Stamp, runs: Vec<Run> },
    /// A block taken away: its text follows as `Gone` (or, when it was joined to
    /// the block before, as `Live`). A text block's kind is stored without its text.
    GoneBlock { by: Stamp, block: Block },
}

/// The changes of one block that is in the document: its own, and what was
/// taken away between it and the next block.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Track {
    /// The block is new; for a text block, rejecting it joins its text to the block before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ins: Option<Stamp>,
    /// The kind (heading level, alignment, style, picture size and so on)
    /// it had, without its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<(Stamp, BlockKind)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segs: Vec<Seg>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    #[default]
    Same,
    Ins(Stamp),
    Gone(Stamp),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoneRow {
    /// It was one of the header rows.
    pub header: bool,
    pub cells: Vec<(ColId, Cell)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoneCol {
    pub column: Column,
    pub cells: Vec<(RowId, Cell)>,
}

/// Rows and columns added to and removed from a table: every one, gone ones in
/// their place. An empty list means no change.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TableTrack {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<(RowId, Mark)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cols: Vec<(ColId, Mark)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gone_rows: BTreeMap<RowId, GoneRow>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gone_cols: BTreeMap<ColId, GoneCol>,
    /// How many header rows the original has, while rows wait for an answer or
    /// adding and deleting rows left another number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<u32>,
}

/// What a changed cell held.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellTrack {
    pub by: Stamp,
    pub was: CellInput,
    /// `was` without the pending deletions, as `full_cells`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full: Option<String>,
    /// `was` as it was shown then (a formula's result, formatted).
    pub shown: String,
}

pub type CellKey = (TableId, RowId, ColId);

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Review {
    /// Edits are being tracked.
    #[serde(default)]
    pub on: bool,
    /// What was taken away before the first block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub head: Vec<Seg>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<BlockId, Track>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tables: BTreeMap<TableId, TableTrack>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", with = "pairs")]
    pub cells: BTreeMap<CellKey, CellTrack>,
    #[serde(default, skip_serializing_if = "Rest::is_empty")]
    pub rest: Rest,
}

/// The parts of a review that few edits touch.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Rest {
    /// Tables and charts whose block was taken away.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gone_tables: BTreeMap<TableId, Table>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gone_charts: BTreeMap<ChartId, ChartSpec>,
    /// New table blocks that show a table which was there before (a data table).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub placed: BTreeSet<BlockId>,
    /// Formulas, chart ranges, names and rules whose ranges pending row and
    /// column deletions pulled in, as they were written.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", with = "pairs")]
    pub full_cells: BTreeMap<CellKey, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub full_charts: BTreeMap<ChartId, ChartRange>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub full_names: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_rules: Option<Vec<Rule>>,
}

impl TableTrack {
    fn rows_wait(&self) -> bool {
        self.rows.iter().any(|r| r.1 != Mark::Same)
    }
}

impl Rest {
    fn is_empty(&self) -> bool {
        *self == Rest::default()
    }
}

impl Review {
    /// No change is recorded.
    pub fn is_clean(&self) -> bool {
        self.head.is_empty() && self.blocks.is_empty() && self.tables.is_empty() && self.cells.is_empty() && self.rest.is_empty()
    }
}

/// JSON object keys must be strings, so maps with other keys are written as lists.
mod pairs {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<K: Serialize, V: Serialize, S: Serializer>(map: &BTreeMap<K, V>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(map)
    }

    pub fn deserialize<'de, K: Deserialize<'de> + Ord, V: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<K, V>, D::Error> {
        Ok(Vec::<(K, V)>::deserialize(d)?.into_iter().collect())
    }
}

/// The part of a review that one edit changed: new values, `None` for "no record".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Delta {
    on: Option<bool>,
    head: Option<Vec<Seg>>,
    blocks: Vec<(BlockId, Option<Track>)>,
    tables: Vec<(TableId, Option<TableTrack>)>,
    cells: Vec<(CellKey, Option<CellTrack>)>,
    rest: Option<Box<Rest>>,
}

fn map_delta<K: Ord + Copy, V: Clone + PartialEq>(old: &BTreeMap<K, V>, new: &BTreeMap<K, V>) -> Vec<(K, Option<V>)> {
    let gone = old.keys().filter(|k| !new.contains_key(k)).map(|k| (*k, None));
    let set = new.iter().filter(|(k, v)| old.get(k) != Some(v)).map(|(k, v)| (*k, Some(v.clone())));
    gone.chain(set).collect()
}

fn map_swap<K: Ord + Copy, V>(map: &mut BTreeMap<K, V>, delta: Vec<(K, Option<V>)>) -> Vec<(K, Option<V>)> {
    delta
        .into_iter()
        .map(|(k, v)| {
            (k, match v {
                Some(v) => map.insert(k, v),
                None => map.remove(&k),
            })
        })
        .collect()
}

impl Delta {
    pub fn between(old: &Review, new: &Review) -> Self {
        Delta {
            on: (old.on != new.on).then_some(new.on),
            head: (old.head != new.head).then(|| new.head.clone()),
            blocks: map_delta(&old.blocks, &new.blocks),
            tables: map_delta(&old.tables, &new.tables),
            cells: map_delta(&old.cells, &new.cells),
            rest: (old.rest != new.rest).then(|| Box::new(new.rest.clone())),
        }
    }

    fn is_empty(&self) -> bool {
        *self == Delta::default()
    }

    /// Apply to the document's review; returns the inverse.
    pub(crate) fn swap(self, doc: &mut Document) -> Delta {
        let mut r = doc.review.take().unwrap_or_default();
        let inverse = Delta {
            on: self.on.map(|v| std::mem::replace(&mut r.on, v)),
            head: self.head.map(|v| std::mem::replace(&mut r.head, v)),
            blocks: map_swap(&mut r.blocks, self.blocks),
            tables: map_swap(&mut r.tables, self.tables),
            cells: map_swap(&mut r.cells, self.cells),
            rest: self.rest.map(|v| Box::new(std::mem::replace(&mut r.rest, *v))),
        };
        doc.review = (r.on || !r.is_clean()).then_some(r);
        inverse
    }

    pub(crate) fn approx_bytes(&self) -> usize {
        let segs = |s: &[Seg]| s.iter().map(|s| match s {
            Seg::Gone { runs, .. } => 48 + crate::command::runs_bytes(runs),
            _ => 96,
        }).sum::<usize>();
        self.head.as_deref().map_or(0, segs)
            + self.blocks.iter().map(|(_, t)| 64 + t.as_ref().map_or(0, |t| segs(&t.segs))).sum::<usize>()
            + self.tables.iter().map(|(_, t)| 64 + t.as_ref().map_or(0, table_track_bytes)).sum::<usize>()
            + 128 * self.cells.len()
            + self.rest.as_ref().map_or(0, |r| {
                128 + r.gone_tables.values().map(crate::command::table_bytes).sum::<usize>() + 96 * r.full_cells.len()
            })
    }
}

fn table_track_bytes(t: &TableTrack) -> usize {
    40 * (t.rows.len() + t.cols.len())
        + t.gone_rows.values().map(|r| 80 * r.cells.len()).sum::<usize>()
        + t.gone_cols.values().map(|c| 80 * c.cells.len()).sum::<usize>()
}

/// Parts of the document replaced at once, for accepting and rejecting changes.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Swap {
    /// From this block index, this many blocks become these.
    blocks: Option<(usize, usize, Vec<Block>)>,
    tables: Vec<(TableId, Option<Table>)>,
    charts: Vec<(ChartId, Option<ChartSpec>)>,
    names: Option<BTreeMap<String, String>>,
    rules: Option<Vec<Rule>>,
    review: Delta,
}

impl Swap {
    /// What turns `old` into `new` (only the parts above are compared).
    pub fn between(old: &Document, new: &Document) -> Self {
        let blocks = (old.blocks != new.blocks).then(|| {
            let (p, s) = text::common(&old.blocks, &new.blocks);
            (p, old.blocks.len() - p - s, new.blocks[p..new.blocks.len() - s].to_vec())
        });
        let none = Review::default();
        Swap {
            blocks,
            tables: map_delta(&old.tables, &new.tables),
            charts: map_delta(&old.charts, &new.charts),
            names: (old.names != new.names).then(|| new.names.clone()),
            rules: (old.rules != new.rules).then(|| new.rules.clone()),
            review: Delta::between(old.review.as_deref().unwrap_or(&none), new.review.as_deref().unwrap_or(&none)),
        }
    }

    pub(crate) fn swap(self, doc: &mut Document) -> Result<Swap, CommandError> {
        let blocks = match self.blocks {
            Some((at, n, new)) => {
                if at + n > doc.blocks.len() {
                    return Err(CommandError::OutOfRange(at + n));
                }
                let len = new.len();
                Some((at, len, doc.blocks.splice(at..at + n, new).collect()))
            }
            None => None,
        };
        Ok(Swap {
            blocks,
            tables: map_swap(&mut doc.tables, self.tables),
            charts: map_swap(&mut doc.charts, self.charts),
            names: self.names.map(|n| std::mem::replace(&mut doc.names, n)),
            rules: self.rules.map(|r| std::mem::replace(&mut doc.rules, r)),
            review: self.review.swap(doc),
        })
    }

    pub(crate) fn approx_bytes(&self) -> usize {
        self.blocks.as_ref().map_or(0, |b| b.2.iter().map(|b| crate::command::kind_bytes(&b.kind)).sum())
            + self.tables.iter().map(|(_, t)| t.as_ref().map_or(64, crate::command::table_bytes)).sum::<usize>()
            + 512 * self.charts.len()
            + self.review.approx_bytes()
    }
}

/// Turn tracking on or off.
pub fn set_tracking(doc: &Document, on: bool) -> Command {
    let old = doc.review.as_deref().cloned().unwrap_or_default();
    let new = Review { on, ..old.clone() };
    Command::SetTracks { delta: Box::new(Delta::between(&old, &new)) }
}

fn flatten(cmd: Command, out: &mut Vec<Command>) {
    match cmd {
        Command::Batch(list) => list.into_iter().for_each(|c| flatten(c, out)),
        c => out.push(c),
    }
}

/// The cells whose input `cmd` sets: the session looks up what they show before the edit.
pub fn cells_set(cmd: &Command, out: &mut Vec<CellKey>) {
    match cmd {
        Command::Batch(list) => list.iter().for_each(|c| cells_set(c, out)),
        Command::SetCell { table, row, col, .. } => out.push((*table, *row, *col)),
        _ => {}
    }
}

/// Whether edits to `doc` must go through [`apply`].
pub fn active(doc: &Document) -> bool {
    doc.review.is_some()
}

/// Apply `cmd` and keep the review in step: with tracking on the edit is
/// recorded as made by `stamp`; with tracking off it is applied to the original
/// as well, so it is no change. Returns the inverse, which also puts the
/// review back. On error the document is unchanged.
pub fn apply(doc: &mut Document, cmd: Command, stamp: &Stamp, shown: &dyn Fn(CellKey) -> String) -> Result<Command, CommandError> {
    let mut parts = Vec::new();
    flatten(cmd, &mut parts);
    if doc.review.is_none() || parts.iter().any(|c| matches!(c, Command::SetTracks { .. } | Command::Swap { .. })) {
        return Command::Batch(parts).apply(doc);
    }
    let old_review = doc.review.clone().unwrap_or_default();
    let on = old_review.on;
    let touches_blocks = parts.iter().any(|c| {
        matches!(
            c,
            Command::SetBlock { .. }
                | Command::InsertBlock { .. }
                | Command::RemoveBlock { .. }
                | Command::MoveBlock { .. }
                | Command::AddTable { .. }
                | Command::RemoveTable { .. }
                | Command::PlaceTable { .. }
                | Command::UnplaceTable { .. }
        )
    });
    // Typing changes one block: only that one is kept to compare.
    let single = match parts.as_slice() {
        [Command::SetBlock { id, .. }] => doc.block_index(*id),
        _ => None,
    };
    let old_blocks = match single {
        Some(i) => doc.blocks[i..=i].to_vec(),
        None if touches_blocks => doc.blocks.clone(),
        None => Vec::new(),
    };
    let mut edit = tables::Edit::new(doc, &parts);
    let mut inverses = Vec::with_capacity(parts.len());
    for c in parts {
        match c.apply(doc) {
            Ok(inv) => {
                edit.saw(doc, &inv);
                inverses.push(inv);
            }
            Err(e) => {
                for inv in inverses.into_iter().rev() {
                    inv.apply(doc).expect("an inverse command always applies");
                }
                return Err(e);
            }
        }
    }
    let mut review = old_review.clone();
    match single {
        Some(i) => text::advance_block(&mut review, &old_blocks[0], &doc.blocks[i], on.then_some(stamp)),
        None if touches_blocks => text::advance(&mut review, &old_blocks, &doc.blocks, on.then_some(stamp)),
        None => {}
    }
    edit.finish(doc, &mut review, stamp, shown);
    inverses.reverse();
    let mut delta = Delta::between(&old_review, &review);
    // Later typing in this block may join this undo step (`History::applied`),
    // so the step always holds the block's record as it was.
    if let Some(i) = single
        && delta.blocks.is_empty()
    {
        let id = doc.blocks[i].id;
        delta.blocks.push((id, review.blocks.get(&id).cloned()));
    }
    if !delta.is_empty() {
        inverses.insert(0, Command::SetTracks { delta: Box::new(delta.swap(doc)) });
    }
    Ok(Command::Batch(inverses))
}
