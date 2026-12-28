//! Refresh linked tables from this month's file (P12-S3): rows are matched by
//! the labels of the key column and columns by their header labels, so the
//! source may move them about. Only typed cells change, never formulas, and
//! the whole refresh is one undo step. No egui here.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use ledger_io::source::{Grid, load};
use ledger_model::{Cell, CellInput, Command, SourceLink, Table, TableId};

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

/// The cell changes that bring `table` up to date, with what could not be matched.
fn changes(table: &Table, link: &SourceLink, grid: &Grid, report: &mut Refresh) -> Result<Vec<Command>, String> {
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
    let mut used = HashSet::new();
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
    let extra = grid
        .iter()
        .enumerate()
        .skip(head + 1)
        .filter(|(at, row)| !used.contains(at) && row.get(at_key).is_some_and(|v| !label(v).is_empty()))
        .count();
    if extra > 0 {
        report.lines.push(format!("{name}: {extra} row(s) of the file have no row in the table"));
    }
    Ok(cmds)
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
        let mut cmds = vec![];
        let links: Vec<(TableId, SourceLink)> = self.doc.sources.iter().map(|(t, s)| (*t, s.clone())).collect();
        for (id, mut link) in links {
            let Some(table) = self.doc.tables.get(&id) else { continue };
            let result = resolve(&link.path, folder.as_deref())
                .and_then(|p| load(&p, link.sheet.as_deref(), link.range.as_deref()).map(|g| (p, g)))
                .and_then(|(p, g)| changes(table, &link, &g, &mut report).map(|c| (p, c)));
            match result {
                Ok((file, mut c)) => {
                    report.lines.insert(0, format!("{}: {} cell(s) changed, from {}", table.name, c.len(), file.display()));
                    cmds.append(&mut c);
                    link.refreshed = Some(now());
                    cmds.push(Command::SetSource { table: id, source: Some(Box::new(link)) });
                }
                Err(e) => report.lines.push(if e.starts_with(&table.name) { e } else { format!("{}: {e}", table.name) }),
            }
        }
        if !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_err() {
            self.notice = Some(Notice::Error("The refresh could not be applied.".into()));
        }
        report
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
