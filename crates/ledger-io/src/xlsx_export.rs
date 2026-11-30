//! Export all tables to an .xlsx workbook (P6-S2): one sheet per table, formulas as A1 text
//! with their calculated results cached, number format codes, header styling and native charts.

use std::path::Path;

use chrono::Datelike;
use ledger_calc::{Calc, ErrorKind, Value};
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
    for t in &tables {
        let ws = wb.add_worksheet();
        ws.set_name(&t.name).map_err(|e| format!("Table name \"{}\" is not a valid sheet name: {e}", t.name))?;
        write_table(ws, doc, calc, t).map_err(err)?;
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

fn base_format(t: &Table, row: usize, col: usize, code: Option<&str>) -> Format {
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
    match t.columns[col].align {
        Some(HAlign::Left) => f = f.set_align(FormatAlign::Left),
        Some(HAlign::Center) => f = f.set_align(FormatAlign::Center),
        Some(HAlign::Right) => f = f.set_align(FormatAlign::Right),
        None if header => f = f.set_align(FormatAlign::Center),
        None => {}
    }
    f
}

fn write_table(ws: &mut Worksheet, doc: &Document, calc: &Calc, t: &Table) -> Result<(), XlsxError> {
    let merges = t.merged_spans();
    for (r, &row) in t.rows.iter().enumerate() {
        for (c, col) in t.columns.iter().enumerate() {
            let cell = t.cell(row, col.id);
            let code = cell.and_then(|c| c.format.as_deref()).or(col.format.as_deref());
            let f = base_format(t, r, c, code);
            let (r32, c16) = (r as u32, c as u16);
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
                    let a1 = formula::to_a1(doc, t.id, stored);
                    let value = calc.value(t.id, row, col.id);
                    match excel_formula(&a1, value) {
                        Some(fo) => {
                            ws.write_formula_with_format(r32, c16, fo, &f)?;
                        }
                        // Excel rejects the whole file over one formula it cannot read, so an
                        // unfinished formula goes out as the text the user typed.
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
                ws.merge_range(row, col, row, last, &text, &base_format(t, r, c, None))?;
            }
        }
    }
    if t.header_rows > 0 {
        ws.set_freeze_panes(t.header_rows, 0)?;
    }
    ws.autofit();
    Ok(())
}

/// The formula as Excel reads it, with its cached result, or `None` when it cannot be
/// written as a formula: empty (`= `) or a syntax error (`=B2+`).
fn excel_formula(a1: &str, value: Option<&Value>) -> Option<Formula> {
    let body = a1.trim().trim_start_matches('=').trim();
    if body.is_empty() || matches!(value, Some(Value::Error(e)) if e.kind == ErrorKind::Syntax) {
        return None;
    }
    let mut fo = Formula::new(upper_functions(body));
    match value {
        Some(Value::Number(n)) if n.is_finite() => fo = fo.set_result(n.to_string()),
        Some(Value::Bool(b)) => fo = fo.set_result(if *b { "TRUE" } else { "FALSE" }),
        // Only Excel's own error codes; IronCalc's `#ERROR!` and the like go out as text.
        Some(Value::Error(e)) => fo = fo.set_result(e.kind.code()),
        // The writer guesses the result type from its text, so a text result that looks
        // like a number or a boolean ("1e5", "NaN", "TRUE") is left for Excel to calculate.
        Some(Value::Text(s)) if s.parse::<f64>().is_err() && s != "TRUE" && s != "FALSE" => fo = fo.set_result(s.clone()),
        _ => {}
    }
    Some(fo)
}

/// Function names in upper case (`sum(` -> `SUM(`), as Excel stores them. Text in
/// double quotes and quoted sheet names are left alone.
fn upper_functions(f: &str) -> String {
    let chars: Vec<char> = f.chars().collect();
    let mut out = String::with_capacity(f.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' || c == '\'' {
            let mut j = i + 1;
            while j < chars.len() {
                if chars[j] == c {
                    if chars.get(j + 1) == Some(&c) {
                        j += 2;
                        continue;
                    }
                    break;
                }
                j += 1;
            }
            let end = (j + 1).min(chars.len());
            out.extend(&chars[i..end]);
            i = end;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_' || chars[j] == '.') {
                j += 1;
            }
            let word: String = chars[i..j].iter().collect();
            if chars.get(j) == Some(&'(') {
                out.push_str(&word.to_ascii_uppercase());
            } else {
                out.push_str(&word);
            }
            i = j;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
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
