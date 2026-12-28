//! Workbook sheets become computational tables (P12-S2): values, formulas as
//! table references, number formats, fills, merged header cells and column
//! widths. A formula Ledger cannot keep, or would work out differently from
//! Excel, keeps Excel's value and is listed in the report. No egui here.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use ledger_calc::{Calc, Value};
use ledger_io::xlsx_formulas::{Area, Context};
use ledger_io::xlsx_import::{Book, SheetData, read_book};
use ledger_model::formula::{from_a1, map_refs};
use ledger_model::{
    BlockId, BlockKind, Block, Cell, CellInput, Column, Command, HAlign, Merge, RowId, Shading, Table, TableId, TableKind,
};

use crate::import::table_name_from_sheet;
use crate::session::{Notice, Session};

/// One sheet to import, with the sheet rows wanted (1-based, both included).
#[derive(Debug, Clone, Copy)]
pub struct Pick {
    pub sheet: usize,
    pub from: usize,
    pub to: usize,
}

/// Every sheet, all rows.
pub fn all_sheets(book: &Book) -> Vec<Pick> {
    book.sheets
        .iter()
        .enumerate()
        .map(|(i, s)| Pick { sheet: i, from: s.origin.0 + 1, to: s.origin.0 + s.rows.len() })
        .collect()
}

/// A formula waiting to be checked against the value Excel had.
struct Formula {
    table: TableId,
    row: usize,
    col: usize,
    sheet: usize,
    /// Position in the sheet's rows.
    at: (usize, usize),
}

fn address(sheet: &SheetData, at: (usize, usize)) -> String {
    let mut col = sheet.origin.1 + at.1;
    let mut letters = vec![];
    loop {
        letters.push((b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    format!("{}{}", letters.iter().rev().collect::<String>(), sheet.origin.0 + at.0 + 1)
}

/// Why formulas were replaced, with where the first one was.
#[derive(Default)]
struct Dropped(BTreeMap<(String, &'static str), (usize, String)>);

impl Dropped {
    fn add(&mut self, sheet: &SheetData, at: (usize, usize), why: &'static str) {
        self.0.entry((sheet.name.clone(), why)).or_insert_with(|| (0, address(sheet, at))).0 += 1;
    }

    fn lines(self) -> impl Iterator<Item = String> {
        self.0.into_iter().map(|((sheet, why), (n, first))| {
            format!("Sheet \"{sheet}\": {n} formula(s) kept as values because {why} (first: {first})")
        })
    }
}

/// Does Ledger's value match what Excel saved?
fn same(value: Option<&Value>, saved: &CellInput, format: Option<&str>) -> bool {
    let near = |a: f64, b: f64| {
        let places = format.and_then(ledger_numfmt::fixed_places);
        let slack = places.map_or(0.0, |p| 0.5 * 10f64.powi(-p));
        (a - b).abs() <= slack + 1e-9 * a.abs().max(b.abs()).max(1.0)
    };
    match (value, saved) {
        (Some(Value::Number(a)), CellInput::Number(b)) => near(*a, *b),
        (Some(Value::Number(a)), CellInput::Date(d)) => near(*a, ledger_calc::serial(*d)),
        (Some(Value::Bool(a)), CellInput::Bool(b)) => a == b,
        (Some(Value::Text(a)), CellInput::Text(b)) => a == b,
        (Some(Value::Text(a)), CellInput::Blank) => a.trim().is_empty(),
        (Some(Value::Error(e)), CellInput::Text(b)) => e.kind.code() == b,
        _ => false,
    }
}

/// The table of one picked sheet, values only.
fn table_of(session: &mut Session, sheet: &SheetData, area: &Area, name: String, report: &mut Vec<String>) -> Table {
    let (r0, c0) = (area.row0 - sheet.origin.0, area.col0 - sheet.origin.1);
    let ids = &mut session.doc.ids;
    let id = ids.table();
    let rows: Vec<RowId> = (0..area.rows).map(|_| ids.row()).collect();
    let mut columns: Vec<Column> = (0..area.cols).map(|_| Column::new(ids.col())).collect();
    let line = |r: usize| &sheet.rows[r0 + r];
    let filled = |r: usize| (0..area.cols).filter(move |c| line(r)[c0 + c] != CellInput::Blank);
    let bold = |r: usize, c: usize| sheet.looks.get(&(r0 + r, c0 + c)).is_some_and(|l| l.bold);
    let has_formula = |r: usize| (0..area.cols).any(|c| sheet.formulas.contains_key(&(r0 + r, c0 + c)));
    let label_row = |r: usize| {
        filled(r).next().is_some() && !has_formula(r) && filled(r).all(|c| !matches!(line(r)[c0 + c], CellInput::Number(_)))
    };

    // Header rows: leading bold label rows; else a first row of labels.
    let mut header = (0..area.rows).take_while(|&r| label_row(r) && filled(r).all(|c| bold(r, c))).count();
    if header == 0 && area.rows > 1 && label_row(0) && line(0).iter().any(|c| matches!(c, CellInput::Text(_))) {
        header = 1;
    }
    if header == area.rows {
        header = usize::from(area.rows > 1);
    }
    let last = area.rows - 1;
    let total_row = last > header
        && filled(last).next().is_some()
        && filled(last).all(|c| bold(last, c))
        && filled(last).any(|c| matches!(line(last)[c0 + c], CellInput::Number(_)) || sheet.formulas.contains_key(&(r0 + last, c0 + c)));

    let mut cells = BTreeMap::new();
    let mut lost_bold = 0;
    for (r, &row_id) in rows.iter().enumerate() {
        for (c, column) in columns.iter().enumerate() {
            let look = sheet.looks.get(&(r0 + r, c0 + c));
            let mut cell = Cell::new(line(r)[c0 + c].clone());
            if let Some(l) = look {
                cell.format = l.format.clone();
                cell.fill = l.fill;
                if l.bold && r >= header && !(total_row && r == last) && cell.input != CellInput::Blank {
                    lost_bold += 1;
                }
            }
            if !cell.is_empty() {
                cells.insert((row_id, column.id), cell);
            }
        }
    }
    if lost_bold > 0 {
        report.push(format!("Sheet \"{}\": bold text in {lost_bold} cell(s) is not kept", sheet.name));
    }

    let any_width = sheet.widths.iter().any(Option::is_some);
    for (c, column) in columns.iter_mut().enumerate() {
        if any_width {
            column.weight = Some((sheet.widths[c0 + c].unwrap_or(8.43) * 10.0).round().max(1.0) as u32);
        }
        // The column's alignment when its filled body cells agree on one.
        let mut aligns = (header..area.rows)
            .filter(|&r| line(r)[c0 + c] != CellInput::Blank)
            .map(|r| sheet.looks.get(&(r0 + r, c0 + c)).and_then(|l| l.align));
        let first: Option<HAlign> = aligns.next().flatten();
        column.align = first.filter(|f| aligns.all(|a| a == Some(*f)));
    }

    let mut merges = vec![];
    let mut split = 0;
    for &(mr0, mc0, mr1, mc1) in &sheet.merges {
        if mr0 < r0 || mr0 >= r0 + area.rows || mc0 < c0 || mc1 >= c0 + area.cols {
            continue;
        }
        if mr0 == mr1 && mr0 - r0 < header && mc1 > mc0 {
            merges.push(Merge { row: rows[mr0 - r0], col: columns[mc0 - c0].id, span: (mc1 - mc0 + 1) as u32 });
        } else {
            split += 1;
        }
    }
    if split > 0 {
        report.push(format!("Sheet \"{}\": {split} merged area(s) outside the header were split", sheet.name));
    }

    let mut style = ledger_model::TableStyle { total_row, ..Default::default() };
    // Cell fills carry Excel's colours; no grey of Ledger's own on top.
    if !sheet.looks.is_empty() {
        style.shading = Shading::None;
    }
    Table { id, name, kind: TableKind::Computational, rows, columns, header_rows: header as u32, style, merges, cells }
}

impl Session {
    /// Add the picked sheets as computational tables after block `after` (at
    /// the end if None), in one undo step. Gives how many tables were added and
    /// what was changed or left out.
    pub fn import_book(&mut self, after: Option<BlockId>, book: &Book, picks: &[Pick]) -> (usize, Vec<String>) {
        let mut report = book.report.clone();
        let mut dropped = Dropped::default();
        let mut areas: Vec<Option<Area>> = vec![None; book.sheets.len()];
        let mut used: HashSet<String> = HashSet::new();
        for p in picks {
            let Some(s) = book.sheets.get(p.sheet) else { continue };
            let row0 = s.origin.0.max(p.from.saturating_sub(1));
            let end = (s.origin.0 + s.rows.len()).min(p.to);
            let cols = s.rows.first().map_or(0, Vec::len);
            if row0 >= end || cols == 0 {
                report.push(format!("Sheet \"{}\": the rows chosen are empty", s.name));
                continue;
            }
            let base = table_name_from_sheet(&s.name);
            let name = std::iter::once(base.clone())
                .chain((2..).map(|n| format!("{base}_{n}")))
                .find(|n| self.doc.table_by_name(n).is_none() && !used.contains(n))
                .expect("some name is free");
            used.insert(name.clone());
            areas[p.sheet] = Some(Area { table: name, row0, col0: s.origin.1, rows: end - row0, cols });
        }

        // All tables first, so formulas can refer to any of them.
        let mut candidate = self.doc.clone();
        let mut added: Vec<TableId> = vec![];
        let mut formulas: Vec<Formula> = vec![];
        for (i, area) in areas.iter().enumerate() {
            let Some(area) = area else { continue };
            let sheet = &book.sheets[i];
            let table = table_of(self, sheet, area, area.table.clone(), &mut report);
            let r0 = area.row0 - sheet.origin.0;
            let mut at: Vec<_> = sheet.formulas.keys().filter(|(r, c)| *r >= r0 && r - r0 < area.rows && *c < area.cols).collect();
            at.sort();
            for &(r, c) in at {
                formulas.push(Formula { table: table.id, row: r - r0, col: c, sheet: i, at: (r, c) });
            }
            added.push(table.id);
            candidate.tables.insert(table.id, table);
        }

        let context = Context { sheets: &book.sheets, areas: &areas, names: &book.names };
        let mut waiting = vec![];
        for f in formulas {
            let sheet = &book.sheets[f.sheet];
            match context.translate(f.sheet, &sheet.formulas[&f.at]) {
                Ok(text) => {
                    let stored = from_a1(&candidate, f.table, &text);
                    let t = candidate.tables.get_mut(&f.table).expect("just added");
                    let key = (t.rows[f.row], t.columns[f.col].id);
                    let mut cell = t.cells.remove(&key).unwrap_or_else(|| Cell::new(CellInput::Blank));
                    cell.input = CellInput::Formula(stored);
                    t.cells.insert(key, cell);
                    waiting.push(f);
                }
                Err(why) => dropped.add(sheet, f.at, why),
            }
        }

        // Keep Excel's value where Ledger gets another. Start with the cells
        // that do not lean on another wrong one, so only the causes change.
        loop {
            let calc = Calc::new(&candidate);
            let key = |f: &Formula| {
                let t = &candidate.tables[&f.table];
                (f.table, t.rows[f.row], t.columns[f.col].id)
            };
            let wrong: Vec<usize> = (0..waiting.len())
                .filter(|&i| {
                    let f = &waiting[i];
                    let (table, row, col) = key(f);
                    let format = candidate.tables[&table].cell(row, col).and_then(|c| c.format.as_deref());
                    !same(calc.value(table, row, col), &book.sheets[f.sheet].rows[f.at.0][f.at.1], format)
                })
                .collect();
            if wrong.is_empty() {
                break;
            }
            let bad: HashSet<_> = wrong.iter().map(|&i| key(&waiting[i])).collect();
            let leans = |i: usize| {
                let (table, row, col) = key(&waiting[i]);
                let Some(CellInput::Formula(text)) = candidate.tables[&table].cell(row, col).map(|c| &c.input) else { return false };
                let mut yes = false;
                map_refs(text, |r| {
                    let id = r.table.unwrap_or(table);
                    if let Some(t) = candidate.tables.get(&id)
                        && let Some(((r0, r1), (c0, c1))) = r.span_in(t)
                    {
                        yes |= bad.iter().any(|&(bt, br, bc)| {
                            bt == id
                                && t.row_index(br).is_some_and(|x| x >= r0 && x <= r1)
                                && t.col_index(bc).is_some_and(|x| x >= c0 && x <= c1)
                        });
                    }
                    String::new()
                });
                yes
            };
            let mut causes: Vec<usize> = wrong.iter().copied().filter(|&i| !leans(i)).collect();
            if causes.is_empty() {
                causes = wrong;
            }
            for i in causes.into_iter().rev() {
                let f = waiting.remove(i);
                let sheet = &book.sheets[f.sheet];
                let t = candidate.tables.get_mut(&f.table).expect("just added");
                let k = (t.rows[f.row], t.columns[f.col].id);
                if let Some(cell) = t.cells.get_mut(&k) {
                    cell.input = sheet.rows[f.at.0][f.at.1].clone();
                }
                dropped.add(sheet, f.at, "Ledger would give a different result");
            }
        }

        let start = after.and_then(|a| self.doc.block_index(a)).map_or(self.doc.blocks.len(), |i| i + 1);
        let cmds: Vec<Command> = (start..)
            .zip(&added)
            .map(|(index, id)| {
                let block = Block { id: self.doc.ids.block(), kind: BlockKind::Table { table: *id } };
                Command::AddTable { index, block: block.id, table: candidate.tables[id].clone() }
            })
            .collect();
        report.extend(dropped.lines());
        let n = cmds.len();
        if n == 0 || self.apply(Command::Batch(cmds)).is_err() {
            return (0, report);
        }
        (n, report)
    }
}

/// The notice after an import of `n` sheets.
pub fn imported_notice(n: usize) -> Notice {
    match n {
        0 => Notice::Error("The workbook has no cells to import.".into()),
        1 => Notice::Info("Imported 1 sheet as a table.".into()),
        n => Notice::Info(format!("Imported {n} sheets as tables.")),
    }
}

/// Import every sheet of the workbook at `path`. Gives the report.
pub fn import_xlsx(session: &mut Session, after: Option<BlockId>, path: &Path) -> Vec<String> {
    match read_book(path) {
        Err(e) => {
            session.notice = Some(Notice::Error(e));
            vec![]
        }
        Ok(book) => {
            let (n, report) = session.import_book(after, &book, &all_sheets(&book));
            session.notice = Some(imported_notice(n));
            report
        }
    }
}
