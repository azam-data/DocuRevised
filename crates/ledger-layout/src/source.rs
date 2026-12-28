//! The document as one Typst file per block (P8-S2).
//!
//! `main.typ` holds the prelude, the page setup and one `#include` per block;
//! each block lives in `b{id}.typ`. Typst evaluates and caches every file on
//! its own, so typing in one paragraph re-evaluates that paragraph's file only,
//! instead of the whole 1.6 MB source of a 200-page report.
//!
//! [`SourceCache`] keeps each block's file between edits and rebuilds it only
//! when the block, or something it shows (a table, its calculated values, a
//! field's value, a chart), changed. Every file carries its source map: where
//! each string literal starts and which characters of the model it holds, so a
//! glyph on the page leads back to a block and a character offset.

use std::collections::HashMap;
use std::sync::Arc;

use ledger_calc::{Calc, show};
use ledger_model::{Block, BlockKind, ChartId, ChartSpec, ColId, Document, PageSetup, RowId, Run, Table, TableId};

use crate::{Ctx, PRELUDE, block_part};

/// What a string literal in a block's file holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Characters `start..` of a paragraph or heading (fields count as one character).
    Text { start: usize, text: String },
    /// The live field at character `at`.
    Field { at: usize },
    /// A table cell's shown text.
    Cell { row: RowId, col: ColId, text: String },
    /// A line of a contents block that leads to block `to` (P9-S5).
    Link { to: u64 },
}

/// One string literal: its opening quote's byte offset in the block's file.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub at: usize,
    pub target: Target,
}

/// One block's Typst file.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub block: u64,
    pub text: String,
    pub map: Vec<Piece>,
    /// A section break's page rules (P9-S6), which `main` sets after the block.
    pub section: Option<crate::running::Section>,
    /// The block's footnotes (P9-S5): a window compile counts on after those
    /// before it, and sets those of its first page that come before it.
    pub notes: Vec<String>,
}

/// The first line of every block file: the prelude's helpers.
pub const PART_HEADER: &str = "#import \"/prelude.typ\": *\n";

impl Part {
    /// The file name this part is compiled as.
    pub fn file_name(&self) -> String {
        format!("b{}.typ", self.block)
    }
}

/// The whole document as files: `main` includes each part in order.
#[derive(Debug, Clone)]
pub struct DocSource {
    pub main: String,
    pub parts: Vec<Arc<Part>>,
    pub page: PageSetup,
    /// The style rules (P9-S1), after the page setup in `main`.
    pub styles: String,
    /// Picture files (P9-S3).
    pub assets: Arc<crate::Assets>,
    /// Title, report date and pictures for headers and footers (P9-S6).
    pub fields: crate::running::Fields,
}

impl DocSource {
    /// The same document as one file, as [`crate::typst_source`] writes it.
    pub fn single(&self) -> String {
        let mut out = String::from(PRELUDE);
        out.push('\n');
        out.push_str(&crate::page_setup_full(&self.page, &self.fields, None));
        out.push_str(&self.styles);
        for p in &self.parts {
            out.push('\n');
            out.push_str(&p.text[PART_HEADER.len()..]);
            if let Some(s) = &p.section {
                out.push_str(&s.text(&self.fields, None));
            }
        }
        out.push_str(crate::running::END_MARK);
        out
    }

    /// What a window compile must find unchanged to reuse the last layout:
    /// the rules before the first block.
    pub(crate) fn head_key(&self) -> String {
        format!("{}{}", crate::page_setup_full(&self.page, &self.fields, None), self.styles)
    }
}

/// What a block's file depends on; equal keys mean the file is still right.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    kind: BlockKind,
    /// Field values shown in a paragraph or heading.
    fields: Vec<String>,
    /// Tables shown (a table block, or a chart's source), with their value revisions.
    tables: Vec<(TableId, Option<Table>, u64)>,
    charts: Vec<Option<ChartSpec>>,
    /// The list marker (P9-S2), which depends on the blocks before.
    marker: Option<String>,
}

fn key(doc: &Document, calc: &Calc, ctx: &Ctx, block: &Block) -> Key {
    let mut k = Key { kind: block.kind.clone(), fields: vec![], tables: vec![], charts: vec![], marker: ctx.of(block.id) };
    let table = |k: &mut Key, t: TableId| k.tables.push((t, doc.tables.get(&t).cloned(), calc.table_revision(t)));
    let chart = |k: &mut Key, c: ChartId| {
        let spec = doc.charts.get(&c).cloned();
        if let Some(s) = &spec {
            table(k, s.range.table);
        }
        k.charts.push(spec);
    };
    match &block.kind {
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => {
            for r in &para.runs {
                match r {
                    Run::Field { table, row, col } => k.fields.push(show::field_text(doc, calc, *table, *row, *col)),
                    Run::Ref { block, .. } => k.fields.push(ctx.ref_text(doc, *block)),
                    Run::Text { .. } | Run::Note { .. } => {}
                }
            }
        }
        BlockKind::Table { table: t } => table(&mut k, *t),
        BlockKind::Chart { chart: c } => chart(&mut k, *c),
        BlockKind::Columns { left, right } => {
            for c in [left, right].into_iter().flatten().filter_map(|c| c.chart()) {
                chart(&mut k, c);
            }
        }
        BlockKind::Contents { contents } => {
            k.fields = ledger_model::contents::entries(doc, *contents).into_iter().map(|e| e.text).collect();
        }
        BlockKind::PageBreak | BlockKind::Image { .. } | BlockKind::SectionBreak { .. } | BlockKind::Shape { .. } => {}
    }
    k
}

/// True when `k` still describes `block`; compares without copying tables.
fn same(k: &Key, doc: &Document, calc: &Calc, ctx: &Ctx, block: &Block) -> bool {
    if k.kind != block.kind || k.marker != ctx.of(block.id) {
        return false;
    }
    let tables_same = k.tables.iter().all(|(id, t, rev)| doc.tables.get(id) == t.as_ref() && calc.table_revision(*id) == *rev);
    let charts_same = k.charts.iter().zip(charts_of(&block.kind)).all(|(a, c)| a.as_ref() == doc.charts.get(&c));
    let fields_same = match &block.kind {
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => para
            .runs
            .iter()
            .filter_map(|r| match r {
                Run::Field { table, row, col } => Some(show::field_text(doc, calc, *table, *row, *col)),
                Run::Ref { block, .. } => Some(ctx.ref_text(doc, *block)),
                Run::Text { .. } | Run::Note { .. } => None,
            })
            .eq(k.fields.iter().cloned()),
        BlockKind::Contents { contents } => {
            ledger_model::contents::entries(doc, *contents).into_iter().map(|e| e.text).eq(k.fields.iter().cloned())
        }
        _ => true,
    };
    tables_same && charts_same && fields_same && k.charts.len() == charts_of(&block.kind).len()
}

fn charts_of(kind: &BlockKind) -> Vec<ChartId> {
    match kind {
        BlockKind::Chart { chart } => vec![*chart],
        BlockKind::Columns { left, right } => [left, right].into_iter().flatten().filter_map(|c| c.chart()).collect(),
        _ => vec![],
    }
}

fn new_part(doc: &Document, calc: &Calc, ctx: &Ctx, block: &Block) -> Part {
    let (text, map) = block_part(doc, calc, ctx, block);
    Part {
        block: block.id.0,
        text: format!("{PART_HEADER}{text}"),
        map: map.into_iter().map(|p| Piece { at: p.at + PART_HEADER.len(), ..p }).collect(),
        notes: ledger_model::contents::block_notes(&block.kind),
        section: crate::running::section_of(&block.kind),
    }
}

/// Block files kept between edits.
#[derive(Default)]
pub struct SourceCache {
    parts: HashMap<u64, (Key, Arc<Part>)>,
    /// Blocks rebuilt by the last [`SourceCache::build`].
    pub rebuilt: usize,
}

impl SourceCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The document's files, rebuilding only the blocks that changed.
    pub fn build(&mut self, doc: &Document, calc: &Calc) -> DocSource {
        let mut main = String::with_capacity(64 + doc.blocks.len() * 24);
        main.push_str(PRELUDE);
        main.push('\n');
        let fields = crate::running::Fields::of(doc);
        main.push_str(&crate::page_setup_full(&doc.page, &fields, None));
        let styles = crate::styles_source(&doc.styles);
        main.push_str(&styles);
        let mut parts = Vec::with_capacity(doc.blocks.len());
        let mut old = std::mem::take(&mut self.parts);
        let ctx = Ctx::new(doc);
        self.rebuilt = 0;
        for block in &doc.blocks {
            let (k, part) = match old.remove(&block.id.0) {
                Some((k, part)) if same(&k, doc, calc, &ctx, block) => {
                    // A kept file must be what would be written now (P15-S2).
                    #[cfg(debug_assertions)]
                    if doc.blocks.len() <= 200 {
                        assert!(*part == new_part(doc, calc, &ctx, block), "stale source of block {}", block.id.0);
                    }
                    (k, part)
                }
                _ => {
                    self.rebuilt += 1;
                    (key(doc, calc, &ctx, block), Arc::new(new_part(doc, calc, &ctx, block)))
                }
            };
            main.push_str(&format!("\n#include \"{}\"\n", part.file_name()));
            if let Some(s) = &part.section {
                main.push_str(&s.text(&fields, None));
            }
            self.parts.insert(block.id.0, (k, part.clone()));
            parts.push(part);
        }
        main.push_str(crate::running::END_MARK);
        DocSource { main, parts, page: doc.page.clone(), styles, assets: Arc::new(crate::Assets::of_media(doc)), fields }
    }
}
