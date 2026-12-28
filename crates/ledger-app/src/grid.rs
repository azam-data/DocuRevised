//! The grid editor: a table block drawn as cells that can be selected with the
//! mouse and keyboard and typed into. `doc_view` calls [`table_block`] for each
//! table; edits go back as ops and through `Session`, so every one can be undone.
//!
//! Keys with a cell selected: arrows move (Shift extends the selection), Tab and
//! Shift+Tab move along the row, Enter or F2 edits the cell, typing replaces it,
//! Delete clears the selection, Escape selects the whole table. With the whole
//! table selected the block keys apply (Delete removes it) and F2 goes back to
//! the cells. Dragging across cells selects them. While editing, see
//! `cell_editor` for the keys. Dragging a border between two columns resizes
//! them (see `col_width`); where cells go and how they look is `table_layout`.

use eframe::egui::{
    self, Color32, CursorIcon, Event, EventFilter, Key, Modifiers, Sense, Stroke, Ui,
};
use ledger_model::{BlockId, ColId, HAlign, RowId, Table, TableId};

use crate::col_width::to_weights;
use crate::formula_bar;
use crate::doc_view::{EditorState, Op, SELECTED, block_id, block_keys};
use crate::number_format::effective_format;
use crate::session::{Caret, CellClip, Session};
use crate::table_edit::{cell_name, edit_text};
use crate::table_layout::Layout;
pub(crate) const RANGE_BG: Color32 = Color32::from_rgba_premultiplied(40, 110, 220, 40);

/// A cell by id, with the display position it had when last seen, so that the
/// selection lands nearby when its row or column is deleted.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pos {
    row: RowId,
    col: ColId,
    r: usize,
    c: usize,
}

/// The text being typed into a cell, not yet stored.
#[derive(Debug, Clone, PartialEq)]
pub struct CellEdit {
    pub text: String,
    pub(crate) row: RowId,
    pub(crate) col: ColId,
    /// Whether the text box has been given the keyboard focus.
    pub(crate) focused: bool,
    /// Typing happens in the formula bar instead of the cell.
    pub(crate) in_bar: bool,
    /// The reference the last click put in, so the next click replaces or extends it.
    pub(crate) pointed: Option<Pointed>,
    /// Started by typing over the cell: Left and Right store it and move.
    pub(crate) typed: bool,
}

/// A reference put into a formula by clicking a cell.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pointed {
    /// The chars of the formula text it covers.
    pub span: std::ops::Range<usize>,
    pub table: TableId,
    /// The first cell clicked (display position), where Shift+click ranges start.
    pub from: (usize, usize),
}

/// The selected cells of one table: from `anchor` to `cursor`, inclusive.
#[derive(Debug, Clone, PartialEq)]
pub struct GridSel {
    pub table: TableId,
    pub block: BlockId,
    anchor: Pos,
    cursor: Pos,
    pub editing: Option<CellEdit>,
    /// The page view holds these cells (P8-S6): it takes the keys and shows
    /// the cell editor; the block column only shows the selection.
    pub on_page: bool,
}

impl GridSel {
    pub(crate) fn new(block: BlockId, t: &Table, r: usize, c: usize) -> Option<Self> {
        let pos = Pos { row: *t.rows.get(r)?, col: t.columns.get(c)?.id, r, c };
        Some(Self { table: t.id, block, anchor: pos, cursor: pos, editing: None, on_page: false })
    }

    /// The cursor cell's display position (row, column).
    /// The cursor cell by id: (table, row, column).
    pub fn cursor_cell(&self) -> (ledger_model::TableId, ledger_model::RowId, ledger_model::ColId) {
        (self.table, self.cursor.row, self.cursor.col)
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.cursor.r, self.cursor.c)
    }

    /// Bring positions up to date after rows or columns moved or went away.
    /// Returns false if the table has no cells left to select.
    pub(crate) fn resolve(&mut self, t: &Table) -> bool {
        if t.rows.is_empty() || t.columns.is_empty() {
            return false;
        }
        for p in [&mut self.anchor, &mut self.cursor] {
            match t.row_index(p.row) {
                Some(r) => p.r = r,
                None => {
                    p.r = p.r.min(t.rows.len() - 1);
                    p.row = t.rows[p.r];
                }
            }
            match t.col_index(p.col) {
                Some(c) => p.c = c,
                None => {
                    p.c = p.c.min(t.columns.len() - 1);
                    p.col = t.columns[p.c].id;
                }
            }
        }
        if self.editing.as_ref().is_some_and(|e| t.row_index(e.row).is_none() || t.col_index(e.col).is_none()) {
            self.editing = None;
        }
        true
    }

    /// Display ranges of the selected rows and columns.
    pub(crate) fn bounds(&self) -> (std::ops::RangeInclusive<usize>, std::ops::RangeInclusive<usize>) {
        let (a, b) = (self.anchor, self.cursor);
        (a.r.min(b.r)..=a.r.max(b.r), a.c.min(b.c)..=a.c.max(b.c))
    }

    /// Ids of the selected rows and columns, in display order.
    pub fn selected(&self, t: &Table) -> (Vec<RowId>, Vec<ColId>) {
        let (rows, cols) = self.bounds();
        (
            rows.filter_map(|r| t.rows.get(r).copied()).collect(),
            cols.filter_map(|c| t.columns.get(c).map(|c| c.id)).collect(),
        )
    }

    /// Put the cursor on (r, c), clamped to the table. `extend` keeps the anchor.
    pub(crate) fn go(&mut self, t: &Table, r: usize, c: usize, extend: bool) {
        let r = r.min(t.rows.len().saturating_sub(1));
        let c = c.min(t.columns.len().saturating_sub(1));
        if let (Some(&row), Some(col)) = (t.rows.get(r), t.columns.get(c)) {
            self.cursor = Pos { row, col: col.id, r, c };
            if !extend {
                self.anchor = self.cursor;
            }
        }
    }

    pub(crate) fn start_edit(&mut self, text: String) {
        let (row, col) = (self.cursor.row, self.cursor.col);
        self.editing = Some(CellEdit { text, row, col, focused: false, in_bar: false, pointed: None, typed: false });
    }

    /// Stop editing, and send the typed text to be stored.
    pub(crate) fn commit(&mut self, ops: &mut Vec<Op>) {
        if let Some(e) = self.editing.take() {
            ops.push(Op::Grid(GridOp::SetCell(self.table, e.row, e.col, e.text)));
        }
    }
}

/// Grid edits found while drawing, carried out after the frame's blocks are drawn.
pub enum GridOp {
    SetCell(TableId, RowId, ColId, String),
    Clear(TableId, Vec<RowId>, Vec<ColId>),
    Weights(TableId, Vec<Option<u32>>),
    /// Pasted text, with the display position of its top-left cell.
    Paste(TableId, usize, usize, String),
    /// Paste cells copied from a table, formulas and all.
    PasteCells(TableId, usize, usize, CellClip),
    Fill(TableId, Vec<RowId>, Vec<ColId>, bool),
}

pub fn run(session: &mut Session, op: GridOp) {
    match op {
        GridOp::SetCell(t, r, c, text) => session.set_cell_text(t, r, c, &text),
        GridOp::Clear(t, rows, cols) => session.clear_cells(t, &rows, &cols),
        GridOp::Weights(t, w) => session.set_column_weights(t, &w),
        GridOp::Paste(t, r, c, text) => session.paste_tsv(t, r, c, &text),
        GridOp::PasteCells(t, r, c, clip) => session.paste_cells(t, r, c, &clip),
        GridOp::Fill(t, rows, cols, down) => session.fill(t, &rows, &cols, down),
    };
}

/// Commands from the Table menu, on the selected cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAction {
    InsertRowAbove,
    InsertRowBelow,
    InsertColumnLeft,
    InsertColumnRight,
    DeleteRows,
    DeleteColumns,
    MoveRowsUp,
    MoveRowsDown,
    MoveColumnsLeft,
    MoveColumnsRight,
    MergeCells,
    UnmergeCells,
    /// Alignment of the selected columns; `None` = automatic.
    Align(Option<HAlign>),
    FitWidths,
    /// Fill the selection from its top row or left column (Ctrl+D, Ctrl+R).
    FillDown,
    FillRight,
    /// Sort the table's rows by the cursor's column.
    SortAscending,
    SortDescending,
}

/// Carry out a Table menu command on the selected cells.
pub fn table_action(session: &mut Session, ed: &mut EditorState, action: TableAction) {
    let Some(g) = ed.grid.as_mut() else {
        return;
    };
    if let Some(e) = g.editing.take() {
        session.set_cell_text(g.table, e.row, e.col, &e.text);
    }
    let Some(t) = session.doc.tables.get(&g.table) else {
        return;
    };
    let (rows, cols) = visible(session, t, g);
    let (rr, cr) = g.bounds();
    let (top, bottom, left, right) = (*rr.start(), *rr.end(), *cr.start(), *cr.end());
    let id = g.table;
    use TableAction::*;
    let target = match action {
        InsertRowAbove => session.insert_row(id, top).map(|_| (top, g.cursor.c)),
        InsertRowBelow => session.insert_row(id, bottom + 1).map(|_| (bottom + 1, g.cursor.c)),
        InsertColumnLeft => session.insert_column(id, left).map(|_| (g.cursor.r, left)),
        InsertColumnRight => session.insert_column(id, right + 1).map(|_| (g.cursor.r, right + 1)),
        DeleteRows => session.delete_rows(id, &rows).then_some((top, g.cursor.c)),
        DeleteColumns => session.delete_columns(id, &cols).then_some((g.cursor.r, left)),
        MoveRowsUp | MoveRowsDown | MoveColumnsLeft | MoveColumnsRight => {
            let moved = match action {
                MoveRowsUp | MoveRowsDown => session.move_rows(id, top, bottom, action == MoveRowsUp),
                _ => session.move_columns(id, left, right, action == MoveColumnsLeft),
            };
            // The selection names rows and columns by id, so it follows them.
            if let (true, Some(t)) = (moved, session.doc.tables.get(&id)) {
                g.resolve(t);
            }
            None
        }
        MergeCells => session.merge_cells(id, &rows, &cols).then_some((top, left)),
        UnmergeCells => session.unmerge_cells(id, &rows, &cols).then_some((g.cursor.r, g.cursor.c)),
        Align(a) => session.set_column_align(id, &cols, a).then_some((g.cursor.r, g.cursor.c)),
        FitWidths => session.fit_columns(id).then_some((g.cursor.r, g.cursor.c)),
        FillDown | FillRight => {
            session.fill(id, &rows, &cols, action == FillDown);
            None
        }
        SortAscending | SortDescending => {
            let col = g.cursor.col;
            if session.sort_rows(id, col, action == SortAscending)
                && let Some(t) = session.doc.tables.get(&id)
            {
                // The cursor stays at its position; the rows moved under it.
                g.go(t, g.cursor.r, g.cursor.c, false);
            }
            None
        }
    };
    if let (Some((r, c)), Some(t)) = (target, session.doc.tables.get(&id)) {
        g.go(t, r, c, false);
    }
    ed.focus = Some(Caret::Block(g.block));
}

/// A number format dialog for the selected cells: the cursor cell's format to start from.
pub(crate) fn format_draft(session: &Session, ed: &EditorState) -> Option<crate::format_dialog::FormatDraft> {
    let g = ed.grid.as_ref()?;
    if session.is_read_only() {
        return None;
    }
    let t = session.doc.tables.get(&g.table)?;
    let (rows, cols) = g.selected(t);
    let code = effective_format(t, g.cursor.row, g.cursor.col).unwrap_or_default();
    Some(crate::format_dialog::FormatDraft {
        table: g.table,
        rows,
        cols,
        scope: crate::number_format::FormatScope::Columns,
        code,
    })
}

/// The egui id of the cell editor (only one cell is edited at a time).
pub fn editor_id() -> egui::Id {
    egui::Id::unique("ledger-cell-editor")
}

fn cell_id(t: TableId, row: RowId, col: ColId) -> egui::Id {
    egui::Id::unique(("ledger-cell", t.0, row.0, col.0))
}

/// A table block: the grid, its selection, and the cell editor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn table_block(
    ui: &mut Ui,
    session: &Session,
    ed: &mut EditorState,
    block: BlockId,
    t: &Table,
    (size, min_size): (f32, f32),
    width: f32,
    ops: &mut Vec<Op>,
) {
    let wid = block_id(block);
    let read_only = session.is_read_only();
    let drag_id = wid.with("resize");
    let resize: Option<(usize, f32)> = ui.data(|d| d.get_temp(drag_id));
    let mut lay = Layout::measure(ui, t, session, size, min_size, width, resize);
    let (rect, _) = ui.allocate_exact_size(lay.size(), Sense::hover());
    lay.place(rect.min);
    let response = ui.interact(lay.grid(), wid, Sense::click());
    formula_bar::note_grid(ui.ctx(), lay.grid());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Table block"));
    let (size, pad) = (lay.size, lay.pad);
    let cell_rect = |r: usize, c: usize| lay.shown_rect(r, c);

    // The caret arrives at this table: select a cell, unless one already is.
    if ed.focus == Some(Caret::Block(block)) {
        ui.memory_mut(|m| m.request_focus(wid));
        ed.focus = None;
        ed.current = Some(Caret::Block(block));
        if ed.grid.as_ref().is_none_or(|g| g.block != block) {
            ed.grid = GridSel::new(block, t, 0, 0);
        }
    }
    let current = ed.current == Some(Caret::Block(block));
    if let Some(g) = ed.grid.as_mut().filter(|g| g.block == block)
        && (!current || !g.resolve(t))
    {
        g.commit(ops);
        ed.grid = None;
    }

    // Keys, before anything is drawn, so the editor does not see the ones used here.
    let focused = ui.memory(|m| m.has_focus(wid));
    let mut sel = ed.grid.take_if(|g| g.block == block);
    match sel.as_mut() {
        Some(g) if focused && g.editing.is_none() && !g.on_page => {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    wid,
                    EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true },
                )
            });
            if !grid_keys(ui, session, g, t, &|r, c| lay.anchor(r, c), read_only, ops) {
                sel = None;
            }
        }
        None if current && focused => {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2)) {
                sel = GridSel::new(block, t, 0, 0);
            } else {
                block_keys(ui, session, block, ops);
            }
        }
        _ => {}
    }

    // The cells.
    let painter = ui.painter_at(rect.expand(4.0));
    let editing = sel.as_ref().and_then(|g| g.editing.as_ref()).map(|e| (e.row, e.col));
    lay.paint(&painter, t, session, editing);

    // Mouse: click selects a cell, Shift+click or a drag extends, double-click edits.
    let shift = ui.input(|i| i.modifiers.shift);
    let typing_any = sel.as_ref().or(ed.grid.as_ref()).is_some_and(|g| g.editing.is_some());
    let mut dragging = false;
    let in_view = lay.rows_in(ui.clip_rect());
    for (r, &row) in t.rows.iter().enumerate().take(in_view.end).skip(in_view.start) {
        for (c, col) in t.columns.iter().enumerate() {
            if lay.anchor(r, c) != (r, c) {
                continue;
            }
            let mut resp = ui.interact(cell_rect(r, c), cell_id(t.id, row, col.id), Sense::click_and_drag());
            dragging |= resp.dragged() && !typing_any;
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Cell, true, format!("Cell {}", cell_name(r, c))));
            if let Some(note) = session.cell_note(t.id, row, col.id) {
                resp = resp.on_hover_text(note);
            }
            let drag_start = resp.drag_started() && !typing_any && !shift;
            if !(resp.clicked() || resp.double_clicked() || drag_start) {
                continue;
            }
            if editing == Some((row, col.id)) {
                continue;
            }
            // A formula being typed, here or in another table, takes the click as a reference.
            let typing = match sel.as_mut() {
                Some(g) if g.editing.is_some() => Some(g),
                _ => ed.grid.as_mut().filter(|g| g.editing.is_some()),
            };
            if let Some(g) = typing
                && formula_bar::point(ui.ctx(), session, g, t, (r, c), shift)
            {
                continue;
            }
            if sel.is_none()
                && let Some(other) = ed.grid.as_mut()
            {
                other.commit(ops);
            }
            match sel.as_mut() {
                Some(g) if shift => {
                    g.commit(ops);
                    g.go(t, r, c, true);
                }
                Some(g) => {
                    g.commit(ops);
                    g.go(t, r, c, false);
                }
                None => sel = GridSel::new(block, t, r, c),
            }
            if resp.double_clicked() && !read_only && let Some(g) = sel.as_mut() {
                let text = t.cell(row, col.id).map(|c| edit_text(&session.doc, t.id, &c.input)).unwrap_or_default();
                g.start_edit(text);
            }
            if let Some(g) = sel.as_mut() {
                g.on_page = false;
            }
            ui.memory_mut(|m| m.request_focus(wid));
            ed.current = Some(Caret::Block(block));
            ops.push(Op::Go(Caret::Block(block)));
        }
    }

    if dragging
        && let Some(g) = sel.as_mut()
        && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        && let Some((r, c)) = cell_at(&lay, t, p)
        && g.cursor() != (r, c)
    {
        g.go(t, r, c, true);
    }

    // Column borders: drag to resize (after the cells, so a border is above them). The preview is kept while dragging and
    // stored as weights (one undo step) when the drag ends.
    if !read_only {
        for c in 0..t.columns.len().saturating_sub(1) {
            let id = wid.with(("border", c));
            let resp = ui.interact(lay.border_strip(c), id, Sense::drag());
            let name = cell_name(0, c);
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Resize column {}", &name[..name.len() - 1]))
            });
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
            }
            if resp.dragged() {
                let dx = resize.filter(|r| r.0 == c).map_or(0.0, |r| r.1) + resp.drag_delta().x;
                ui.data_mut(|d| d.insert_temp(drag_id, (c, dx)));
            }
            if resp.drag_stopped() {
                ui.data_mut(|d| d.remove::<(usize, f32)>(drag_id));
                let weights = to_weights(&lay.widths()).into_iter().map(Some).collect();
                ops.push(Op::Grid(GridOp::Weights(t.id, weights)));
            }
        }
    }

    // Selection.
    if ed.current == Some(Caret::Block(block)) {
        match &sel {
            Some(g) => {
                let (rows, cols) = g.bounds();
                let range = cell_rect(*rows.start(), *cols.start()).union(cell_rect(*rows.end(), *cols.end()));
                if rows.start() != rows.end() || cols.start() != cols.end() {
                    painter.rect_filled(range, 0.0, RANGE_BG);
                }
                let cur = cell_rect(g.cursor.r, g.cursor.c);
                painter.rect_stroke(cur, 0.0, Stroke::new(2.0, SELECTED), egui::StrokeKind::Inside);
            }
            None => {
                painter.rect_stroke(rect.expand(3.0), 2.0, Stroke::new(2.0, SELECTED), egui::StrokeKind::Outside);
            }
        }
    }

    // The cell editor.
    if let Some(g) = sel.as_mut()
        && g.editing.is_some()
        && !g.on_page
    {
        crate::cell_editor::show(ui, g, t, wid, &cell_rect(g.cursor.r, g.cursor.c), size, pad, ops);
    }
    if sel.is_some() {
        ed.grid = sel;
    }
}

/// The selected rows and columns, without the rows a filter hides.
fn visible(session: &Session, t: &Table, g: &GridSel) -> (Vec<RowId>, Vec<ColId>) {
    let (mut rows, cols) = g.selected(t);
    rows.retain(|&r| !session.calc().is_hidden(t.id, r));
    (rows, cols)
}

/// Keys with a cell selected and no cell being edited. Returns false when the
/// selection is given up (Escape, or the caret leaves the table). `anchor`
/// gives the top-left cell of the merge a cell is in (the page view uses it too).
pub(crate) fn grid_keys(
    ui: &mut Ui,
    session: &Session,
    g: &mut GridSel,
    t: &Table,
    anchor: &dyn Fn(usize, usize) -> (usize, usize),
    read_only: bool,
    ops: &mut Vec<Op>,
) -> bool {
    let key = |ui: &mut Ui, m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
    let (r, c) = (g.cursor.r, g.cursor.c);
    let (last_r, last_c) = (t.rows.len() - 1, t.columns.len() - 1);
    // Shift first: a key pattern without Shift also matches with it.
    for (k, dr, dc) in [(Key::ArrowUp, -1, 0), (Key::ArrowDown, 1, 0), (Key::ArrowLeft, 0, -1), (Key::ArrowRight, 0, 1)] {
        let to = ((r as i64 + dr).max(0) as usize, (c as i64 + dc).max(0) as usize);
        if key(ui, Modifiers::SHIFT, k) {
            g.go(t, to.0, to.1, true);
            return true;
        }
        if key(ui, Modifiers::NONE, k) {
            let leave = match (dr, dc) {
                (-1, _) if r == 0 => Some(true),
                (1, _) if r == last_r => Some(false),
                _ => None,
            };
            match leave {
                Some(up) => {
                    if let Some(next) = session.neighbour(g.block, up) {
                        ops.push(Op::Go(session.caret_in(next, up)));
                        return false;
                    }
                }
                None => g.go(t, to.0, to.1, false),
            }
            return true;
        }
    }
    if key(ui, Modifiers::SHIFT, Key::Tab) {
        let (r, c) = if c > 0 { (r, c - 1) } else if r > 0 { (r - 1, last_c) } else { (0, 0) };
        g.go(t, r, c, false);
    } else if key(ui, Modifiers::NONE, Key::Tab) {
        let (r, c) = if c < last_c { (r, c + 1) } else if r < last_r { (r + 1, 0) } else { (r, c) };
        g.go(t, r, c, false);
    } else if key(ui, Modifiers::NONE, Key::Escape) {
        return false;
    } else if let Some(cut) = take_copy(ui) {
        let (rows, cols) = visible(session, t, g);
        if let Some(clip) = session.copy_cells(g.table, &rows, &cols, cut && !read_only) {
            ui.ctx().copy_text(clip.text.clone());
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(CLIP), clip));
            if cut && !read_only {
                ops.push(Op::Grid(GridOp::Clear(g.table, rows, cols)));
            }
        }
    } else if read_only {
    } else if let Some(text) = take_paste(ui) {
        let (rows, cols) = g.bounds();
        let (r, c) = (*rows.start(), *cols.start());
        let held = ui.ctx().data(|d| d.get_temp::<CellClip>(egui::Id::unique(CLIP)));
        let plain = text.replace("\r\n", "\n");
        ops.push(Op::Grid(match held.filter(|h| h.text == plain.trim_end_matches('\n')) {
            Some(clip) => GridOp::PasteCells(g.table, r, c, clip),
            None => GridOp::Paste(g.table, r, c, text),
        }));
    } else if key(ui, Modifiers::COMMAND, Key::D) {
        let (rows, cols) = visible(session, t, g);
        ops.push(Op::Grid(GridOp::Fill(g.table, rows, cols, true)));
    } else if key(ui, Modifiers::COMMAND, Key::R) {
        let (rows, cols) = visible(session, t, g);
        ops.push(Op::Grid(GridOp::Fill(g.table, rows, cols, false)));
    } else if key(ui, Modifiers::NONE, Key::Enter) || key(ui, Modifiers::NONE, Key::F2) {
        let (r, c) = anchor(r, c);
        g.go(t, r, c, false);
        let text =
            t.cell(g.cursor.row, g.cursor.col).map(|c| edit_text(&session.doc, t.id, &c.input)).unwrap_or_default();
        g.start_edit(text);
    } else if key(ui, Modifiers::NONE, Key::Delete) || key(ui, Modifiers::NONE, Key::Backspace) {
        let (rows, cols) = visible(session, t, g);
        ops.push(Op::Grid(GridOp::Clear(g.table, rows, cols)));
    } else {
        // Typing over a selected cell replaces its content.
        let typed = ui.input_mut(|i| {
            let mut s = String::new();
            i.events.retain(|e| match e {
                Event::Text(t) => {
                    s.push_str(t);
                    false
                }
                _ => true,
            });
            s
        });
        if !typed.is_empty() {
            let (r, c) = anchor(r, c);
            g.go(t, r, c, false);
            g.start_edit(typed);
            if let Some(e) = g.editing.as_mut() {
                e.typed = true;
            }
        }
    }
    true
}

/// Where the last copied cells are kept.
const CLIP: &str = "cell_clip";

/// Copy (`false`) or cut (`true`) asked while a cell is selected.
fn take_copy(ui: &mut Ui) -> Option<bool> {
    ui.input_mut(|i| {
        let at = i.events.iter().position(|e| matches!(e, Event::Copy | Event::Cut))?;
        Some(matches!(i.events.remove(at), Event::Cut))
    })
}

/// Text pasted (Ctrl+V) while a cell is selected but not being edited.
fn take_paste(ui: &mut Ui) -> Option<String> {
    ui.input_mut(|i| {
        let at = i.events.iter().position(|e| matches!(e, Event::Paste(_)))?;
        match i.events.remove(at) {
            Event::Paste(text) => Some(text),
            _ => None,
        }
    })
}

/// The cell (display position of its top-left) under a point.
fn cell_at(lay: &Layout, t: &Table, p: egui::Pos2) -> Option<(usize, usize)> {
    (0..t.rows.len())
        .flat_map(|r| (0..t.columns.len()).map(move |c| (r, c)))
        .find(|&(r, c)| lay.anchor(r, c) == (r, c) && lay.shown_rect(r, c).contains(p))
}
