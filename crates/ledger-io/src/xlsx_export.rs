//! Export all tables to an .xlsx workbook (P6-S2): one sheet per table, formulas as A1 text
//! with their calculated results cached, number format codes, header styling and native charts.

use std::path::Path;

use chrono::Datelike;
use ledger_calc::{Calc, Value};
use ledger_chart::chart_data;
use ledger_model::{
    Borders, CellInput, ChartKind, ChartSpec, Document, HAlign, Shading, Table, formula,
};
use rust_xlsxwriter::{
    Chart, ChartFormat, ChartLegendPosition, ChartLine, ChartLineDashType, ChartType, ExcelDateTime, Format,
    FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError,
};

fn err(e: XlsxError) -> String {
    format!("Could not write the workbook: {e}")
}

/// Write `doc` to `path` (through a temp file). `calc` must be synced with `doc`.
/// The error is one line for the status bar. Returns the number of sheets written.
pub fn export_xlsx(doc: &Document, calc: &Calc, path: &Path) -> Result<usize, String> {
    let mut wb = Workbook::new();
    let tables: Vec<&Table> = doc.tables.values().collect();
    if tables.is_empty() {
        return Err("The document has no tables to export.".into());
    }
    let sheets: Vec<String> = tables.iter().map(|t| t.name.clone()).collect();
    for t in &tables {
        let ws = wb.add_worksheet();
        ws.set_name(&t.name).map_err(|e| format!("Table name \"{}\" is not a valid sheet name: {e}", t.name))?;
        write_table(ws, doc, calc, t, &sheets).map_err(err)?;
    }
    // Charts go on the sheet of their table, below the data.
    for spec in doc.charts.values() {
        let Some(t) = doc.tables.get(&spec.range.table) else { continue };
        let Some(i) = tables.iter().position(|x| x.id == t.id) else { continue };
        if let Some(chart) = build_chart(doc, calc, spec, t) {
            let ws = wb.worksheet_from_index(i).map_err(err)?;
            let row = t.rows.len() as u32 + 2 + chart_slot(doc, spec);
            ws.insert_chart(row, 0, &chart).map_err(err)?;
        }
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    wb.save(&tmp).map_err(err)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not write {}: {e}", path.display())
    })?;
    Ok(tables.len())
}

/// Charts of one table stack down the sheet, 16 rows each.
fn chart_slot(doc: &Document, spec: &ChartSpec) -> u32 {
    let n = doc.charts.values().filter(|c| c.range.table == spec.range.table && c.id < spec.id).count();
    n as u32 * 17
}

fn base_format(t: &Table, row: usize, col: usize, code: Option<&str>, own: Option<&ledger_model::Cell>) -> Format {
    let mut f = Format::new();
    if let Some(code) = code {
        f = f.set_num_format(code);
    }
    let header = row < t.header_rows as usize;
    if header {
        f = f.set_bold();
        if matches!(t.style.shading, Shading::Header | Shading::Banded) {
            f = f.set_background_color(0xE6E6E6);
        }
    } else if t.style.shading == Shading::Banded && (row - t.header_rows as usize) % 2 == 1 {
        f = f.set_background_color(0xF5F5F5);
    }
    if t.style.is_total(t.rows.len(), t.columns.len(), row, col) {
        f = f.set_bold().set_background_color(0xD6D6D6);
    }
    match t.style.borders {
        Borders::Grid => f = f.set_border(FormatBorder::Thin),
        Borders::Rows => f = f.set_border_bottom(if header { FormatBorder::Medium } else { FormatBorder::Hair }),
        Borders::Outline | Borders::None => {
            if header && t.style.borders == Borders::Outline {
                f = f.set_border_bottom(FormatBorder::Medium);
            }
        }
    }
    // The cell's own fill and edge lines (P9-S12).
    if let Some(cell) = own {
        if let Some(c) = cell.fill {
            f = f.set_background_color(rgb(c));
        }
        let b = &cell.borders;
        if let Some(e) = b.top {
            f = f.set_border_top(edge(e)).set_border_top_color(rgb(e.color));
        }
        if let Some(e) = b.bottom {
            f = f.set_border_bottom(edge(e)).set_border_bottom_color(rgb(e.color));
        }
        if let Some(e) = b.left {
            f = f.set_border_left(edge(e)).set_border_left_color(rgb(e.color));
        }
        if let Some(e) = b.right {
            f = f.set_border_right(edge(e)).set_border_right_color(rgb(e.color));
        }
    }
    match t.columns[col].align {
        Some(HAlign::Left) => f = f.set_align(FormatAlign::Left),
        Some(HAlign::Center) => f = f.set_align(FormatAlign::Center),
        Some(HAlign::Right) => f = f.set_align(FormatAlign::Right),
        None if header => f = f.set_align(FormatAlign::Center),
        None => {}
    }
    f
}

fn rgb(c: ledger_model::Rgb) -> u32 {
    (u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2)
}

/// Excel's nearest line for an edge: thin, medium or thick by width.
fn edge(e: ledger_model::Edge) -> FormatBorder {
    use ledger_model::LineStyle;
    match e.style {
        LineStyle::Double => FormatBorder::Double,
        LineStyle::Dotted => FormatBorder::Dotted,
        LineStyle::Dashed if e.eighths > 8 => FormatBorder::MediumDashed,
        LineStyle::Dashed => FormatBorder::Dashed,
        LineStyle::Solid if e.eighths >= 18 => FormatBorder::Thick,
        LineStyle::Solid if e.eighths > 8 => FormatBorder::Medium,
        LineStyle::Solid => FormatBorder::Thin,
    }
}

fn write_table(ws: &mut Worksheet, doc: &Document, calc: &Calc, t: &Table, sheets: &[String]) -> Result<(), XlsxError> {
    let merges = t.merged_spans();
    for (r, &row) in t.rows.iter().enumerate() {
        for (c, col) in t.columns.iter().enumerate() {
            let cell = t.cell(row, col.id);
            let code = cell.and_then(|c| c.format.as_deref()).or(col.format.as_deref());
            let f = base_format(t, r, c, code, cell);
            let (r32, c16) = (r as u32, c as u16);
            if let Some(v) = calc.value(t.id, row, col.id).filter(|_| calc.filled_from(t.id, row, col.id).is_some()) {
                // Filled by a formula (D8): the value goes with the array formula.
                let code = ledger_calc::show::shown_format(calc, t, row, col.id);
                write_filled(ws, (r32, c16), v, &base_format(t, r, c, code.as_deref(), cell))?;
                continue;
            }
            let Some(cell) = cell else {
                ws.write_blank(r32, c16, &f)?;
                continue;
            };
            match &cell.input {
                CellInput::Blank => {
                    ws.write_blank(r32, c16, &f)?;
                }
                CellInput::Number(n) => {
                    ws.write_number_with_format(r32, c16, *n, &f)?;
                }
                CellInput::Text(s) => {
                    ws.write_string_with_format(r32, c16, s, &f)?;
                }
                CellInput::Bool(b) => {
                    ws.write_boolean_with_format(r32, c16, *b, &f)?;
                }
                CellInput::Date(d) => {
                    let f = if code.is_some_and(ledger_numfmt::is_date_code) { f } else { f.set_num_format("yyyy-mm-dd") };
                    let dt = ExcelDateTime::from_ymd(d.year() as u16, d.month() as u8, d.day() as u8)?;
                    ws.write_datetime_with_format(r32, c16, &dt, &f)?;
                }
                CellInput::Formula(stored) => {
                    let a1 = formula::to_a1_cells(doc, t.id, &formula::expand_names(doc, stored));
                    let value = calc.value(t.id, row, col.id);
                    match excel_formula(&a1, sheets, &t.name, (r, c), value) {
                        Some(fo) if calc.is_array(t.id, row, col.id) => {
                            let (h, w) = filled_size(calc, t, r, c);
                            let last = (r32 + h as u32 - 1, c16 + w as u16 - 1);
                            ws.write_dynamic_array_formula_with_format(r32, c16, last.0, last.1, fo, &f)?;
                        }
                        Some(fo) => {
                            ws.write_formula_with_format(r32, c16, fo, &f)?;
                        }
                        // Excel rejects the whole file over one formula it cannot read
                        // ("Removed Records: Formula"), so such a cell keeps the text the
                        // user typed. Its value is not kept: IronCalc reads `=1,21,654*2`
                        // as `=1`, so the value of an unreadable formula can be wrong.
                        None => {
                            ws.write_string_with_format(r32, c16, a1.trim(), &f)?;
                        }
                    }
                }
            }
        }
    }
    for (r, c, span) in merges {
        if span > 1 {
            let (row, col) = (r as u32, c as u16);
            let last = (c + span - 1).min(t.columns.len() - 1) as u16;
            if let Some(cell) = t.cell_at(r, c) {
                let text = match &cell.input {
                    CellInput::Text(s) => s.clone(),
                    _ => String::new(),
                };
                ws.merge_range(row, col, row, last, &text, &base_format(t, r, c, None, Some(cell)))?;
            }
        }
    }
    if t.header_rows > 0 {
        ws.set_freeze_panes(t.header_rows, 0)?;
    }
    crate::xlsx_rules::write(ws, doc, t, sheets)?;
    ws.autofit();
    Ok(())
}

/// How many rows and columns the formula at display position (`r`, `c`) fills, itself included.
fn filled_size(calc: &Calc, t: &Table, r: usize, c: usize) -> (usize, usize) {
    let from = Some((t.rows[r], t.columns[c].id));
    let own = |r: usize, c: usize| calc.filled_from(t.id, t.rows[r], t.columns[c].id).map(|a| (a.row, a.col)) == from;
    let h = 1 + (r + 1..t.rows.len()).take_while(|&r| own(r, c)).count();
    let w = 1 + (c + 1..t.columns.len()).take_while(|&c| own(r, c)).count();
    (h, w)
}

/// The value of a cell that a formula elsewhere fills.
fn write_filled(ws: &mut Worksheet, (r, c): (u32, u16), v: &Value, f: &Format) -> Result<(), XlsxError> {
    match v {
        Value::Number(n) => ws.write_number_with_format(r, c, *n, f)?,
        Value::Bool(b) => ws.write_boolean_with_format(r, c, *b, f)?,
        Value::Text(s) => ws.write_string_with_format(r, c, s, f)?,
        Value::Error(e) => ws.write_string_with_format(r, c, e.kind.code(), f)?,
    };
    Ok(())
}

/// The formula as Excel stores it, with its cached result, or `None` when Excel could
/// not read it (see `ledger_calc::excel`).
fn excel_formula(a1: &str, sheets: &[String], own: &str, at: (usize, usize), value: Option<&Value>) -> Option<Formula> {
    let text = ledger_calc::excel::excel_formula(a1, sheets, own, at.0, at.1)?;
    let mut fo = Formula::new(text);
    match value {
        Some(Value::Number(n)) if n.is_finite() => fo = fo.set_result(n.to_string()),
        Some(Value::Bool(b)) => fo = fo.set_result(if *b { "TRUE" } else { "FALSE" }),
        // Excel's error codes are cached as errors; IronCalc's own (`#CYCLE!`) as text.
        Some(Value::Error(e)) => fo = fo.set_result(e.kind.code()),
        // The writer guesses the result type from its text, so a text result that looks
        // like a number or a boolean ("1e5", "NaN", "TRUE") is left for Excel to calculate.
        Some(Value::Text(s)) if s.parse::<f64>().is_err() && s != "TRUE" && s != "FALSE" => fo = fo.set_result(s.clone()),
        _ => {}
    }
    Some(fo)
}

fn build_chart(doc: &Document, calc: &Calc, spec: &ChartSpec, t: &Table) -> Option<Chart> {
    let data = chart_data(doc, calc, spec).ok()?;
    let r = &spec.range;
    let (r0, r1) = (t.row_index(r.top)?, t.row_index(r.bottom)?);
    let (r0, r1) = (r0.min(r1).max(t.header_rows as usize) as u32, r0.max(r1) as u32);
    let c0 = t.col_index(r.left)?.min(t.col_index(r.right)?);
    let name = t.name.as_str();
    let kind = match data.kind {
        ChartKind::Column | ChartKind::Combo => {
            if data.stacked { ChartType::ColumnStacked } else { ChartType::Column }
        }
        ChartKind::Bar => if data.stacked { ChartType::BarStacked } else { ChartType::Bar },
        ChartKind::Line => ChartType::Line,
        ChartKind::Pie => ChartType::Pie,
    };
    let mut chart = Chart::new(kind);
    let mut lines = (data.kind == ChartKind::Combo).then(|| Chart::new(ChartType::Line));
    for (i, s) in data.series.iter().enumerate() {
        let col = (c0 + 1 + i) as u16;
        let target = match lines.as_mut() {
            Some(l) if s.line => l,
            _ => &mut chart,
        };
        let series = target.add_series();
        series
            .set_name(s.name.as_str())
            .set_categories((name, r0, c0 as u16, r1, c0 as u16))
            .set_values((name, r0, col, r1, col));
        if s.line {
            let mut line = ChartLine::new();
            if s.dashed {
                line.set_dash_type(ChartLineDashType::Dash);
            }
            series.set_format(ChartFormat::new().set_line(&line));
        }
        if data.data_labels {
            series.set_data_label(rust_xlsxwriter::ChartDataLabel::new().show_value());
        }
        if s.secondary {
            series.set_secondary_axis(true);
        }
    }
    if let Some(l) = lines {
        chart.combine(&l);
    }
    if !data.title.is_empty() {
        chart.title().set_name(data.title.as_str());
    }
    if !data.x_title.is_empty() {
        chart.x_axis().set_name(data.x_title.as_str());
    }
    if !data.y_title.is_empty() {
        chart.y_axis().set_name(data.y_title.as_str());
    }
    chart.y_axis().set_num_format(data.axis_format.as_str());
    match data.legend {
        ledger_model::LegendPos::None => {
            chart.legend().set_hidden();
        }
        ledger_model::LegendPos::Bottom => {
            chart.legend().set_position(ChartLegendPosition::Bottom);
        }
        ledger_model::LegendPos::Right => {
            chart.legend().set_position(ChartLegendPosition::Right);
        }
    }
    Some(chart)
}
