//! Read an .xlsx workbook (P6-S1, P12-S2): values, formulas, number formats,
//! fills, alignment, merged cells, column widths and named ranges. `.xls` and
//! `.ods` files give values and formulas only.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use calamine::{Data, Reader, Sheets, Style, open_workbook_auto};
use ledger_model::{CellInput, HAlign, Rgb};

/// One sheet's used range, top-left cell first. Blank cells are `CellInput::Blank`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SheetData {
    pub name: String,
    pub rows: Vec<Vec<CellInput>>,
    /// Where `rows[0][0]` is on the sheet, 0-based (row, column).
    pub origin: (usize, usize),
    /// Formulas without the `=`, by position in `rows`.
    pub formulas: HashMap<(usize, usize), String>,
    /// The look of cells that have one, by position in `rows`.
    pub looks: HashMap<(usize, usize), Look>,
    /// Merged areas as (first row, first column, last row, last column) in `rows`.
    pub merges: Vec<(usize, usize, usize, usize)>,
    /// Column widths in characters, by column in `rows`; `None` = not set.
    pub widths: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    pub format: Option<String>,
    pub bold: bool,
    pub fill: Option<Rgb>,
    pub align: Option<HAlign>,
}

#[derive(Debug, Default)]
pub struct Book {
    pub sheets: Vec<SheetData>,
    /// Named ranges: name and what it stands for, such as `Data!$B$2:$B$9`.
    pub names: Vec<(String, String)>,
    /// What this kind of file cannot give.
    pub report: Vec<String>,
}

/// Largest sheet imported, in rows and columns (the table dialog's limits).
pub const MAX_ROWS: usize = 5000;
pub const MAX_COLS: usize = 100;

/// Read every sheet of the workbook. Sheets with no cells are left out.
pub fn read_xlsx(path: &Path) -> Result<Vec<SheetData>, String> {
    Ok(read_book(path)?.sheets)
}

pub fn read_book(path: &Path) -> Result<Book, String> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("Cannot read the workbook: {e}"))?;
    let mut book = Book { names: wb.defined_names().to_vec(), ..Book::default() };
    let widths = column_widths(path);
    let styled = matches!(wb, Sheets::Xlsx(_));
    for name in wb.sheet_names() {
        let range = wb.worksheet_range(&name).map_err(|e| format!("Cannot read sheet \"{name}\": {e}"))?;
        let Some(start) = range.start() else { continue };
        let origin = (start.0 as usize, start.1 as usize);
        let rows: Vec<Vec<CellInput>> =
            range.rows().take(MAX_ROWS).map(|r| r.iter().take(MAX_COLS).map(cell_input).collect()).collect();
        if range.height() > MAX_ROWS || range.width() > MAX_COLS {
            book.report.push(format!("Sheet \"{name}\": rows past {MAX_ROWS} and columns past {MAX_COLS} were left out"));
        }
        let (n_rows, n_cols) = (rows.len(), rows.first().map_or(0, Vec::len));
        let inside = |r: usize, c: usize| {
            let (r, c) = (r.checked_sub(origin.0)?, c.checked_sub(origin.1)?);
            (r < n_rows && c < n_cols).then_some((r, c))
        };
        let mut sheet = SheetData { name: name.clone(), origin, widths: vec![None; n_cols], rows, ..SheetData::default() };
        if let Ok(f) = wb.worksheet_formula(&name)
            && let Some(s) = f.start()
        {
            for (r, c, text) in f.used_cells() {
                if !text.is_empty()
                    && let Some(at) = inside(r + s.0 as usize, c + s.1 as usize)
                {
                    sheet.formulas.insert(at, text.clone());
                }
            }
        }
        if let Sheets::Xlsx(x) = &mut wb {
            if let Ok(styles) = x.worksheet_style(&name) {
                for r in 0..n_rows {
                    for c in 0..n_cols {
                        let pos = ((r + origin.0) as u32, (c + origin.1) as u32);
                        if let Some(look) = styles.get(pos).map(look)
                            && look != Look::default()
                        {
                            sheet.looks.insert((r, c), look);
                        }
                    }
                }
            }
            for d in x.merge_cells_by_sheet_name(&name).unwrap_or_default() {
                if let (Some(a), Some(b)) =
                    (inside(d.start.0 as usize, d.start.1 as usize), inside(d.end.0 as usize, d.end.1 as usize))
                {
                    sheet.merges.push((a.0, a.1, b.0, b.1));
                }
            }
        }
        for &(min, max, width) in widths.get(&name).into_iter().flatten() {
            for col in min..=max.min(min + MAX_COLS) {
                if let Some(at) = col.checked_sub(origin.1 + 1).filter(|at| *at < n_cols) {
                    sheet.widths[at] = Some(width);
                }
            }
        }
        book.sheets.push(sheet);
    }
    if !styled {
        book.report.push("Number formats, fills, merged cells and column widths are only read from .xlsx files".into());
    }
    Ok(book)
}

fn look(s: &Style) -> Look {
    let format = s
        .number_format
        .as_ref()
        .map(|f| f.format_code.clone())
        .filter(|f| !f.eq_ignore_ascii_case("general") && f != "@" && ledger_numfmt::validate(f).is_ok());
    let fill = s.fill.as_ref().filter(|f| format!("{:?}", f.pattern) == "Solid").and_then(|f| f.foreground_color.as_ref());
    let fill = fill.map(|c| Rgb(c.red, c.green, c.blue)).filter(|c| *c != Rgb(255, 255, 255));
    let align = s.alignment.as_ref().and_then(|a| match format!("{:?}", a.horizontal).as_str() {
        "Left" => Some(HAlign::Left),
        "Center" | "CenterContinuous" => Some(HAlign::Center),
        "Right" => Some(HAlign::Right),
        _ => None,
    });
    Look { format, bold: s.font.as_ref().is_some_and(|f| f.is_bold()), fill, align }
}

/// `<col min max width>` of each sheet, which calamine does not give.
fn column_widths(path: &Path) -> HashMap<String, Vec<(usize, usize, f64)>> {
    let mut out = HashMap::new();
    let Ok(file) = std::fs::File::open(path) else { return out };
    let Ok(mut zip) = zip::ZipArchive::new(std::io::BufReader::new(file)) else { return out };
    let mut part = |name: &str| {
        let mut text = String::new();
        zip.by_name(name).ok()?.take(100 * 1024 * 1024).read_to_string(&mut text).ok()?;
        Some(text)
    };
    let (Some(book), Some(rels)) = (part("xl/workbook.xml"), part("xl/_rels/workbook.xml.rels")) else { return out };
    let (Ok(book), Ok(rels)) = (roxmltree::Document::parse(&book), roxmltree::Document::parse(&rels)) else { return out };
    let targets: HashMap<&str, &str> =
        rels.root_element().children().filter_map(|r| Some((r.attribute("Id")?, r.attribute("Target")?))).collect();
    for sheet in book.descendants().filter(|n| n.tag_name().name() == "sheet") {
        let id = sheet.attributes().find(|a| a.name() == "id").map(|a| a.value());
        let (Some(name), Some(target)) = (sheet.attribute("name"), id.and_then(|i| targets.get(i))) else { continue };
        let path = target.strip_prefix('/').map_or_else(|| format!("xl/{target}"), String::from);
        let Some(text) = part(&path) else { continue };
        let Ok(x) = roxmltree::Document::parse(&text) else { continue };
        let cols = x.descendants().filter(|n| n.tag_name().name() == "col").filter_map(|c| {
            let num = |k: &str| c.attribute(k)?.parse::<f64>().ok();
            Some((num("min")? as usize, num("max")? as usize, num("width")?))
        });
        out.insert(name.to_string(), cols.collect());
    }
    out
}

fn cell_input(d: &Data) -> CellInput {
    match d {
        Data::Empty => CellInput::Blank,
        Data::Float(f) => CellInput::Number(*f),
        Data::Int(i) => CellInput::Number(*i as f64),
        Data::Bool(b) => CellInput::Bool(*b),
        Data::String(s) if s.trim().is_empty() => CellInput::Blank,
        Data::String(s) => CellInput::Text(s.clone()),
        Data::DateTime(dt) => match dt.as_datetime() {
            Some(n) => CellInput::Date(n.date()),
            None => CellInput::Number(dt.as_f64()),
        },
        Data::DateTimeIso(s) | Data::DurationIso(s) => CellInput::Text(s.clone()),
        Data::Error(e) => CellInput::Text(e.to_string()),
    }
}
