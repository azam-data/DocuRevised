//! A Word or Excel chart embedded in a `.docx` (P12-S4): the numbers saved in
//! the chart become a computational data table, and a chart bound to it takes
//! the Word chart's place.

use std::collections::BTreeMap;

use ledger_model::{
    Cell, CellInput, ChartId, ChartKind, ChartRange, ChartSpec, Column, Document, LegendPos, Table, TableKind, TableStyle,
};

use super::Report;
use super::xml::*;

struct Series {
    name: String,
    values: BTreeMap<usize, f64>,
    line: bool,
    secondary: bool,
}

/// The `v` of each cached point under `n`, by point number.
fn points<'a>(n: N<'a>) -> BTreeMap<usize, &'a str> {
    all(n, "pt")
        .filter_map(|p| Some((attr(p, "idx")?.parse().ok()?, child(p, "v")?.text().unwrap_or(""))))
        .filter(|(i, _)| *i < 5_000)
        .collect()
}

fn words(n: N) -> String {
    all(n, "t").filter_map(|t| t.text()).collect::<String>().trim().to_string()
}

/// Read a chart part; add its data table and chart to `doc` and give the
/// chart's id. `None` when the part holds no numbers.
pub fn read_chart(xml: &str, doc: &mut Document, report: &mut Report) -> Option<ChartId> {
    let x = roxmltree::Document::parse(xml).ok()?;
    let chart = child(x.root_element(), "chart")?;
    let plot = child(chart, "plotArea")?;

    let mut kind = None;
    let mut stacked = false;
    let mut labels = false;
    let mut categories: BTreeMap<usize, String> = BTreeMap::new();
    let mut series: Vec<Series> = vec![];
    let mut format = None;
    let mut first_axes: Vec<&str> = vec![];
    for group in plot.children().filter(|n| n.is_element() && n.tag_name().name().ends_with("Chart")) {
        let (this, line) = match group.tag_name().name() {
            "barChart" | "bar3DChart" if child_val(group, "barDir") == Some("bar") => (ChartKind::Bar, false),
            "barChart" | "bar3DChart" => (ChartKind::Column, false),
            "lineChart" | "line3DChart" => (ChartKind::Line, true),
            "pieChart" | "pie3DChart" | "ofPieChart" | "doughnutChart" => (ChartKind::Pie, false),
            "areaChart" | "area3DChart" | "scatterChart" | "radarChart" => {
                report.add("An area, scatter or radar chart became a line chart");
                (ChartKind::Line, true)
            }
            _ => {
                report.add("A chart of a kind Ledger does not have became a column chart");
                (ChartKind::Column, false)
            }
        };
        kind = Some(match kind {
            None => this,
            Some(k) if k == this => k,
            Some(_) => ChartKind::Combo,
        });
        stacked |= child_val(group, "grouping").is_some_and(|g| g == "stacked" || g == "percentStacked");
        let axes: Vec<&str> = children(group, "axId").filter_map(val).collect();
        let secondary = !first_axes.is_empty() && axes != first_axes;
        if first_axes.is_empty() {
            first_axes = axes;
        }
        labels |= all(group, "showVal").any(|v| val(v) != Some("0"));
        for ser in children(group, "ser") {
            let number = child(ser, "val").or_else(|| child(ser, "yVal"));
            let Some(number) = number else { continue };
            let values: BTreeMap<usize, f64> =
                points(number).into_iter().filter_map(|(i, v)| Some((i, v.parse().ok()?))).collect();
            if values.is_empty() {
                continue;
            }
            if format.is_none() {
                format = all(number, "formatCode").next().and_then(|f| f.text()).filter(|f| *f != "General").map(String::from);
            }
            if let Some(cat) = child(ser, "cat").or_else(|| child(ser, "xVal")) {
                for (i, v) in points(cat) {
                    categories.entry(i).or_insert_with(|| v.to_string());
                }
            }
            let name = child(ser, "tx").map(|t| points(t).into_values().next().map_or_else(|| words(t), String::from));
            let name = name.filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Series {}", series.len() + 1));
            series.push(Series { name, values, line, secondary });
        }
    }
    let kind = kind?;
    let n = series.iter().filter_map(|s| s.values.keys().next_back()).chain(categories.keys().next_back()).max()? + 1;
    if series.is_empty() {
        return None;
    }
    series.truncate(50);

    let id = doc.ids.table();
    let rows: Vec<_> = (0..=n).map(|_| doc.ids.row()).collect();
    let mut columns: Vec<Column> = (0..=series.len()).map(|_| Column::new(doc.ids.col())).collect();
    for c in columns.iter_mut().skip(1) {
        c.format = format.clone();
    }
    let mut cells = BTreeMap::new();
    let mut set = |r: usize, c: usize, input: CellInput| {
        cells.insert((rows[r], columns[c].id), Cell::new(input));
    };
    for (c, s) in series.iter().enumerate() {
        set(0, c + 1, CellInput::Text(s.name.clone()));
        for (&i, &v) in &s.values {
            set(i + 1, c + 1, CellInput::Number(v));
        }
    }
    for i in 0..n {
        let label = categories.get(&i).cloned().unwrap_or_else(|| (i + 1).to_string());
        set(i + 1, 0, CellInput::Text(label));
    }

    // Word shows a lone series' name as the title when none is typed.
    let titled = child(chart, "title");
    let deleted = child_val(chart, "autoTitleDeleted") == Some("1");
    let title = match titled.map(words) {
        Some(t) if !t.is_empty() => t,
        _ if series.len() == 1 && !deleted => series[0].name.clone(),
        _ => String::new(),
    };
    let range = ChartRange {
        table: id,
        top: rows[1],
        bottom: rows[n],
        left: columns[0].id,
        right: columns[series.len()].id,
    };
    let chart_id = doc.ids.chart();
    let mut spec = ChartSpec::new(chart_id, title, kind, range);
    spec.stacked = stacked;
    spec.data_labels = labels;
    spec.axis_format = None;
    if kind == ChartKind::Combo {
        spec.line_series = series.iter().zip(columns.iter().skip(1)).filter(|(s, _)| s.line).map(|(_, c)| c.id).collect();
        spec.secondary_axis = series.iter().any(|s| s.secondary);
    }
    spec.legend = match child(chart, "legend").map(|l| child_val(l, "legendPos")) {
        None => LegendPos::None,
        Some(Some("r" | "l" | "tr")) => LegendPos::Right,
        Some(_) => LegendPos::Bottom,
    };
    let axis_title = |name: &str| child(plot, name).and_then(|a| child(a, "title")).map(words).unwrap_or_default();
    spec.x_title = axis_title("catAx");
    spec.y_title = axis_title("valAx");

    let name = (1..).map(|i| format!("ChartData{i}")).find(|x| doc.table_by_name(x).is_none())?;
    doc.tables.insert(
        id,
        Table {
            id,
            name,
            kind: TableKind::Computational,
            rows,
            columns,
            header_rows: 1,
            style: TableStyle::default(),
            merges: vec![],
            cells,
        },
    );
    doc.charts.insert(chart_id, spec);
    Some(chart_id)
}
