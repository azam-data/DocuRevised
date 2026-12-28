use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::ids::{ColId, RowId, TableId};

/// Plain Word-style table, or a live spreadsheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableKind {
    /// Text and formatting only: no formulas, nothing references it.
    Presentation,
    /// Values and formulas, referenceable from other tables, charts and text.
    Computational,
}

/// What the user typed into a cell. Results of formulas are not stored here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum CellInput {
    /// Empty. Not the same as zero: COUNT and AVERAGE skip it.
    Blank,
    Number(f64),
    Text(String),
    Bool(bool),
    Date(NaiveDate),
    /// Formula text as the user wrote it, including the leading `=`.
    /// From P3 on, references are stored by id; until then this is plain text.
    Formula(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub input: CellInput,
    /// Number format code, for example `#,##0.00`. `None` uses the column's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// An input that roll forward to the next period clears (P9-S7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub roll_clear: bool,
    /// A check cell (P9-S8): its value must be zero; shown green or red.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub check: bool,
    /// Fill colour (P9-S12), over the table's shading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<crate::Rgb>,
    /// Lines on the cell's edges (P9-S12), over the table's borders.
    #[serde(default, skip_serializing_if = "CellBorders::is_empty")]
    pub borders: CellBorders,
    /// Only in a marked-up document (`review::markup`), never saved.
    #[serde(skip)]
    pub markup: Option<Box<crate::review::CellMarkup>>,
}

impl Cell {
    pub fn new(input: CellInput) -> Self {
        Self { input, format: None, roll_clear: false, check: false, fill: None, borders: CellBorders::default(), markup: None }
    }

    /// Nothing typed, no own format, look or marks: the same as no cell.
    pub fn is_empty(&self) -> bool {
        self.input == CellInput::Blank
            && self.format.is_none()
            && !self.roll_clear
            && !self.check
            && self.fill.is_none()
            && self.borders.is_empty()
    }
}

/// How a cell edge is drawn (P9-S12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    /// Two thin lines, as under a total.
    Double,
}

impl LineStyle {
    pub const ALL: [LineStyle; 4] = [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted, LineStyle::Double];

    pub fn name(self) -> &'static str {
        match self {
            LineStyle::Solid => "Solid",
            LineStyle::Dashed => "Dashed",
            LineStyle::Dotted => "Dotted",
            LineStyle::Double => "Double",
        }
    }
}

/// One edge line: style, width in eighths of a point (Word's unit: 4 is
/// half a point) and colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    #[serde(default)]
    pub style: LineStyle,
    pub eighths: u8,
    pub color: crate::Rgb,
}

impl Edge {
    /// A thin black line.
    pub const THIN: Edge = Edge { style: LineStyle::Solid, eighths: 4, color: crate::Rgb(0, 0, 0) };

    pub fn points(self) -> f32 {
        f32::from(self.eighths) / 8.0
    }
}

/// A cell's own edge lines; `None` leaves the table's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CellBorders {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<Edge>,
}

impl CellBorders {
    pub fn is_empty(&self) -> bool {
        *self == CellBorders::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub id: ColId,
    /// Relative width (Typst `fr`). `None` = fit to content, the default (P0-S1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
    /// Default number format for the column's cells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// Horizontal alignment. `None` = automatic: numbers right, text left,
    /// header rows centred.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<HAlign>,
}

impl Column {
    /// A column that fits its content, with no format and automatic alignment.
    pub fn new(id: ColId) -> Self {
        Self { id, weight: None, format: None, align: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HAlign {
    Left,
    Center,
    Right,
}

/// Which lines a table draws.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Borders {
    /// Every cell boxed.
    #[default]
    Grid,
    /// Lines between rows only, plus a heavier line under the header (finance style).
    Rows,
    /// The outer frame and the line under the header.
    Outline,
    None,
}

/// Which rows are shaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shading {
    None,
    /// Header rows grey.
    #[default]
    Header,
    /// Header rows grey and every other body row tinted.
    Banded,
}

/// How a table looks; nothing here changes its values.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TableStyle {
    /// Font size in points. `None` = the document's table size (body size − 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_pt: Option<f32>,
    #[serde(default)]
    pub borders: Borders,
    #[serde(default)]
    pub shading: Shading,
    /// Caption above the table's right edge, for example "figures in million".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The last row is a totals row: shaded darker than the header, bold, with
    /// a heavy line above it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub total_row: bool,
    /// The last column is a totals column: shaded, bold, heavy line on its left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub total_col: bool,
    /// Footing check (P9-S8): the totals row must equal the sum of the
    /// numbers shown above it, after rounding.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub footing: bool,
    /// Shown numbers divided by a thousand, million, lakh or crore (P9-S8).
    /// `None` uses the document's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_unit: Option<crate::DisplayUnit>,
}

impl TableStyle {
    /// Is the cell at (`r`, `c`) in a totals row or column?
    pub fn is_total(&self, nrows: usize, ncols: usize, r: usize, c: usize) -> bool {
        (self.total_row && nrows > 1 && r + 1 == nrows) || (self.total_col && ncols > 1 && c + 1 == ncols)
    }

    /// The display unit in force: the table's, else the document's.
    pub fn unit_in(&self, doc_unit: Option<crate::DisplayUnit>) -> crate::DisplayUnit {
        self.display_unit.or(doc_unit).unwrap_or_default()
    }

    /// The unit caption shown: the table's own text, else the display unit's.
    pub fn caption_in(&self, doc_unit: Option<crate::DisplayUnit>) -> Option<String> {
        self.unit.clone().or_else(|| self.unit_in(doc_unit).caption().map(String::from))
    }

    pub const MIN_FONT_PT: f32 = 7.0;
    pub const MAX_FONT_PT: f32 = 24.0;
}

/// Header cells merged across columns: the cell at (`row`, `col`) covers
/// `span` columns in display order, starting at `col`. Only header rows merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Merge {
    pub row: RowId,
    pub col: ColId,
    pub span: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub id: TableId,
    /// Name shown in formulas, for example `Deposits`. Unique within a document.
    pub name: String,
    pub kind: TableKind,
    /// Rows in display order.
    pub rows: Vec<RowId>,
    /// Columns in display order.
    pub columns: Vec<Column>,
    /// Number of header rows, repeated on every page.
    pub header_rows: u32,
    #[serde(default)]
    pub style: TableStyle,
    /// Merged header cells. A merge whose row or first column is deleted is
    /// ignored (and returns with undo); spans are clipped to the table.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merges: Vec<Merge>,
    /// Non-blank cells, keyed by stable ids.
    #[serde(with = "cell_map")]
    pub cells: BTreeMap<(RowId, ColId), Cell>,
}

impl Table {
    pub fn row_index(&self, row: RowId) -> Option<usize> {
        self.rows.iter().position(|r| *r == row)
    }

    pub fn col_index(&self, col: ColId) -> Option<usize> {
        self.columns.iter().position(|c| c.id == col)
    }

    pub fn cell(&self, row: RowId, col: ColId) -> Option<&Cell> {
        self.cells.get(&(row, col))
    }

    /// Merges in effect, as display positions (row, first column, last column):
    /// header rows only, at least two columns, clipped to the table, and not
    /// overlapping an earlier merge in the same row.
    pub fn merged_spans(&self) -> Vec<(usize, usize, usize)> {
        let mut out: Vec<(usize, usize, usize)> = vec![];
        for m in &self.merges {
            let (Some(r), Some(c)) = (self.row_index(m.row), self.col_index(m.col)) else {
                continue;
            };
            let last = (c + m.span.max(1) as usize - 1).min(self.columns.len() - 1);
            let overlaps = out.iter().any(|&(r2, a, b)| r2 == r && c <= b && a <= last);
            if r < self.header_rows as usize && last > c && !overlaps {
                out.push((r, c, last));
            }
        }
        out
    }

    /// The cell at display position (row, column), 0-based.
    pub fn cell_at(&self, row: usize, col: usize) -> Option<&Cell> {
        let r = *self.rows.get(row)?;
        let c = self.columns.get(col)?.id;
        self.cell(r, c)
    }
}

/// JSON object keys must be strings, so cells are written as a list.
mod cell_map {
    use super::*;
    use serde::{Deserializer, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Entry {
        row: RowId,
        col: ColId,
        #[serde(flatten)]
        cell: Cell,
    }

    pub fn serialize<S: Serializer>(
        map: &BTreeMap<(RowId, ColId), Cell>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let entries: Vec<Entry> = map
            .iter()
            .map(|((row, col), cell)| Entry { row: *row, col: *col, cell: cell.clone() })
            .collect();
        entries.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<BTreeMap<(RowId, ColId), Cell>, D::Error> {
        let entries = Vec::<Entry>::deserialize(d)?;
        Ok(entries.into_iter().map(|e| ((e.row, e.col), e.cell)).collect())
    }
}
