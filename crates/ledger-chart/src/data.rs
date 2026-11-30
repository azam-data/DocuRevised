//! A chart's numbers and labels, read from its table range (P5-S1).

use ledger_calc::{Calc, Value, show};
use ledger_model::{CellInput, ChartKind, ChartSpec, ColId, Document, LegendPos, Table};
use ledger_numfmt::{format_number, parse_plain_number};

/// Everything the SVG needs, already resolved and formatted.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartData {
    pub title: String,
    pub kind: ChartKind,
    pub x_title: String,
    pub y_title: String,
    pub legend: LegendPos,
    pub data_labels: bool,
    /// Category labels, one per body row of the range.
    pub categories: Vec<String>,
    pub series: Vec<Series>,
    /// Number format of the value axis.
    pub axis_format: String,
    /// Number format of the right-hand axis (combo with a second axis).
    pub secondary_format: String,
    /// Column and bar series stacked.
    pub stacked: bool,
    /// A reference line: value and the text written by it.
    pub limit: Option<(f64, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub col: ColId,
    pub name: String,
    /// One per category. `None` for a blank, text or error cell: a gap, never zero.
    pub values: Vec<Option<f64>>,
    /// What each cell shows in the table, used as its data label.
    pub labels: Vec<String>,
    /// Drawn as a line (line charts, and the line series of a combo).
    pub line: bool,
    /// Drawn dashed (line series only).
    pub dashed: bool,
    /// Measured on the right-hand axis.
    pub secondary: bool,
}

/// Why a chart cannot be drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataError {
    NoTable,
    /// A corner row or column of the range was deleted.
    RangeGone,
    /// The range has no body rows or no series column.
    Empty,
}

impl DataError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::NoTable => "The chart's table no longer exists",
            Self::RangeGone => "The chart's range no longer exists",
            Self::Empty => "The chart's range has no data",
        }
    }
}

/// Resolve `spec` against the document. `calc` must be synced with `doc`.
pub fn chart_data(doc: &Document, calc: &Calc, spec: &ChartSpec) -> Result<ChartData, DataError> {
    let r = &spec.range;
    let t = doc.tables.get(&r.table).ok_or(DataError::NoTable)?;
    let (Some(r0), Some(r1), Some(c0), Some(c1)) =
        (t.row_index(r.top), t.row_index(r.bottom), t.col_index(r.left), t.col_index(r.right))
    else {
        return Err(DataError::RangeGone);
    };
    let (r0, r1) = (r0.min(r1), r0.max(r1));
    let (c0, c1) = (c0.min(c1), c0.max(c1));
    let header = t.header_rows as usize;
    let rows: Vec<_> = (r0.max(header)..=r1).map(|i| t.rows[i]).filter(|id| !spec.skip_rows.contains(id)).collect();
    if rows.is_empty() || c1 == c0 {
        return Err(DataError::Empty);
    }
    let cat_col = t.columns[c0].id;
    let categories = rows.iter().map(|&row| cell_text(calc, t, row, cat_col)).collect();
    let series_cols: Vec<ColId> =
        t.columns[c0 + 1..=c1].iter().map(|c| c.id).filter(|id| !spec.skip_cols.contains(id)).collect();
    if series_cols.is_empty() {
        return Err(DataError::Empty);
    }
    let line_of = |i: usize, col: ColId| match spec.kind {
        ChartKind::Line => true,
        ChartKind::Combo if spec.line_series.is_empty() => i + 1 == series_cols.len() && series_cols.len() > 1,
        ChartKind::Combo => spec.line_series.contains(&col),
        _ => false,
    };
    let secondary = spec.kind == ChartKind::Combo && spec.secondary_axis;
    let series: Vec<Series> = series_cols
        .iter()
        .enumerate()
        .map(|(i, &col)| Series {
            col,
            name: series_name(calc, t, col, i),
            values: rows.iter().map(|&row| number(calc, t, row, col)).collect(),
            labels: rows.iter().map(|&row| cell_text(calc, t, row, col)).collect(),
            line: line_of(i, col),
            dashed: line_of(i, col) && spec.dashed_series.contains(&col),
            secondary: secondary && line_of(i, col),
        })
        .collect();
    let format_of = |col: ColId| t.columns.iter().find(|c| c.id == col).and_then(|c| c.format.clone());
    let first = series.iter().find(|s| !s.secondary).map_or(series_cols[0], |s| s.col);
    let axis_format = spec.axis_format.clone().or_else(|| format_of(first)).unwrap_or_else(|| "General".into());
    let secondary_format = series
        .iter()
        .find(|s| s.secondary)
        .and_then(|s| format_of(s.col))
        .unwrap_or_else(|| "General".into());
    let limit = spec.limit.as_ref().filter(|l| l.value.is_finite()).map(|l| {
        let text = if l.label.trim().is_empty() { format_number(l.value, &axis_format) } else { l.label.clone() };
        (l.value, text)
    });
    Ok(ChartData {
        title: spec.title.clone(),
        kind: spec.kind,
        x_title: spec.x_title.clone(),
        y_title: spec.y_title.clone(),
        legend: spec.legend,
        data_labels: spec.data_labels,
        categories,
        series,
        axis_format,
        secondary_format,
        stacked: spec.stacked && matches!(spec.kind, ChartKind::Column | ChartKind::Bar | ChartKind::Combo),
        limit,
    })
}

/// What a cell shows, as the table shows it.
fn cell_text(calc: &Calc, t: &Table, row: ledger_model::RowId, col: ColId) -> String {
    t.cell(row, col).map(|c| show::shown(calc, t, row, col, &c.input)).unwrap_or_default()
}

/// The series name: the column's cell in the last header row, else "Series n".
fn series_name(calc: &Calc, t: &Table, col: ColId, i: usize) -> String {
    let name = match t.header_rows as usize {
        0 => String::new(),
        h => t.rows.get(h - 1).map(|&row| cell_text(calc, t, row, col)).unwrap_or_default(),
    };
    if name.trim().is_empty() { format!("Series {}", i + 1) } else { name }
}

/// The cell's number: typed, computed, or text that reads as a plain number.
fn number(calc: &Calc, t: &Table, row: ledger_model::RowId, col: ColId) -> Option<f64> {
    match &t.cell(row, col)?.input {
        CellInput::Number(n) => Some(*n),
        CellInput::Formula(_) => match calc.value(t.id, row, col) {
            Some(Value::Number(n)) => Some(*n),
            _ => None,
        },
        CellInput::Text(s) => parse_plain_number(s.trim()),
        _ => None,
    }
    .filter(|n| n.is_finite())
}
