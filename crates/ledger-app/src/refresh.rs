//! Refresh linked tables from this month's file (P12-S3): rows are matched by
//! the labels of the key column and columns by their header labels, so the
//! source may move them about. Only typed cells change, never formulas, and
//! the whole refresh is one undo step. No egui here.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use ledger_io::source::{Grid, load};
use ledger_model::formula::{Ref, cell_name, map_refs, shift, stored_ref};
use ledger_model::{Cell, CellInput, Column, Command, Document, RowId, SourceLink, Table, TableId, TableKind, restructure};

use crate::session::{Notice, Session};

/// What a refresh did, in sentences.
#[derive(Debug, Default)]
pub struct Refresh {
    pub changed: usize,
    pub lines: Vec<String>,
}

/// A label as it is compared: case, spacing and a closing colon do not count.
fn label(c: &CellInput) -> String {
    let s = match c {
        CellInput::Text(s) => s.clone(),
        CellInput::Number(n) => n.to_string(),
        CellInput::Date(d) => d.to_string(),
        _ => String::new(),
    };
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches([':', '.']).to_lowercase()
}

/// `*` and `?` in a file name.
fn wildcard(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) && p[i] != '*' {
            (i, j) = (i + 1, j + 1);
        } else if i < p.len() && p[i] == '*' {
            (star, mark, i) = (Some(i), j, i + 1);
        } else if let Some(s) = star {
            mark += 1;
            (i, j) = (s + 1, mark);
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// The file a link means: relative to `folder`; with `*` or `?`, the newest match.
pub fn resolve(path: &str, folder: Option<&Path>) -> Result<PathBuf, String> {
    let given = Path::new(path);
    let full = match folder {
        Some(f) if given.is_relative() => f.join(given),
        _ => given.to_path_buf(),
    };
    let name = full.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    if !name.contains(['*', '?']) {
        return if full.is_file() { Ok(full) } else { Err(format!("The file {path} was not found.")) };
    }
    let dir = full.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| wildcard(&name, n) && !n.starts_with("~$")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max()
        .map(|(_, p)| p)
        .ok_or_else(|| format!("No file matches {path}."))
}

/// Where the labels are in the source: the row that holds most of the table's
/// headings, and the source column for each table column.
fn headings(table: &Table, grid: &Grid, key: usize) -> Option<(usize, Vec<Option<usize>>)> {
    // Each column's heading: the lowest header row that says something.
    let wanted: Vec<String> = (0..table.columns.len())
        .map(|c| {
            (0..table.header_rows as usize)
                .rev()
                .map(|r| table.cell_at(r, c).map_or(String::new(), |x| label(&x.input)))
                .find(|s| !s.is_empty())
                .unwrap_or_default()
        })
        .collect();
    let matched = |row: &[CellInput]| -> Vec<Option<usize>> {
        let found: Vec<String> = row.iter().map(label).collect();
        wanted.iter().map(|w| found.iter().position(|f| !w.is_empty() && f == w)).collect()
    };
    let score = |m: &[Option<usize>]| m.iter().enumerate().filter(|(c, at)| *c != key && at.is_some()).count();
    let mut best: Option<(usize, Vec<Option<usize>>)> = None;
    for (r, row) in grid.iter().enumerate() {
        let m = matched(row);
        if score(&m) > best.as_ref().map_or(0, |b| score(&b.1)) {
            best = Some((r, m));
        }
    }
    best
}

/// What a refresh of one table will do.
struct Plan {
    cells: Vec<Command>,
    /// Rows the file no longer has, with their labels (only when rows are followed).
    gone: Vec<(RowId, String)>,
    /// Rows the file has and the table not: the cells by column position.
    added: Vec<Vec<(usize, CellInput)>>,
}

/// The changes that bring `table` up to date, with what could not be matched.
fn changes(table: &Table, link: &SourceLink, grid: &Grid, report: &mut Refresh) -> Result<Plan, String> {
    let name = &table.name;
    let key = table.col_index(link.key).ok_or_else(|| format!("{name}: the label column is gone; link it again."))?;
    let (head, mut columns) =
        headings(table, grid, key).ok_or_else(|| format!("{name}: the file has none of the table's column headings."))?;
    // The labels of the rows are under the key column's heading, else in the
    // first column that holds one of them.
    let header_rows = table.header_rows as usize;
    let ours: Vec<String> =
        (header_rows..table.rows.len()).map(|r| table.cell_at(r, key).map_or(String::new(), |x| label(&x.input))).collect();
    let at_key = columns[key].or_else(|| {
        let set: HashSet<&str> = ours.iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
        let width = grid.iter().map(Vec::len).max().unwrap_or(0);
        (0..width)
            .map(|c| (grid.iter().skip(head + 1).filter(|row| row.get(c).is_some_and(|v| set.contains(label(v).as_str()))).count(), c))
            .filter(|(n, _)| *n > 0)
            .max_by_key(|(n, c)| (*n, usize::MAX - *c))
            .map(|(_, c)| c)
    });
    let at_key = at_key.ok_or_else(|| format!("{name}: none of its row labels are in the file."))?;
    columns[key] = None;

    let lost: Vec<String> = (0..table.columns.len())
        .filter(|&c| c != key && columns[c].is_none())
        // A calculated column is not expected in the file.
        .filter(|&c| (header_rows..table.rows.len()).any(|r| table.cell_at(r, c).is_some_and(|x| !matches!(x.input, CellInput::Formula(_) | CellInput::Blank))))
        .filter_map(|c| table.cell_at(header_rows.checked_sub(1)?, c))
        .filter_map(|x| match &x.input {
            CellInput::Text(s) => Some(s.clone()),
            _ => None,
        })
        .collect();
    if !lost.is_empty() {
        report.lines.push(format!("{name}: no column in the file for {}", lost.join(", ")));
    }

    let mut cmds = vec![];
    let mut missing = vec![];
    let mut gone = vec![];
    let mut used = HashSet::new();
    // Source rows that have a row already, typed or not.
    let known: HashSet<&str> = ours.iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
    for (i, want) in ours.iter().enumerate() {
        let r = header_rows + i;
        let typed = |c: usize| !matches!(table.cell_at(r, c).map(|x| &x.input), Some(CellInput::Formula(_)));
        if want.is_empty() || !(0..table.columns.len()).any(|c| columns[c].is_some() && typed(c)) {
            continue;
        }
        let mut found = grid.iter().enumerate().skip(head + 1).filter(|(_, row)| row.get(at_key).is_some_and(|v| label(v) == *want));
        let Some((at, row)) = found.next() else {
            // A totals row is worked out here, so the file need not have it.
            if !(table.style.total_row && r + 1 == table.rows.len()) {
                if link.follow_rows {
                    gone.push((table.rows[r], want.clone()));
                    continue;
                }
                missing.push(table.cell_at(r, key).map_or(String::new(), |x| label(&x.input)));
            }
            continue;
        };
        used.insert(at);
        if found.next().is_some() {
            report.lines.push(format!("{name}: \"{want}\" is in the file twice; the first was used"));
        }
        for (c, source) in columns.iter().enumerate() {
            let Some(source) = *source else { continue };
            if !typed(c) {
                continue;
            }
            let (row_id, col_id) = (table.rows[r], table.columns[c].id);
            let old = table.cell(row_id, col_id);
            let input = row.get(source).cloned().unwrap_or(CellInput::Blank);
            if old.map_or(&CellInput::Blank, |x| &x.input) == &input {
                continue;
            }
            let mut cell = old.cloned().unwrap_or_else(|| Cell::new(CellInput::Blank));
            cell.input = input;
            report.changed += 1;
            cmds.push(Command::SetCell { table: table.id, row: row_id, col: col_id, cell: (!cell.is_empty()).then_some(cell) });
        }
    }
    if !missing.is_empty() {
        report.lines.push(format!("{name}: not found in the file, left as they were: {}", missing.join(", ")));
    }
    let extra: Vec<&Vec<CellInput>> = grid
        .iter()
        .enumerate()
        .skip(head + 1)
        .filter(|(at, row)| {
            !used.contains(at) && row.get(at_key).is_some_and(|v| !label(v).is_empty() && !known.contains(label(v).as_str()))
        })
        .map(|(_, row)| row)
        .collect();
    let mut added = vec![];
    if link.follow_rows {
        // Nothing matched: more likely the wrong file than every row replaced.
        if used.is_empty() && !known.is_empty() {
            return Err(format!("{name}: none of its rows are in the file, so nothing was changed."));
        }
        for row in extra {
            let mut line = vec![(key, row.get(at_key).cloned().unwrap_or(CellInput::Blank))];
            for (c, source) in columns.iter().enumerate() {
                if let Some(v) = source.and_then(|s| row.get(s)) {
                    line.push((c, v.clone()));
                }
            }
            added.push(line);
        }
    } else if !extra.is_empty() {
        report.lines.push(format!("{name}: {} row(s) of the file have no row in the table", extra.len()));
    }
    Ok(Plan { cells: cmds, gone, added })
}

/// Commands as they are made, each seeing what the ones before did.
struct Steps {
    doc: Document,
    cmds: Vec<Command>,
}

impl Steps {
    fn push(&mut self, cmd: Command) -> Result<(), String> {
        cmd.clone().apply(&mut self.doc).map_err(|e| e.to_string())?;
        self.cmds.push(cmd);
        Ok(())
    }
}

/// The formula cells that use only removed rows of table `id`, so will show `#REF!`.
fn users_of_rows(doc: &Document, id: TableId, gone: &[RowId]) -> Vec<(TableId, RowId, ledger_model::ColId)> {
    let mut out = vec![];
    for t in doc.tables.values() {
        for (&(row, col), cell) in &t.cells {
            if t.id == id && gone.contains(&row) {
                continue;
            }
            let CellInput::Formula(f) = &cell.input else { continue };
            let mut lost = false;
            map_refs(f, |r| {
                lost |= r.table.unwrap_or(t.id) == id && gone.contains(&r.start.0) && r.end.is_none_or(|e| gone.contains(&e.0));
                String::new()
            });
            if lost {
                out.push((t.id, row, col));
            }
        }
    }
    out
}

/// Take away the rows that are gone and add the new ones above the totals row.
fn change_rows(steps: &mut Steps, id: TableId, plan: &Plan, report: &mut Refresh) -> Result<(), String> {
    if !plan.gone.is_empty() {
        let rows: Vec<RowId> = plan.gone.iter().map(|(r, _)| *r).collect();
        let lost = users_of_rows(&steps.doc, id, &rows);
        for c in restructure::on_delete(&steps.doc, id, &rows, &[]) {
            steps.push(c)?;
        }
        for &row in &rows {
            steps.push(Command::DeleteRow { table: id, row })?;
        }
        let names = plan.gone.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join(", ");
        report.lines.push(format!("{}: removed, no longer in the file: {names}", steps.doc.tables[&id].name));
        for (table, row, col) in &lost {
            let t = &steps.doc.tables[table];
            if let (Some(r), Some(c)) = (t.row_index(*row), t.col_index(*col)) {
                report.lines.push(format!("{} {} now shows #REF!: it used a removed row ({names})", t.name, cell_name(r, c)));
            }
        }
    }
    if plan.added.is_empty() {
        return Ok(());
    }
    let t = &steps.doc.tables[&id];
    let header = t.header_rows as usize;
    let end = t.rows.len() - usize::from(t.style.total_row && t.rows.len() > header);
    let last_body = (end > header).then(|| t.rows[end - 1]);
    let columns: Vec<Column> = t.columns.clone();
    let mut new_rows = vec![];
    for (n, line) in plan.added.iter().enumerate() {
        let at = end + n;
        let row = steps.doc.ids.row();
        // Formulas and formats follow the row above.
        let above = (at > header).then(|| steps.doc.tables[&id].rows[at - 1]);
        steps.push(Command::InsertRow { table: id, at, row, cells: vec![] })?;
        for (c, column) in columns.iter().enumerate() {
            let template = above.and_then(|a| steps.doc.tables[&id].cell(a, column.id)).cloned();
            let input = match line.iter().find(|(i, _)| *i == c) {
                Some((_, v)) => v.clone(),
                None => match template.as_ref().map(|x| &x.input) {
                    Some(CellInput::Formula(f)) => CellInput::Formula(shift(&steps.doc, id, f, 1, 0)),
                    _ => CellInput::Blank,
                },
            };
            let cell = Cell { format: template.and_then(|x| x.format), ..Cell::new(input) };
            if !cell.is_empty() {
                steps.push(Command::SetCell { table: id, row, col: column.id, cell: Some(cell) })?;
            }
        }
        new_rows.push(row);
    }
    report.lines.push(format!("{}: {} row(s) added from the file", steps.doc.tables[&id].name, new_rows.len()));
    if let (Some(old), Some(&new)) = (last_body, new_rows.last()) {
        widen(steps, id, old, new)?;
    }
    Ok(())
}

/// Ranges that ended on the last body row, outside those rows (totals, other
/// tables), now end on the new last row.
fn widen(steps: &mut Steps, id: TableId, old: RowId, new: RowId) -> Result<(), String> {
    let t = &steps.doc.tables[&id];
    let header = t.header_rows as usize;
    let body: HashSet<RowId> = t.rows[header..t.rows.len() - usize::from(t.style.total_row)].iter().copied().collect();
    let rewrite = |own: Option<TableId>, text: &str| {
        let out = map_refs(text, |r| {
            let hit = r.table.or(own) == Some(id)
                && r.end.is_some_and(|e| e.0 == old)
                && t.row_index(r.start.0).is_some_and(|i| i >= header);
            let end = r.end.map(|e| if hit { (new, e.1) } else { e });
            stored_ref(&Ref { end, ..*r })
        });
        (out != text).then_some(out)
    };
    let mut cmds = vec![];
    for table in steps.doc.tables.values() {
        for (&(row, col), cell) in &table.cells {
            if table.id == id && body.contains(&row) {
                continue;
            }
            if let CellInput::Formula(f) = &cell.input
                && let Some(f) = rewrite(Some(table.id), f)
            {
                let cell = Some(Cell { input: CellInput::Formula(f), ..cell.clone() });
                cmds.push(Command::SetCell { table: table.id, row, col, cell });
            }
        }
    }
    for (name, target) in &steps.doc.names {
        if let Some(target) = rewrite(None, target) {
            cmds.push(Command::SetName { name: name.clone(), target: Some(target) });
        }
    }
    cmds.into_iter().try_for_each(|c| steps.push(c))
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

impl Session {
    /// The folder links are relative to.
    fn folder(&self) -> Option<PathBuf> {
        self.path().and_then(Path::parent).map(Path::to_path_buf)
    }

    /// `path` as it is stored: relative to the document's folder when inside it.
    pub fn link_path(&self, path: &Path) -> String {
        let inside = self.folder().and_then(|f| path.strip_prefix(f).ok().map(Path::to_path_buf));
        inside.as_deref().unwrap_or(path).to_string_lossy().into_owned()
    }

    /// Link a table to a file, or take the link away (`None`).
    pub fn set_source(&mut self, table: TableId, source: Option<SourceLink>) -> bool {
        self.apply(Command::SetSource { table, source: source.map(Box::new) }).is_ok()
    }

    /// Bring every linked table up to date, as one undo step.
    pub fn refresh_data(&mut self) -> Refresh {
        let mut report = Refresh::default();
        let folder = self.folder();
        let mut steps = Steps { doc: self.doc.clone(), cmds: vec![] };
        let links: Vec<(TableId, SourceLink)> = self.doc.sources.iter().map(|(t, s)| (*t, s.clone())).collect();
        for (id, mut link) in links {
            let Some(table) = steps.doc.tables.get(&id) else { continue };
            let name = table.name.clone();
            let plan = resolve(&link.path, folder.as_deref())
                .and_then(|p| load(&p, link.sheet.as_deref(), link.range.as_deref()).map(|g| (p, g)))
                .and_then(|(p, g)| changes(table, &link, &g, &mut report).map(|plan| (p, plan)));
            let done = plan.and_then(|(file, mut plan)| {
                let n = plan.cells.len();
                report.lines.push(format!("{name}: {n} cell(s) changed, from {}", file.display()));
                for c in std::mem::take(&mut plan.cells) {
                    steps.push(c)?;
                }
                change_rows(&mut steps, id, &plan, &mut report)?;
                link.refreshed = Some(now());
                steps.push(Command::SetSource { table: id, source: Some(Box::new(link)) })
            });
            if let Err(e) = done {
                report.lines.push(if e.starts_with(&name) { e } else { format!("{name}: {e}") });
            }
        }
        // The ids used for new rows were taken from the copy.
        self.doc.ids = steps.doc.ids.clone();
        if !steps.cmds.is_empty() && self.apply(Command::Batch(steps.cmds)).is_err() {
            self.notice = Some(Notice::Error("The refresh could not be applied.".into()));
        }
        report
    }

    /// Where a table comes from and how that stands, for its tab.
    pub fn link_status(&self, table: TableId) -> Option<String> {
        let link = self.doc.sources.get(&table)?;
        let state = match resolve(&link.path, self.folder().as_deref()) {
            Err(_) => "file missing".into(),
            Ok(_) => link.refreshed.as_ref().map_or("not refreshed yet".into(), |t| format!("last refreshed {t}")),
        };
        Some(format!("Linked to {} · {state}", link.path))
    }

    /// A new data table with the columns and rows of the file, linked to it.
    pub fn new_table_from_file(&mut self, path: &Path) -> Result<TableId, String> {
        let grid = load(path, None, None)?;
        let filled = |row: &Vec<CellInput>| row.iter().filter(|c| **c != CellInput::Blank).count();
        let width = grid.iter().map(Vec::len).max().unwrap_or(0);
        let head = grid
            .iter()
            .position(|r| filled(r) >= width.clamp(1, 2) && r.iter().all(|c| !matches!(c, CellInput::Number(_))))
            .ok_or("The file has no row of column headings.")?;
        let cols: Vec<usize> = (0..grid[head].len()).filter(|&c| !label(&grid[head][c]).is_empty()).collect();
        if cols.is_empty() {
            return Err("The file has no row of column headings.".into());
        }
        let body: Vec<&Vec<CellInput>> =
            grid[head + 1..].iter().filter(|r| r.get(cols[0]).is_some_and(|c| !label(c).is_empty())).collect();
        if body.len() > crate::table_edit::MAX_NEW_ROWS || cols.len() > crate::table_edit::MAX_NEW_COLS {
            return Err("The file is larger than a table can hold.".into());
        }
        let base = crate::import::table_name_from_sheet(&path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned()));
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}_{n}")))
            .find(|n| self.doc.table_by_name(n).is_none())
            .expect("some name is free");
        let ids = &mut self.doc.ids;
        let id = ids.table();
        let rows: Vec<RowId> = (0..=body.len()).map(|_| ids.row()).collect();
        let columns: Vec<Column> = cols.iter().map(|_| Column::new(ids.col())).collect();
        let mut cells = std::collections::BTreeMap::new();
        for (r, row) in std::iter::once(&grid[head]).chain(body.iter().copied()).enumerate() {
            for (c, &at) in cols.iter().enumerate() {
                let input = row.get(at).cloned().unwrap_or(CellInput::Blank);
                if input != CellInput::Blank {
                    cells.insert((rows[r], columns[c].id), Cell::new(input));
                }
            }
        }
        let link = SourceLink {
            path: self.link_path(path),
            sheet: None,
            range: None,
            key: columns[0].id,
            follow_rows: true,
            on_open: false,
            refreshed: Some(now()),
        };
        let table = Table {
            id,
            name,
            kind: TableKind::Computational,
            rows,
            columns,
            header_rows: 1,
            style: Default::default(),
            merges: vec![],
            cells,
        };
        let cmds = vec![Command::AddDataTable { table }, Command::SetSource { table: id, source: Some(Box::new(link)) }];
        self.apply(Command::Batch(cmds)).map_err(|e| e.to_string())?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn wildcards() {
        assert!(super::wildcard("TB_*.xlsx", "tb_2026-11.XLSX"));
        assert!(super::wildcard("m??.csv", "may.csv"));
        assert!(!super::wildcard("TB_*.xlsx", "TB.xlsx"));
    }
}
