//! Tables and placeholders of an HTML template (P12-S6). A table keeps its
//! header rows, column widths, lines and cell backgrounds. With
//! `data-ledger-table="Name"` it is a computational table; `data-ledger-name`
//! on a cell names it; `{{name}}` in the text shows that cell; and
//! `data-ledger-chart="Name"` puts a chart of a table where the element stands.

use ledger_model::formula::{Ref, from_a1, stored_ref, valid_range_name};
use ledger_model::{
    Borders, CellInput, ChartId, ChartKind, ChartRange, ChartSpec, HAlign, Run, Shading, TableId, TableKind,
    TextStyle, valid_table_name,
};
use scraper::node::Element;
use scraper::{ElementRef, Selector};

use super::style::{Computed, length};
use super::{Context, Item, Reader};
use crate::html_paste::{CellLook, Placed, read_table};

pub(super) struct ChartMark {
    table: String,
    kind: ChartKind,
    title: String,
}

impl ChartMark {
    pub(super) fn read(table: &str, e: &Element) -> Self {
        let kind = match e.attr("data-ledger-kind").unwrap_or("").to_ascii_lowercase().as_str() {
            "bar" => ChartKind::Bar,
            "line" => ChartKind::Line,
            "pie" => ChartKind::Pie,
            _ => ChartKind::Column,
        };
        let title = e.attr("data-title").or_else(|| e.attr("title")).unwrap_or("").to_string();
        ChartMark { table: table.trim().to_string(), kind, title }
    }
}

impl Reader {
    /// The computed styles from the table down to `cell`, outermost first,
    /// each with what its element declared.
    fn chain(&self, table: ElementRef, computed: &Computed, cell: ElementRef) -> Vec<(Computed, std::collections::HashMap<String, String>)> {
        let mut path: Vec<ElementRef> = std::iter::once(cell)
            .chain(cell.ancestors().filter_map(ElementRef::wrap).take_while(|a| a.id() != table.id()))
            .collect();
        path.reverse();
        let mut out = vec![(computed.clone(), self.sheet.cascade(table))];
        for e in path {
            let declared = self.sheet.cascade(e);
            let parent = &out.last().expect("the table").0;
            let mut own = parent.child(e.value().name(), &declared);
            if let Some(a) = e.value().attr("align") {
                let mut align = declared.clone();
                align.entry("text-align".into()).or_insert_with(|| a.to_string());
                own = parent.child(e.value().name(), &align);
            }
            out.push((own, declared));
        }
        out
    }

    pub(super) fn table(&mut self, element: ElementRef, computed: Computed, cx: &Context) {
        // The caption is a paragraph of its own above the table.
        let mut inner = cx.clone();
        inner.computed = computed.clone();
        for c in element.children() {
            if c.value().as_element().is_some_and(|e| e.name() == "caption") {
                self.node(c, &inner);
            }
        }
        let n = *element;
        let mut doc = std::mem::replace(&mut self.doc, ledger_model::Document::new(""));
        let read = read_table(n, &mut doc, &mut |cell| {
            let Some(cell) = ElementRef::wrap(cell) else { return CellLook { align: None, fill: None, bold: false } };
            let chain = self.chain(element, &computed, cell);
            let own = &chain.last().expect("the cell").0;
            // A row's or section's background shows through its cells.
            let fill = chain.iter().skip(1).rev().find_map(|(c, _)| c.fill).or_else(|| {
                cell.value().attr("bgcolor").and_then(super::style::colour)
            });
            let align = match own.align {
                ledger_model::Alignment::Center => Some(HAlign::Center),
                ledger_model::Alignment::Right => Some(HAlign::Right),
                ledger_model::Alignment::Left => chain.iter().any(|(_, d)| d.contains_key("text-align")).then_some(HAlign::Left),
                ledger_model::Alignment::Justify => None,
            };
            let bold = own.bold
                || cell.descendants().filter_map(ElementRef::wrap).any(|d| matches!(d.value().name(), "b" | "strong"));
            CellLook { align, fill, bold }
        });
        self.doc = doc;
        let Some((id, placed)) = read else { return };
        self.look(element, &computed, id, &placed);
        self.bind(element, id, &placed);
        self.items.push(Item::Block(ledger_model::BlockKind::Table { table: id }));
    }

    /// Widths, lines, backgrounds and text size.
    fn look(&mut self, element: ElementRef, computed: &Computed, id: TableId, placed: &[Placed]) {
        let text_pt = self.doc.page.text_width_mm() * 72.0 / 25.4;
        let width_of = |e: ElementRef| {
            let declared = self.sheet.cascade(e);
            declared.get("width").map(String::as_str).and_then(|w| length(w, computed.size_pt, text_pt)).or_else(|| {
                let w = e.value().attr("width")?;
                match w.strip_suffix('%') {
                    Some(p) => p.trim().parse::<f32>().ok().map(|p| p / 100.0 * text_pt),
                    None => w.parse::<f32>().ok().map(|px| px * 0.75),
                }
            })
        };
        let ncols = self.doc.tables[&id].columns.len();
        let mut widths: Vec<Option<f32>> = vec![None; ncols];
        let cols = Selector::parse("col").expect("a fixed selector");
        for (w, col) in widths.iter_mut().zip(element.select(&cols)) {
            *w = width_of(col);
        }
        let (mut across, mut down) = (false, false);
        let mut fills = vec![];
        for p in placed {
            let Some(cell) = ElementRef::wrap(p.node) else { continue };
            if p.span == 1 && widths[p.col].is_none() {
                widths[p.col] = width_of(cell);
            }
            let chain = self.chain(element, computed, cell);
            // Lines may be set on the cell or its row.
            for (_, d) in chain.iter().skip(1) {
                let side = |s: &str| d.get(&format!("border-side-{s}")).is_some_and(|v| v != "none");
                across |= side("top") || side("bottom");
                down |= side("left") || side("right");
            }
            if let Some(fill) = chain.iter().skip(1).rev().find_map(|(c, _)| c.fill) {
                fills.push((p.row, p.col, fill));
            }
        }
        let outer = self.sheet.cascade(element);
        let boxed = outer.get("border").is_some_and(|v| v != "none");
        let attr = element.value().attr("border").is_some_and(|b| b != "0");
        let Some(t) = self.doc.tables.get_mut(&id) else { return };
        // Columns without a width share what the others leave.
        let known: f32 = widths.iter().flatten().sum();
        let unknown = widths.iter().filter(|w| w.is_none()).count();
        if unknown < ncols {
            let each = ((text_pt - known) / unknown.max(1) as f32).max(20.0);
            for (c, w) in t.columns.iter_mut().zip(&widths) {
                c.weight = Some(w.unwrap_or(each).round().clamp(1.0, 10_000.0) as u32);
            }
        }
        t.style.borders = if attr || down {
            Borders::Grid
        } else if across {
            Borders::Rows
        } else if boxed {
            Borders::Outline
        } else {
            Borders::None
        };
        // The template's backgrounds, header rows included, not Ledger's grey.
        t.style.shading = Shading::None;
        for (r, c, fill) in fills {
            let key = (t.rows[r], t.columns[c].id);
            t.cells.entry(key).or_insert_with(|| ledger_model::Cell::new(CellInput::Blank)).fill = Some(fill);
        }
        // The template's own size: Ledger's default for tables is smaller.
        let pt = computed.size_pt.clamp(ledger_model::TableStyle::MIN_FONT_PT, ledger_model::TableStyle::MAX_FONT_PT);
        t.style.font_pt = Some(pt);
    }

    /// `data-ledger-table` and `data-ledger-name`.
    fn bind(&mut self, element: ElementRef, id: TableId, placed: &[Placed]) {
        let Some(name) = element.value().attr("data-ledger-table").map(str::trim) else { return };
        if !valid_table_name(name) || self.doc.table_by_name(name).is_some() {
            self.report.insert(format!("\"{name}\" cannot name a table, so it was left as it is"));
            return;
        }
        let Some(t) = self.doc.tables.get_mut(&id) else { return };
        t.name = name.to_string();
        t.kind = TableKind::Computational;
        let header = t.header_rows as usize;
        for c in 0..t.columns.len() {
            let col = t.columns[c].id;
            for r in header..t.rows.len() {
                let Some(cell) = t.cells.get_mut(&(t.rows[r], col)) else { continue };
                let CellInput::Text(text) = &cell.input else { continue };
                if text.starts_with('=') {
                    cell.input = CellInput::Formula(text.clone());
                } else if let Some((value, format)) = ledger_numfmt::read_shown(text) {
                    cell.input = CellInput::Number(value);
                    match &t.columns[c].format {
                        None => t.columns[c].format = Some(format),
                        Some(f) if *f != format => cell.format = Some(format),
                        _ => {}
                    }
                }
            }
        }
        self.bound.push(id);
        for p in placed {
            let Some(label) = p.node.value().as_element().and_then(|e| e.attr("data-ledger-name")) else { continue };
            let label = label.trim();
            if !valid_range_name(&self.doc, label) || self.doc.names.contains_key(label) {
                self.report.insert(format!("\"{label}\" cannot name a cell"));
                continue;
            }
            let t = &self.doc.tables[&id];
            let at = Ref { table: Some(id), start: (t.rows[p.row], t.columns[p.col].id), end: None, abs: 0b1111 };
            self.doc.names.insert(label.to_string(), stored_ref(&at));
        }
    }

    /// Formulas are translated once every table they may name is there.
    pub(super) fn formulas(&mut self) {
        for id in self.bound.clone() {
            let Some(t) = self.doc.tables.get(&id) else { continue };
            let changed: Vec<_> = t
                .cells
                .iter()
                .filter_map(|(at, cell)| match &cell.input {
                    CellInput::Formula(f) => Some((*at, from_a1(&self.doc, id, f))),
                    _ => None,
                })
                .collect();
            let Some(t) = self.doc.tables.get_mut(&id) else { continue };
            for (at, formula) in changed {
                if let Some(cell) = t.cells.get_mut(&at) {
                    cell.input = CellInput::Formula(formula);
                }
            }
        }
    }

    pub(super) fn chart(&mut self, mark: ChartMark) -> Option<ChartId> {
        let found = self.doc.table_by_name(&mark.table).filter(|t| t.kind == TableKind::Computational);
        let range = found.and_then(|t| {
            let end = t.rows.len() - usize::from(t.style.total_row);
            let header = t.header_rows as usize;
            (end > header && t.columns.len() > 1).then(|| ChartRange {
                table: t.id,
                top: t.rows[header],
                bottom: t.rows[end - 1],
                left: t.columns[0].id,
                right: t.columns[t.columns.len() - 1].id,
            })
        });
        let Some(range) = range else {
            self.report.insert(format!("No numbers for the chart of \"{}\", so it was left out", mark.table));
            return None;
        };
        let id = self.doc.ids.chart();
        self.doc.charts.insert(id, ChartSpec::new(id, mark.title, mark.kind, range));
        Some(id)
    }

    /// Add `text` to `runs`, with each `{{…}}` replaced by what it names.
    pub(super) fn fill_in(&mut self, text: &str, style: TextStyle, runs: &mut Vec<Run>) {
        let mut plain = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once("{{")
            && let Some((name, tail)) = after.split_once("}}")
        {
            plain.push_str(before);
            rest = tail;
            let name = name.trim();
            if name.eq_ignore_ascii_case("title") {
                plain.push_str(&self.doc.meta.title);
                continue;
            }
            let cell = self.doc.names.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).and_then(|(_, to)| named_cell(to));
            match cell {
                Some((table, row, col)) => {
                    push(runs, std::mem::take(&mut plain), style);
                    runs.push(Run::Field { table, row, col });
                }
                None => {
                    self.report.insert(format!("{{{{{name}}}}} names nothing Ledger knows, so it stays as text"));
                    plain.push_str(&format!("{{{{{name}}}}}"));
                }
            }
        }
        plain.push_str(rest);
        push(runs, plain, style);
    }
}

fn push(runs: &mut Vec<Run>, text: String, style: TextStyle) {
    if text.is_empty() {
        return;
    }
    match runs.last_mut() {
        Some(Run::Text { text: last, style: s }) if *s == style => last.push_str(&text),
        _ => runs.push(Run::Text { text, style }),
    }
}

/// The table, row and column of a single-cell reference `[t3!r12c4]`.
fn named_cell(stored: &str) -> Option<(TableId, ledger_model::RowId, ledger_model::ColId)> {
    let inner = stored.strip_prefix('[')?.strip_suffix(']')?.replace('$', "");
    let (table, cell) = inner.strip_prefix('t')?.split_once('!')?;
    let (row, col) = cell.strip_prefix('r')?.split_once('c')?;
    Some((
        TableId(table.parse().ok()?),
        ledger_model::RowId(row.parse().ok()?),
        ledger_model::ColId(col.parse().ok()?),
    ))
}
