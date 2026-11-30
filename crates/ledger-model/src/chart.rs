//! What a chart shows and where its data comes from (P5-S1).
//!
//! A chart reads a rectangle of one table, given by its corner rows and
//! columns (stable ids, like a formula range), so rows inserted inside the
//! rectangle join the chart. The rectangle's first column holds the category
//! labels; every further column is one series, named by the table's last
//! header row. Header rows inside the rectangle are skipped.

use serde::{Deserialize, Serialize};

use crate::ids::{ChartId, ColId, RowId, TableId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    #[default]
    Column,
    Bar,
    Line,
    Pie,
    /// Columns and lines on one value axis; see [`ChartSpec::line_series`].
    Combo,
}

impl ChartKind {
    pub const ALL: [ChartKind; 5] = [Self::Column, Self::Bar, Self::Line, Self::Pie, Self::Combo];

    pub fn label(self) -> &'static str {
        match self {
            Self::Column => "Column",
            Self::Bar => "Bar",
            Self::Line => "Line",
            Self::Pie => "Pie",
            Self::Combo => "Line and column",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegendPos {
    None,
    #[default]
    Bottom,
    Right,
}

/// A horizontal reference line at a fixed value (vertical in a bar chart),
/// such as a regulatory minimum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitLine {
    pub value: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// A rectangle of a table: rows `top..=bottom`, columns `left..=right`, in the
/// table's current order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartRange {
    pub table: TableId,
    pub top: RowId,
    pub bottom: RowId,
    pub left: ColId,
    pub right: ColId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "ChartFile")]
pub struct ChartSpec {
    pub id: ChartId,
    pub title: String,
    pub kind: ChartKind,
    pub range: ChartRange,
    /// Rows inside the range that the chart leaves out (not next to each other
    /// in the table, for example rows A and C without B). Kept by id, so they
    /// follow moves; an id that was deleted simply no longer matches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip_rows: Vec<RowId>,
    /// Series columns inside the range that the chart leaves out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip_cols: Vec<ColId>,
    /// Category (horizontal) axis title.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x_title: String,
    /// Value axis title.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y_title: String,
    #[serde(default)]
    pub legend: LegendPos,
    /// Values written on the bars, points and slices, in the cell's number format.
    #[serde(default)]
    pub data_labels: bool,
    /// Combo charts: the series drawn as lines. Empty means the last series.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line_series: Vec<ColId>,
    /// Number format of the value axis. `None`: the first series column's format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_format: Option<String>,
    /// Column and bar charts: series stacked instead of side by side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stacked: bool,
    /// Combo charts: the line series use a second value axis on the right.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secondary_axis: bool,
    /// Line series drawn dashed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dashed_series: Vec<ColId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<LimitLine>,
    /// Width as a percentage of the text width (or of its column in a two-column row).
    #[serde(default = "full_width", skip_serializing_if = "is_full_width")]
    pub width_pct: u8,
}

fn full_width() -> u8 {
    100
}

fn is_full_width(v: &u8) -> bool {
    *v == 100
}

impl ChartSpec {
    /// A column chart of `range` with a bottom legend and nothing else set.
    pub fn new(id: ChartId, title: impl Into<String>, kind: ChartKind, range: ChartRange) -> Self {
        Self {
            id,
            title: title.into(),
            kind,
            range,
            skip_rows: vec![],
            skip_cols: vec![],
            x_title: String::new(),
            y_title: String::new(),
            legend: LegendPos::Bottom,
            data_labels: false,
            line_series: vec![],
            axis_format: None,
            stacked: false,
            secondary_axis: false,
            dashed_series: vec![],
            limit: None,
            width_pct: 100,
        }
    }

    pub const MIN_WIDTH_PCT: u8 = 20;
}

/// `charts/<id>.json` as written now, or as format 2 wrote it (a free-text
/// kind and explicit row and column lists).
#[derive(Deserialize)]
#[serde(untagged)]
enum ChartFile {
    Current(Box<Current>),
    Legacy(Legacy),
}

#[derive(Deserialize)]
struct Current {
    id: ChartId,
    title: String,
    kind: ChartKind,
    range: ChartRange,
    #[serde(default)]
    skip_rows: Vec<RowId>,
    #[serde(default)]
    skip_cols: Vec<ColId>,
    #[serde(default)]
    x_title: String,
    #[serde(default)]
    y_title: String,
    #[serde(default)]
    legend: LegendPos,
    #[serde(default)]
    data_labels: bool,
    #[serde(default)]
    line_series: Vec<ColId>,
    #[serde(default)]
    axis_format: Option<String>,
    #[serde(default)]
    stacked: bool,
    #[serde(default)]
    secondary_axis: bool,
    #[serde(default)]
    dashed_series: Vec<ColId>,
    #[serde(default)]
    limit: Option<LimitLine>,
    #[serde(default = "full_width")]
    width_pct: u8,
}

#[derive(Deserialize)]
struct Legacy {
    id: ChartId,
    title: String,
    kind: String,
    table: TableId,
    rows: Vec<RowId>,
    cols: Vec<ColId>,
}

impl From<ChartFile> for ChartSpec {
    fn from(f: ChartFile) -> Self {
        match f {
            ChartFile::Current(c) => {
                let c = *c;
                Self {
                    id: c.id,
                    title: c.title,
                    kind: c.kind,
                    range: c.range,
                    skip_rows: c.skip_rows,
                    skip_cols: c.skip_cols,
                    x_title: c.x_title,
                    y_title: c.y_title,
                    legend: c.legend,
                    data_labels: c.data_labels,
                    line_series: c.line_series,
                    axis_format: c.axis_format,
                    stacked: c.stacked,
                    secondary_axis: c.secondary_axis,
                    dashed_series: c.dashed_series,
                    limit: c.limit,
                    width_pct: c.width_pct.clamp(Self::MIN_WIDTH_PCT, 100),
                }
            }
            ChartFile::Legacy(l) => {
                let kind = ChartKind::ALL
                    .into_iter()
                    .find(|k| format!("{k:?}").eq_ignore_ascii_case(&l.kind))
                    .unwrap_or_default();
                let range = ChartRange {
                    table: l.table,
                    top: l.rows.first().copied().unwrap_or(RowId(0)),
                    bottom: l.rows.last().copied().unwrap_or(RowId(0)),
                    left: l.cols.first().copied().unwrap_or(ColId(0)),
                    right: l.cols.last().copied().unwrap_or(ColId(0)),
                };
                Self::new(l.id, l.title, kind, range)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_2_charts_still_load() {
        let old = r#"{"id":9,"title":"T","kind":"column","table":2,"rows":[4,5],"cols":[6,7]}"#;
        let c: ChartSpec = serde_json::from_str(old).unwrap();
        assert_eq!(c.kind, ChartKind::Column);
        assert_eq!(c.range, ChartRange { table: TableId(2), top: RowId(4), bottom: RowId(5), left: ColId(6), right: ColId(7) });
        let back: ChartSpec = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }
}
