//! Sheet view (P11-S8): one table full-window as a spreadsheet, with frozen
//! header rows and first columns, filters and sorting from the column heads,
//! column widths and zoom. Widths, zoom, freeze and scroll are only the view's;
//! every change to the table is the same command as on the page.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use ledger_calc::show;
use ledger_model::{BlockId, CellInput, ColId, Condition, HAlign, Table, TableId};

use crate::app::LedgerApp;
use crate::doc_view::Op;
use crate::data_view::{self, Tabs};
use crate::grid::{self, GridSel};
use crate::formula_bar;
use crate::session::{Caret, Session};
use crate::table_edit::{cell_name, edit_text};

const ROW_H: f32 = 22.0;
const NUM_W: f32 = 44.0;
const COL_W: f32 = 110.0;
const LINE: Color32 = Color32::from_gray(200);
const HEAD: Color32 = Color32::from_gray(232);

type MakeCondition = fn(String) -> Condition;

pub(crate) struct SheetView {
    table: TableId,
    block: BlockId,
    zoom: f32,
    freeze_cols: usize,
    widths: HashMap<ColId, f32>,
    /// First shown row and column after the frozen ones.
    scroll: (usize, usize),
    /// Wheel travel not yet a whole row or column.
    wheel: Vec2,
    /// The text of the filter boxes in the open column menu.
    typed: [String; 3],
    /// The cursor cell last scrolled to.
    seen: Option<(usize, usize)>,
    /// The data view's tabs (P11-S10); `None` in a plain sheet view.
    tabs: Option<Tabs>,
    /// The table as drawn, and the session revision it was copied at.
    copy: Option<((u64, TableId), Arc<Table>)>,
}

fn letters(c: usize) -> String {
    let name = cell_name(0, c);
    name[..name.len() - 1].to_string()
}

/// The cursor after keys that may have put it on a filtered row.
fn skip_hidden(session: &Session, t: &Table, g: &mut GridSel, from: usize, extending: bool) {
    let hidden = |r: usize| session.calc().is_hidden(t.id, t.rows[r]);
    let (r, c) = g.cursor();
    if !hidden(r) {
        return;
    }
    let down = r >= from;
    let next = |down: bool| {
        if down { (r..t.rows.len()).find(|&r| !hidden(r)) } else { (0..=r).rev().find(|&r| !hidden(r)) }
    };
    let to = next(down).or_else(|| next(!down)).unwrap_or(from);
    g.go(t, to, c, extending);
}

impl SheetView {
    pub(crate) fn table(&self) -> TableId {
        self.table
    }

    fn new(table: TableId, block: BlockId) -> Self {
        Self {
            table,
            block,
            zoom: 1.0,
            freeze_cols: 1,
            widths: HashMap::new(),
            scroll: (0, 0),
            wheel: Vec2::ZERO,
            typed: Default::default(),
            seen: None,
            tabs: None,
            copy: None,
        }
    }

    /// Show another tab. A formula being typed stays, to take a click there.
    fn switch(&mut self, table: TableId, session: &mut Session, grid: &mut Option<GridSel>) {
        if table == self.table {
            return;
        }
        if let Some(g) = grid.as_mut()
            && let Some(e) = g.editing.as_mut()
        {
            if e.text.starts_with('=') {
                e.in_bar = true;
            } else {
                let mut ops = vec![];
                g.commit(&mut ops);
                for op in ops {
                    if let Op::Grid(op) = op {
                        grid::run(session, op);
                    }
                }
            }
        }
        self.table = table;
        self.block = BlockId(0);
        self.scroll = (0, 0);
        self.seen = None;
        self.widths.clear();
    }
}

impl LedgerApp {
    /// View > Data view (Ctrl+Tab): every table as a sheet tab, and back.
    pub(crate) fn toggle_data_view(&mut self) {
        if self.sheet.as_ref().is_some_and(|s| s.tabs.is_some()) {
            self.sheet = None;
            return;
        }
        let table = self
            .editor
            .grid
            .as_ref()
            .map(|g| g.table)
            .or_else(|| self.session.tabs().first().copied())
            .unwrap_or(TableId(0));
        let place_after = self.editor.current.map(|c| c.block());
        self.open_data_view(table, place_after);
    }

    pub(crate) fn open_data_view(&mut self, table: TableId, place_after: Option<BlockId>) {
        let block = self.session.block_of_table(table).unwrap_or(BlockId(0));
        let mut view = SheetView::new(table, block);
        let mut tabs = Tabs::default();
        tabs.place_after = place_after;
        view.tabs = Some(tabs);
        if self.editor.grid.as_ref().is_some_and(|g| g.table != table) {
            self.editor.grid = None;
        }
        self.sheet = Some(view);
    }

    /// Table Design > Sheet view, for the selected table.
    pub(crate) fn open_sheet(&mut self) {
        let found = match (&self.editor.grid, self.editor.current) {
            (Some(g), _) => Some((g.table, g.block)),
            (None, Some(current)) => self.session.table_of_block(current.block()).map(|t| (t, current.block())),
            _ => None,
        };
        let Some((table, block)) = found else { return };
        let Some(t) = self.session.doc.tables.get(&table) else { return };
        if self.editor.grid.is_none() {
            self.editor.grid = GridSel::new(block, t, 0, 0);
        }
        if let Some(g) = self.editor.grid.as_mut() {
            g.on_page = false;
        }
        self.editor.current = Some(Caret::Block(block));
        self.sheet = Some(SheetView::new(table, block));
    }

    /// Draw the sheet view in place of the document. Gives it up when the table is gone.
    pub(crate) fn sheet_panel(&mut self, ui: &mut Ui) {
        let Some(mut view) = self.sheet.take() else { return };
        egui::CentralPanel::default().show(ui, |ui| {
            if view.show(ui, &mut self.session, &mut self.editor.grid) {
                let request = view.tabs.as_mut().and_then(|t| t.request.take());
                self.sheet = Some(view);
                if let Some(r) = request {
                    self.data_request(r);
                }
            } else {
                self.editor.focus = self.editor.current.filter(|c| self.session.doc.block_index(c.block()).is_some());
            }
        });
    }
}

impl LedgerApp {
    fn data_request(&mut self, request: data_view::Request) {
        match request {
            data_view::Request::Link => self.dialog = self.link_file_draft(),
            data_view::Request::Refresh => self.refresh_linked(),
            data_view::Request::NewFromFile => {
                let Some(path) = self.picker.pick_data() else { return };
                match self.session.new_table_from_file(&path) {
                    Ok(id) => {
                        if let Some(view) = self.sheet.as_mut() {
                            view.switch(id, &mut self.session, &mut self.editor.grid);
                        }
                    }
                    Err(e) => self.session.notice = Some(crate::session::Notice::Error(e)),
                }
            }
        }
    }
}

impl SheetView {
    fn show(&mut self, ui: &mut Ui, session: &mut Session, grid: &mut Option<GridSel>) -> bool {
        if let Some(mut tabs) = self.tabs.take() {
            let mut go = None;
            egui::Panel::bottom("data-tabs").show(ui, |ui| go = data_view::tabs(ui, session, self, &mut tabs));
            self.tabs = Some(tabs);
            if let Some(table) = go {
                self.switch(table, session, grid);
            }
            // The shown table was deleted, or there was none yet.
            if !session.doc.tables.contains_key(&self.table) {
                match session.tabs().first().copied() {
                    Some(first) => self.switch(first, session, grid),
                    None => {
                        ui.label("No tables yet. Use \"+ New table\" below.");
                        return !ui.button("Close data view").clicked();
                    }
                }
            }
        }
        // Copied only when the document changes: a big table takes longer to copy than to draw.
        let at = (session.revision(), self.table);
        let t = match &self.copy {
            Some((seen, t)) if *seen == at => t.clone(),
            _ => {
                let Some(t) = session.doc.tables.get(&self.table) else { return false };
                let t = Arc::new(t.clone());
                self.copy = Some((at, t.clone()));
                t
            }
        };
        let t: &Table = &t;
        let mut open = true;
        let filter = session.doc.filters.get(&self.table).cloned();
        ui.horizontal(|ui| {
            let kind = if self.tabs.is_some() { "Data view" } else { "Sheet view" };
            ui.strong(format!("{kind}: {}", t.name));
            ui.add(egui::Slider::new(&mut self.zoom, 0.5..=2.0).text("Zoom"));
            ui.add(egui::DragValue::new(&mut self.freeze_cols).range(0..=t.columns.len()).prefix("Frozen columns: "));
            if let Some(f) = &filter {
                let mut all = f.print_all;
                if ui.checkbox(&mut all, "Print all rows").changed() {
                    session.set_print_all(self.table, all);
                }
                if ui.button("Clear filters").clicked() {
                    session.clear_filter(self.table);
                }
            }
            let close = if self.tabs.is_some() { "Close data view" } else { "Close sheet view" };
            // References to tables that are not on the page: one click to go there.
            let formula = grid.as_ref().filter(|g| g.table == self.table).and_then(|g| {
                let (r, c) = g.cursor();
                match &t.cell_at(r, c)?.input {
                    CellInput::Formula(f) => Some(f.clone()),
                    _ => None,
                }
            });
            let mut jump = None;
            if let Some(f) = formula {
                for other in session.data_tables_used(self.table, &f) {
                    let name = session.doc.tables[&other].name.clone();
                    if ui.button(format!("Go to {name}")).clicked() {
                        jump = Some(other);
                    }
                }
            }
            if let Some(other) = jump
                && self.tabs.is_some()
            {
                self.switch(other, session, grid);
            }
            if ui.button(close).clicked() {
                open = false;
            }
        });

        let foreign = grid.as_ref().is_some_and(|g| g.table != self.table && g.editing.is_some());
        if !foreign && grid.as_ref().is_none_or(|g| g.table != self.table) {
            *grid = GridSel::new(self.block, t, 0, 0);
        }
        if !foreign
            && let Some(g) = grid.as_mut()
            && !g.resolve(t)
        {
            *grid = GridSel::new(self.block, t, 0, 0);
        }

        // Keys, before anything is drawn.
        let mut ops = vec![];
        let typing_elsewhere = ui.ctx().memory(|m| m.focused()).is_some();
        if let Some(g) = grid.as_mut()
            && g.table == self.table
            && g.editing.is_none()
            && !typing_elsewhere
            && !egui::Popup::is_any_open(ui.ctx())
        {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                open = false;
            } else {
                let before = g.clone();
                let shift = ui.input(|i| i.modifiers.shift);
                if !grid::grid_keys(ui, session, g, t, &|r, c| (r, c), session.is_read_only(), &mut ops) {
                    // Past the table's edge there is nowhere to go here.
                    *g = before.clone();
                    ops.retain(|op| !matches!(op, Op::Go(_)));
                }
                skip_hidden(session, t, g, before.cursor().0, shift);
            }
        }

        self.cells(ui, session, grid, t, &mut ops);
        for op in ops {
            if let Op::Grid(op) = op {
                grid::run(session, op);
            }
        }
        open
    }

    fn cells(&mut self, ui: &mut Ui, session: &mut Session, grid: &mut Option<GridSel>, t: &Table, ops: &mut Vec<Op>) {
        let area = ui.available_rect_before_wrap();
        let _ = ui.allocate_rect(area, Sense::hover());
        let z = self.zoom;
        let row_h = ROW_H * z;
        let num_w = NUM_W * z;
        let width = |c: usize| self.widths.get(&t.columns[c].id).copied().unwrap_or(COL_W) * z;

        let shown: Vec<usize> = (0..t.rows.len()).filter(|&r| !session.calc().is_hidden(t.id, t.rows[r])).collect();
        let frozen_rows = shown.iter().take_while(|&&r| r < t.header_rows as usize).count();
        let frozen_cols = self.freeze_cols.min(t.columns.len());
        let body_fit = ((area.height() / row_h) as usize).saturating_sub(frozen_rows + 1).max(1);

        // The wheel moves by whole rows and columns.
        if ui.rect_contains_pointer(area) {
            self.wheel += ui.input(|i| i.smooth_scroll_delta());
        }
        let steps = |travel: &mut f32, unit: f32| {
            let n = (*travel / unit).trunc();
            *travel -= n * unit;
            n as isize
        };
        let down = -steps(&mut self.wheel.y, row_h);
        let right = -steps(&mut self.wheel.x, COL_W * z);
        let max_row = (shown.len() - frozen_rows).saturating_sub(body_fit);
        let max_col = (t.columns.len() - frozen_cols).saturating_sub(1);
        self.scroll.0 = self.scroll.0.saturating_add_signed(down).min(max_row);
        self.scroll.1 = self.scroll.1.saturating_add_signed(right).min(max_col);

        // Keep a cursor that moved in sight.
        let cursor = grid.as_ref().filter(|g| g.table == t.id).map(GridSel::cursor);
        if let Some((r, c)) = cursor.filter(|c| Some(*c) != self.seen) {
            if let Some(i) = shown.iter().position(|&x| x == r).and_then(|i| i.checked_sub(frozen_rows)) {
                self.scroll.0 = self.scroll.0.clamp((i + 1).saturating_sub(body_fit), i);
            }
            if let Some(i) = c.checked_sub(frozen_cols) {
                let room = area.width() - num_w - (0..frozen_cols).map(width).sum::<f32>();
                let mut first = self.scroll.1.min(i);
                while first < i && (frozen_cols + first..=c).map(width).sum::<f32>() > room {
                    first += 1;
                }
                self.scroll.1 = first;
            }
        }
        self.seen = cursor;

        let rows: Vec<usize> = shown[..frozen_rows]
            .iter()
            .chain(shown[frozen_rows..].iter().skip(self.scroll.0).take(body_fit + 1))
            .copied()
            .collect();
        let mut cols = vec![];
        let mut x = area.left() + num_w;
        for c in (0..frozen_cols).chain(frozen_cols + self.scroll.1..t.columns.len()) {
            if x >= area.right() {
                break;
            }
            cols.push((c, x, width(c)));
            x += width(c);
        }

        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, Color32::WHITE);
        let font = FontId::proportional(13.0 * z);
        let read_only = session.is_read_only();

        // Column heads: letter, menu and the border that sets the width.
        for &(c, x, w) in &cols {
            let head = Rect::from_min_size(Pos2::new(x, area.top()), Vec2::new(w, row_h));
            painter.rect_filled(head, 0.0, HEAD);
            painter.rect_stroke(head, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Middle);
            let filtered = session.doc.filters.get(&self.table).is_some_and(|f| f.columns.iter().any(|x| x.0 == t.columns[c].id));
            let title = format!("{}{}", letters(c), if filtered { " (filtered)" } else { "" });
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(head.shrink2(Vec2::new(4.0, 0.0))));
            let resp = inner.menu_button(title, |ui| self.column_menu(ui, session, t, c)).response;
            let label = format!("Column {} menu", letters(c));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
            let edge = Rect::from_center_size(head.right_center(), Vec2::new(6.0, row_h));
            let drag = ui.interact(edge, egui::Id::unique(("sheet-width", c)), Sense::drag());
            if drag.hovered() || drag.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            }
            if drag.dragged() {
                self.widths.insert(t.columns[c].id, ((w + drag.drag_delta().x) / z).max(30.0));
            }
        }

        let shift = ui.input(|i| i.modifiers.shift);
        let mut editor_rect = None;
        for (i, &r) in rows.iter().enumerate() {
            let y = area.top() + row_h * (i as f32 + 1.0);
            let num = Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(num_w, row_h));
            painter.rect_filled(num, 0.0, HEAD);
            painter.rect_stroke(num, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Middle);
            painter.text(num.center(), Align2::CENTER_CENTER, (r + 1).to_string(), font.clone(), Color32::BLACK);
            let row = t.rows[r];
            for &(c, x, w) in &cols {
                let col = t.columns[c].id;
                let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, row_h));
                let fill = session.calc().look(t.id, row, col).fill.or(t.cell(row, col).and_then(|c| c.fill));
                if let Some(f) = fill {
                    painter.rect_filled(rect, 0.0, Color32::from_rgb(f.0, f.1, f.2));
                } else if r < t.header_rows as usize {
                    painter.rect_filled(rect, 0.0, Color32::from_gray(244));
                }
                if grid.as_ref().filter(|g| g.table == t.id).is_some_and(|g| {
                    let (rr, cr) = g.bounds();
                    rr.contains(&r) && cr.contains(&c) && (rr.start() != rr.end() || cr.start() != cr.end())
                }) {
                    painter.rect_filled(rect, 0.0, crate::grid::RANGE_BG);
                }
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Middle);
                let input = show::input_of(t, row, col);
                if t.cell(row, col).is_some() || session.calc().value(t.id, row, col).is_some() {
                    let (text, align, ink) = crate::table_layout::cell_look(t, session, r, c, input, false);
                    let pad = 4.0 * z;
                    let (pos, anchor) = match align {
                        HAlign::Left => (rect.left_center() + Vec2::new(pad, 0.0), Align2::LEFT_CENTER),
                        HAlign::Center => (rect.center(), Align2::CENTER_CENTER),
                        HAlign::Right => (rect.right_center() - Vec2::new(pad, 0.0), Align2::RIGHT_CENTER),
                    };
                    painter.with_clip_rect(rect.shrink(1.0)).text(pos, anchor, text, font.clone(), ink);
                }
                let resp = ui.interact(rect, egui::Id::unique(("sheet-cell", r, c)), Sense::click_and_drag());
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Cell, true, format!("Sheet cell {}", cell_name(r, c)))
                });
                let dragged_here = ui.input(|i| i.pointer.primary_down() && i.pointer.is_decidedly_dragging())
                    && ui.rect_contains_pointer(rect);
                if let Some(g) = grid.as_mut() {
                    let here = g.editing.is_none() && dragged_here && g.cursor() != (r, c);
                    let clicked = resp.clicked() || resp.double_clicked() || resp.drag_started();
                    // A formula being typed, here or on another tab, takes the click as a reference.
                    if clicked
                        && g.editing.as_ref().is_some_and(|e| g.table != t.id || (e.row, e.col) != (row, col))
                        && formula_bar::point(ui.ctx(), session, g, t, (r, c), shift)
                    {
                        continue;
                    }
                    if g.table != t.id {
                        // Another tab's edit goes on in the formula bar.
                    } else if clicked {
                        if g.editing.as_ref().is_some_and(|e| (e.row, e.col) != (row, col)) {
                            g.commit(ops);
                        }
                        if g.editing.is_none() {
                            g.go(t, r, c, shift);
                            ui.ctx().memory_mut(|m| m.stop_text_input());
                        }
                        if resp.double_clicked() && !read_only && g.editing.is_none() {
                            let text = match input {
                                CellInput::Blank => String::new(),
                                input => edit_text(&session.doc, t.id, input),
                            };
                            g.start_edit(text);
                        }
                    } else if here {
                        g.go(t, r, c, true);
                    }
                    if g.table == t.id && g.cursor() == (r, c) {
                        painter.rect_stroke(rect, 0.0, Stroke::new(2.0, crate::doc_view::SELECTED), egui::StrokeKind::Inside);
                        editor_rect = Some(rect);
                    }
                }
            }
        }
        if let (Some(g), Some(rect)) = (grid.as_mut(), editor_rect)
            && g.editing.is_some()
        {
            let wid = egui::Id::unique("sheet-grid");
            crate::cell_editor::show(ui, g, t, wid, &rect, 13.0 * z, 4.0 * z, ops);
        }
    }

    /// Sort and filter from a column's head.
    fn column_menu(&mut self, ui: &mut Ui, session: &mut Session, t: &Table, c: usize) {
        let col = t.columns[c].id;
        if session.is_read_only() {
            ui.weak("This document is read-only.");
            return;
        }
        if ui.button("Sort A to Z").clicked() {
            session.sort_rows(self.table, col, true);
            ui.close();
        }
        if ui.button("Sort Z to A").clicked() {
            session.sort_rows(self.table, col, false);
            ui.close();
        }
        ui.separator();
        let current = session
            .doc
            .filters
            .get(&self.table)
            .and_then(|f| f.columns.iter().find(|x| x.0 == col))
            .map(|x| x.1.clone());
        let conditions: [(&str, MakeCondition); 3] =
            [("Contains", Condition::Contains), ("Above", Condition::Above), ("Below", Condition::Below)];
        for (i, (name, make)) in conditions.into_iter().enumerate() {
            ui.horizontal(|ui| {
                let label = ui.label(name);
                ui.add(egui::TextEdit::singleline(&mut self.typed[i]).desired_width(90.0)).labelled_by(label.id);
                if ui.add_enabled(!self.typed[i].is_empty(), egui::Button::new(format!("Filter {}", name.to_lowercase()))).clicked()
                {
                    session.set_column_filter(self.table, col, Some(make(std::mem::take(&mut self.typed[i]))));
                    ui.close();
                }
            });
        }
        ui.separator();
        let values = session.column_values(self.table, col);
        let chosen = match &current {
            Some(Condition::OneOf(v)) => Some(v.clone()),
            _ => None,
        };
        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
            for value in &values {
                let mut on = chosen.as_ref().is_none_or(|v| v.contains(value));
                let title = if value.is_empty() { "(blank)" } else { value };
                if ui.checkbox(&mut on, title).changed() {
                    let keep: Vec<String> = values
                        .iter()
                        .filter(|v| if *v == value { on } else { chosen.as_ref().is_none_or(|c| c.contains(v)) })
                        .cloned()
                        .collect();
                    let all = keep.len() == values.len();
                    session.set_column_filter(self.table, col, (!all).then_some(Condition::OneOf(keep)));
                }
            }
        });
        if current.is_some() && ui.button("Show all values").clicked() {
            session.set_column_filter(self.table, col, None);
            ui.close();
        }
    }
}
