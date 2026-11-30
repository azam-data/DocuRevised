//! P5-S1: charts read their table range and draw as SVG.
use ledger_calc::Calc;
use ledger_chart::{DataError, chart_data, chart_svg};
use ledger_model::{
    Cell, CellInput, ChartKind, ChartRange, ChartSpec, Column, Command, Document, LegendPos, Table, TableKind,
    TableStyle, sample,
};

/// Quarter, Income, Cost, Margin (= B - C); made-up figures.
fn doc_with(kind: ChartKind) -> (Document, ChartSpec) {
    use CellInput::{Formula as F, Number as N, Text as T};
    let mut doc = Document::new("Charts");
    let rows: Vec<_> = (0..5).map(|_| doc.ids.row()).collect();
    let columns: Vec<Column> = (0..4)
        .map(|i| Column { format: (i > 0).then(|| "#,##0.0".to_string()), ..Column::new(doc.ids.col()) })
        .collect();
    let data = vec![
        vec![T("Quarter".into()), T("Income".into()), T("Cost".into()), T("Margin".into())],
        vec![T("Q1".into()), N(120.0), N(80.5), F("=B2-C2".into())],
        vec![T("Q2".into()), N(140.25), N(95.0), F("=B3-C3".into())],
        vec![T("Q3".into()), N(90.0), N(110.0), F("=B4-C4".into())],
        vec![T("Q4 & year end".into()), N(160.0), N(100.0), F("=B5-C5".into())],
    ];
    let mut t = Table {
        id: doc.ids.table(),
        name: "Quarters".into(),
        kind: TableKind::Computational,
        rows: rows.clone(),
        columns: columns.clone(),
        header_rows: 1,
        style: TableStyle::default(),
        merges: vec![],
        cells: Default::default(),
    };
    for (r, row) in data.into_iter().enumerate() {
        for (c, input) in row.into_iter().enumerate() {
            t.cells.insert((rows[r], columns[c].id), Cell::new(input));
        }
    }
    let range = ChartRange { table: t.id, top: rows[0], bottom: rows[4], left: columns[0].id, right: columns[3].id };
    let block = doc.ids.block();
    Command::AddTable { index: 0, block, table: t }.apply(&mut doc).unwrap();
    ledger_model::formula::convert_document_a1(&mut doc);
    let id = doc.ids.chart();
    let spec = ChartSpec { data_labels: true, ..ChartSpec::new(id, "Income <and> cost", kind, range) };
    Command::SetChart { id, chart: Some(Box::new(spec.clone())) }.apply(&mut doc).unwrap();
    (doc, spec)
}

fn parses(svg: &str) {
    usvg::Tree::from_str(svg, &usvg::Options::default()).expect("valid SVG");
}

#[test]
fn sample_chart_reads_its_range_in_the_cell_formats() {
    let doc = sample::document();
    let calc = Calc::new(&doc);
    let spec = doc.charts.values().next().unwrap();
    let d = chart_data(&doc, &calc, spec).unwrap();
    assert_eq!(d.categories, ["Dhaka", "Sylhet"]);
    assert_eq!(d.series.len(), 1);
    assert_eq!(d.series[0].name, "Balance");
    assert_eq!(d.series[0].values, [Some(12_345_678.9), Some(0.1)]);
    // Each label is what its cell shows: the column format, and Sylhet's own "0.000".
    assert_eq!(d.series[0].labels, ["1,23,45,678.90", "0.100"]);
    let svg = chart_svg(&doc, &calc, spec);
    parses(&svg);
    assert!(svg.contains(">1,23,45,678.90<") && svg.contains(">Balance<"));
}

#[test]
fn every_kind_draws_valid_svg_with_title_legend_and_labels() {
    for kind in ChartKind::ALL {
        let (mut doc, mut spec) = doc_with(kind);
        spec.x_title = "Quarter".into();
        spec.y_title = "Taka".into();
        for legend in [LegendPos::Bottom, LegendPos::Right, LegendPos::None] {
            spec.legend = legend;
            Command::SetChart { id: spec.id, chart: Some(Box::new(spec.clone())) }.apply(&mut doc).unwrap();
            let svg = chart_svg(&doc, &Calc::new(&doc), &spec);
            parses(&svg);
            assert!(svg.contains("Income &lt;and&gt; cost"), "{kind:?}: title escaped");
            if kind != ChartKind::Pie || legend != LegendPos::None {
                assert!(svg.contains("Q4 &amp; year end"), "{kind:?}: category escaped");
            }
            let legend_name = if kind == ChartKind::Pie { ">Q1<" } else { ">Cost<" };
            assert_eq!(svg.contains(legend_name), legend != LegendPos::None, "{kind:?} {legend:?}");
            assert!(svg.contains(">140.3<"), "{kind:?}: data label in the column format");
        }
    }
}

#[test]
fn column_chart_draws_one_bar_per_value_and_a_negative_bar_below_zero() {
    let (doc, spec) = doc_with(ChartKind::Column);
    let calc = Calc::new(&doc);
    let d = chart_data(&doc, &calc, &spec).unwrap();
    assert_eq!(d.series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Income", "Cost", "Margin"]);
    assert_eq!(d.series[2].values[2], Some(-20.0), "formula values come from the calc engine");
    assert_eq!(d.series[2].labels[2], "-20.0");
    let svg = chart_svg(&doc, &calc, &spec);
    let bars = svg.matches("<rect").count() - 3; // minus the legend swatches
    assert_eq!(bars, 12);
    assert!(svg.contains(">-20.0<") && svg.contains(">-50.0<"), "axis goes below zero");
}

#[test]
fn combo_draws_the_last_series_as_a_line_unless_chosen() {
    let (doc, mut spec) = doc_with(ChartKind::Combo);
    let calc = Calc::new(&doc);
    let d = chart_data(&doc, &calc, &spec).unwrap();
    assert_eq!(d.series.iter().map(|s| s.line).collect::<Vec<_>>(), [false, false, true]);
    let svg = chart_svg(&doc, &calc, &spec);
    assert_eq!(svg.matches("<polyline").count(), 1);
    assert_eq!(svg.matches("<rect").count() - 3, 8);
    spec.line_series = vec![d.series[0].col, d.series[1].col];
    let d = chart_data(&doc, &calc, &spec).unwrap();
    assert_eq!(d.series.iter().map(|s| s.line).collect::<Vec<_>>(), [true, true, false]);
}

#[test]
fn a_blank_cell_is_a_gap_not_zero() {
    let (mut doc, spec) = doc_with(ChartKind::Line);
    let t = doc.tables.values().next().unwrap();
    let (row, col) = (t.rows[2], t.columns[1].id);
    Command::SetCell { table: t.id, row, col, cell: None }.apply(&mut doc).unwrap();
    let calc = Calc::new(&doc);
    let d = chart_data(&doc, &calc, &spec).unwrap();
    assert_eq!(d.series[0].values, [Some(120.0), None, Some(90.0), Some(160.0)]);
    let svg = chart_svg(&doc, &calc, &spec);
    // Income breaks into one point and a two-point line; Cost and Margin stay whole.
    assert_eq!(svg.matches("<polyline").count(), 3);
    assert_eq!(svg.matches("<circle").count(), 11);
}

#[test]
fn pie_uses_the_first_series_and_skips_non_positive_values() {
    let (doc, spec) = doc_with(ChartKind::Pie);
    let svg = chart_svg(&doc, &Calc::new(&doc), &spec);
    assert_eq!(svg.matches("<path").count(), 4);
    let (mut doc, spec) = doc_with(ChartKind::Pie);
    let t = doc.tables.values().next().unwrap();
    let (id, rows, col) = (t.id, t.rows.clone(), t.columns[1].id);
    let cell = |n: f64| Some(Cell::new(CellInput::Number(n)));
    Command::SetCell { table: id, row: rows[1], col, cell: cell(-5.0) }.apply(&mut doc).unwrap();
    Command::SetCell { table: id, row: rows[2], col, cell: None }.apply(&mut doc).unwrap();
    let svg = chart_svg(&doc, &Calc::new(&doc), &spec);
    assert_eq!(svg.matches("<path").count(), 2);
}

#[test]
fn the_chart_follows_edits_and_rows_inserted_inside_its_range() {
    let (mut doc, spec) = doc_with(ChartKind::Column);
    let mut calc = Calc::new(&doc);
    let t = doc.tables.values().next().unwrap();
    let (id, rows, cols) = (t.id, t.rows.clone(), t.columns.clone());
    let cell = Some(Cell::new(CellInput::Number(500.0)));
    Command::SetCell { table: id, row: rows[1], col: cols[1].id, cell }.apply(&mut doc).unwrap();
    calc.sync(&doc);
    let d = chart_data(&doc, &calc, &spec).unwrap();
    assert_eq!(d.series[2].labels[0], "419.5", "the formula recalculated");
    let row = doc.ids.row();
    let cells = vec![(cols[0].id, Cell::new(CellInput::Text("Q2b".into())))];
    Command::InsertRow { table: id, at: 3, row, cells }.apply(&mut doc).unwrap();
    calc.sync(&doc);
    let d = chart_data(&doc, &calc, &spec).unwrap();
    assert_eq!(d.categories, ["Q1", "Q2", "Q2b", "Q3", "Q4 & year end"]);
    assert_eq!(d.series[0].values[2], None);
}

#[test]
fn a_deleted_corner_or_table_shows_a_message() {
    let (mut doc, spec) = doc_with(ChartKind::Column);
    let t = doc.tables.values().next().unwrap();
    let (id, last) = (t.id, *t.rows.last().unwrap());
    Command::DeleteRow { table: id, row: last }.apply(&mut doc).unwrap();
    let calc = Calc::new(&doc);
    assert_eq!(chart_data(&doc, &calc, &spec), Err(DataError::RangeGone));
    let svg = chart_svg(&doc, &calc, &spec);
    parses(&svg);
    assert!(svg.contains("range no longer exists"));
    Command::RemoveTable { id }.apply(&mut doc).unwrap();
    assert_eq!(chart_data(&doc, &Calc::new(&doc), &spec), Err(DataError::NoTable));
}

#[test]
fn set_chart_is_undoable() {
    let (mut doc, spec) = doc_with(ChartKind::Column);
    let changed = ChartSpec { kind: ChartKind::Bar, ..spec.clone() };
    let undo = Command::SetChart { id: spec.id, chart: Some(Box::new(changed)) }.apply(&mut doc).unwrap();
    assert_eq!(doc.charts[&spec.id].kind, ChartKind::Bar);
    undo.apply(&mut doc).unwrap();
    assert_eq!(doc.charts[&spec.id], spec);
}

#[test]
fn stacked_bars_start_where_the_previous_one_ended() {
    let (doc, mut spec) = doc_with(ChartKind::Column);
    spec.stacked = true;
    let calc = Calc::new(&doc);
    let svg = chart_svg(&doc, &calc, &spec);
    parses(&svg);
    // Q4 stacks 160 + 100 + 60 = 320, so the axis reaches 400 (side by side it stops at 200).
    assert!(svg.contains(">400.0<") && !svg.contains(">500.0<"));
    let stacked = svg.matches("<rect").count();
    spec.stacked = false;
    assert_eq!(stacked, chart_svg(&doc, &calc, &spec).matches("<rect").count(), "same bars, other places");
}

#[test]
fn combo_second_axis_dashed_line_and_limit_line() {
    use ledger_model::LimitLine;
    let (doc, mut spec) = doc_with(ChartKind::Combo);
    let calc = Calc::new(&doc);
    let margin = chart_data(&doc, &calc, &spec).unwrap().series[2].col;
    spec.secondary_axis = true;
    spec.dashed_series = vec![margin];
    spec.limit = Some(LimitLine { value: 150.0, label: "Ceiling".into() });
    let d = chart_data(&doc, &calc, &spec).unwrap();
    assert!(d.series[2].secondary && d.series[2].dashed && !d.series[0].secondary);
    let svg = chart_svg(&doc, &calc, &spec);
    parses(&svg);
    assert!(svg.contains("stroke-dasharray='5 3'"), "dashed series");
    assert!(svg.contains(">Ceiling<") && svg.contains("stroke-dasharray='4 3'"), "limit line");
    // The right axis has its own scale: margin runs -20 to 60, so it has a -20.0 tick.
    assert!(svg.contains("text-anchor='start' fill='#666666'>-20.0<"), "right-hand tick labels");
    spec.limit = Some(LimitLine { value: 150.0, label: String::new() });
    assert!(chart_svg(&doc, &calc, &spec).contains(">150.0<"), "an unnamed limit shows its value");
}

/// Issue 7: rows and series columns inside the range can be left out.
#[test]
fn skipped_rows_and_columns_are_left_out_of_the_chart() {
    let (doc, spec) = doc_with(ChartKind::Column);
    let calc = Calc::new(&doc);
    let t = doc.tables.values().next().unwrap();
    let skipped = ChartSpec { skip_rows: vec![t.rows[2]], skip_cols: vec![t.columns[2].id], ..spec.clone() };
    let d = chart_data(&doc, &calc, &skipped).unwrap();
    assert_eq!(d.categories, ["Q1", "Q3", "Q4 & year end"], "Q2 (row 3) is skipped");
    let names: Vec<_> = d.series.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Income", "Margin"], "Cost is skipped");
    assert_eq!(d.series[0].values, [Some(120.0), Some(90.0), Some(160.0)]);
    // Skipping every series column leaves nothing to draw.
    let none = ChartSpec { skip_cols: t.columns[1..].iter().map(|c| c.id).collect(), ..spec };
    assert_eq!(chart_data(&doc, &calc, &none), Err(DataError::Empty));
}
