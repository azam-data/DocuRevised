//! Tables on the page (P8-S6): cells are found through the layout's table
//! boxes (`ledger_layout::TableBox`, from marks the prelude puts in each row),
//! so a click on any copy of a repeated header row, or on an empty cell, lands
//! on the right cell. The selection is the block column's [`GridSel`], so the
//! grid's keys (`grid::grid_keys`), the cell editor (`cell_editor`), the
//! formula bar, pointing at cells while typing a formula and the Table menu all
//! work the same on the page. Column borders can be dragged on the page; the
//! new widths are stored as weights when the drag ends (one undo step).

use std::sync::Arc;

use eframe::egui::{self, Color32, CursorIcon, Rect, Sense, Stroke, Ui, Vec2};
use ledger_layout::TableBox;
use ledger_model::{BlockId, ColId, DocPos, DocRange, RowId, Table};

use crate::doc_view::{EditorState, Op, SELECTED};
use crate::grid::{self, GridOp, GridSel};
use crate::session::{Caret, Session};
use crate::table_edit::edit_text;

const RANGE_BG: Color32 = Color32::from_rgba_premultiplied(40, 110, 220, 40);
/// Narrowest a column can be dragged to, in points.
const MIN_COL_PT: f32 = 14.0;

/// The page holds the keyboard for a table's cells: which table, and the
/// document page of the copy last clicked (a repeated header row is on many).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellFocus {
    pub block: BlockId,
    pub page: usize,
}

/// A page on screen and the tables on it.
pub(crate) struct Visible {
    pub page: usize,
    pub rect: Rect,
    pub boxes: Arc<Vec<TableBox>>,
}

/// A column border being dragged: table block, border after column `col`, distance in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BorderDrag {
    block: u64,
    col: usize,
    dx: f32,
}

fn table(session: &Session, block: BlockId) -> Option<&Table> {
    session.table_of_block(block).and_then(|id| session.doc.tables.get(&id))
}

/// The top-left cell of the merge (r, c) is in, or (r, c).
pub fn anchor(t: &Table, r: usize, c: usize) -> (usize, usize) {
    t.merged_spans().into_iter().find(|&(mr, a, b)| mr == r && (a..=b).contains(&c)).map_or((r, c), |(_, a, _)| (r, a))
}

/// The last column a cell at (r, c) covers (its merge's end).
fn span_end(t: &Table, r: usize, c: usize) -> usize {
    t.merged_spans().into_iter().find(|&(mr, a, _)| mr == r && a == c).map_or(c, |(_, _, b)| b)
}

/// Display position of a cell by ids.
fn index(t: &Table, row: RowId, col: ColId) -> Option<(usize, usize)> {
    Some((t.row_index(row)?, t.col_index(col)?))
}

/// The screen rectangle of rows `rows` and columns `cols` (display positions)
/// of table `t` in the box `tb` on a page drawn at `page` with `scale`
/// pixels per point. `None` if none of those rows are on this page.
pub(crate) fn rect_of(t: &Table, tb: &TableBox, page: Rect, scale: f32, rows: (usize, usize), cols: (usize, usize)) -> Option<Rect> {
    let x0 = tb.cols.get(cols.0)?.x0;
    let x1 = tb.cols.get(cols.1)?.x1;
    let mut out: Option<(f32, f32)> = None;
    for rb in &tb.rows {
        let Some(r) = t.row_index(rb.row) else { continue };
        if (rows.0..=rows.1).contains(&r) {
            out = Some(out.map_or((rb.top, rb.bottom), |(a, b)| (a.min(rb.top), b.max(rb.bottom))));
        }
    }
    let (top, bottom) = out?;
    Some(Rect::from_min_max(page.min + Vec2::new(x0, top) * scale, page.min + Vec2::new(x1, bottom) * scale))
}

/// A press on cell (`row`, `col`) of the table in `block`, on document page
/// `page`: select it (Shift extends), or, while a formula is typed, put in a
/// reference to it. Returns the page's new cell focus.
#[allow(clippy::too_many_arguments)]
pub(crate) fn press(
    ctx: &egui::Context,
    session: &mut Session,
    ed: &mut EditorState,
    block: BlockId,
    (row, col): (RowId, ColId),
    page: usize,
    shift: bool,
    ops: &mut Vec<Op>,
) -> Option<CellFocus> {
    let t = table(session, block)?.clone();
    let (r, c) = index(&t, row, col)?;
    let (r, c) = anchor(&t, r, c);
    // A formula being typed, here or in another table, takes the click as a reference.
    if let Some(g) = ed.grid.as_mut().filter(|g| g.editing.is_some())
        && crate::formula_bar::point(ctx, session, g, &t, (r, c), shift)
    {
        g.on_page = true;
        return Some(CellFocus { block: g.block, page });
    }
    session.end_typing();
    match ed.grid.as_mut() {
        Some(g) if g.block == block => {
            g.commit(ops);
            g.go(&t, r, c, shift);
        }
        other => {
            if let Some(g) = other {
                g.commit(ops);
            }
            ed.grid = GridSel::new(block, &t, r, c);
        }
    }
    if let Some(g) = ed.grid.as_mut() {
        g.on_page = true;
    }
    ed.current = Some(Caret::Block(block));
    Some(CellFocus { block, page })
}

/// Dragging from a cell: the selection's far corner follows the pointer within the table.
pub(crate) fn drag_to(session: &Session, ed: &mut EditorState, block: BlockId, (row, col): (RowId, ColId)) {
    let Some(t) = table(session, block) else { return };
    let Some(g) = ed.grid.as_mut().filter(|g| g.block == block && g.editing.is_none()) else { return };
    if let Some((r, c)) = index(t, row, col)
        && g.cursor() != (r, c)
    {
        g.go(t, r, c, true);
    }
}

/// Double-click: edit the selected cell.
pub(crate) fn start_edit(session: &Session, ed: &mut EditorState) {
    if session.is_read_only() {
        return;
    }
    let Some(g) = ed.grid.as_mut().filter(|g| g.editing.is_none()) else { return };
    let Some(t) = session.doc.tables.get(&g.table) else { return };
    let (row, col) = (g.cursor_cell().1, g.cursor_cell().2);
    let text = t.cell(row, col).map(|c| edit_text(&session.doc, t.id, &c.input)).unwrap_or_default();
    g.start_edit(text);
}

/// Where the page goes after the grid's keys: still in the cells, a caret or
/// selection in text, or the cells of another table.
pub(crate) enum After {
    Cells,
    Text(DocRange),
    Table(BlockId, bool),
}

/// Keys while the page holds a table's cells and no cell is edited.
pub(crate) fn keys(ui: &mut Ui, view: egui::Id, session: &Session, ed: &mut EditorState, ops: &mut Vec<Op>) -> After {
    let Some(mut g) = ed.grid.take() else { return After::Cells };
    let Some(t) = session.doc.tables.get(&g.table) else { return After::Cells };
    if g.editing.is_some() {
        ed.grid = Some(g);
        return After::Cells;
    }
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(view, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
    });
    let kept = grid::grid_keys(ui, session, &mut g, t, &|r, c| anchor(t, r, c), session.is_read_only(), ops);
    let block = g.block;
    if kept {
        ed.grid = Some(g);
        return After::Cells;
    }
    // Arrows past the first or last row go on to the next block.
    let go = ops.iter().rev().find_map(|o| match o {
        Op::Go(c) => Some(*c),
        _ => None,
    });
    ops.retain(|o| !matches!(o, Op::Go(_)));
    ed.current = None;
    match go {
        Some(Caret::Text { block: b, end, .. }) => After::Text(DocRange::caret(DocPos::new(b, end))),
        Some(Caret::Block(b)) => match session.table_of_block(b) {
            Some(_) => After::Table(b, session.doc.block_index(b) > session.doc.block_index(block)),
            None => After::Text(DocRange::new(DocPos::new(b, 0), DocPos::new(b, 1))),
        },
        // Escape: the table as a whole, as a selected block.
        None => After::Text(DocRange::new(DocPos::new(block, 0), DocPos::new(block, 1))),
    }
}

/// Enter the cells of the table in `block` from above (`down`) or below.
pub(crate) fn enter(session: &Session, ed: &mut EditorState, block: BlockId, down: bool, page: usize) -> Option<CellFocus> {
    let t = table(session, block)?;
    let r = if down { 0 } else { t.rows.len().checked_sub(1)? };
    ed.grid = GridSel::new(block, t, r, 0).map(|mut g| {
        g.on_page = true;
        g
    });
    ed.current = Some(Caret::Block(block));
    Some(CellFocus { block, page })
}

/// Carry out the grid's edits (cell text, clear, paste, widths).
pub(crate) fn run(session: &mut Session, ops: Vec<Op>) {
    for op in ops {
        if let Op::Grid(g) = op {
            grid::run(session, g);
        }
    }
}

/// Selection shading, column border handles and the cell editor over the
/// pages on screen. Call after the page view's own widget, so these are on top.
#[allow(clippy::too_many_arguments)]
pub(crate) fn overlay(
    ui: &mut Ui,
    view: egui::Id,
    session: &Session,
    ed: &mut EditorState,
    focus: Option<CellFocus>,
    visible: &[Visible],
    scale: f32,
    drag: &mut Option<BorderDrag>,
    ops: &mut Vec<Op>,
) {
    for v in visible {
        for tb in v.boxes.iter() {
            let (x0, top, x1, bottom) = tb.rect();
            let screen = Rect::from_min_max(v.rect.min + Vec2::new(x0, top) * scale, v.rect.min + Vec2::new(x1, bottom) * scale);
            // A click on any table keeps a formula's text box open for pointing.
            crate::formula_bar::note_grid(ui.ctx(), screen);
            if !session.is_read_only() {
                borders(ui, session, tb, v.rect, screen, scale, drag, ops);
            }
        }
    }
    let Some(f) = focus else { return };
    let Some(g) = ed.grid.as_mut().filter(|g| g.block == f.block) else { return };
    let Some(t) = session.doc.tables.get(&g.table) else { return };
    let painter = ui.painter().clone();
    let (rows, cols) = g.bounds();
    let (r, c) = g.cursor();
    let cur = ((r, r), (c, span_end(t, r, c)));
    let mut editor_at: Option<Rect> = None;
    for v in visible {
        for tb in v.boxes.iter().filter(|tb| tb.block == f.block.0) {
            if (rows.start() != rows.end() || cols.start() != cols.end())
                && let Some(range) = rect_of(t, tb, v.rect, scale, (*rows.start(), *rows.end()), (*cols.start(), *cols.end()))
            {
                painter.rect_filled(range, 0.0, RANGE_BG);
            }
            if let Some(cell) = rect_of(t, tb, v.rect, scale, cur.0, cur.1) {
                painter.rect_stroke(cell, 0.0, Stroke::new(2.0, SELECTED), egui::StrokeKind::Inside);
                // The editor goes on the copy last clicked, else the first one on screen.
                if editor_at.is_none() || v.page == f.page {
                    editor_at = Some(cell);
                }
            }
        }
    }
    if let Some(rect) = editor_at
        && g.editing.is_some()
    {
        let size = t.style.font_pt.unwrap_or(ledger_layout::TABLE_PT) * scale;
        crate::cell_editor::show(ui, g, t, view, &rect, size, 0.75 * size, ops);
    }
}

/// The handles on the borders between columns: drag to resize two columns.
#[allow(clippy::too_many_arguments)]
fn borders(
    ui: &mut Ui,
    session: &Session,
    tb: &TableBox,
    page: Rect,
    screen: Rect,
    scale: f32,
    drag: &mut Option<BorderDrag>,
    ops: &mut Vec<Op>,
) {
    for i in 0..tb.cols.len().saturating_sub(1) {
        let x = page.min.x + tb.cols[i].x1 * scale;
        let strip = Rect::from_min_max(egui::pos2(x - 3.0, screen.top()), egui::pos2(x + 3.0, screen.bottom()));
        let id = egui::Id::unique(("ledger-page-border", tb.block, i, (screen.top() * 4.0) as i64));
        let resp = ui.interact(strip, id, Sense::drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Resize page column {}", i + 1)));
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
        }
        if resp.dragged() {
            let dx = drag.filter(|d| d.block == tb.block && d.col == i).map_or(0.0, |d| d.dx) + resp.drag_delta().x / scale;
            *drag = Some(BorderDrag { block: tb.block, col: i, dx });
        }
        if let Some(d) = drag.filter(|d| d.block == tb.block && d.col == i) {
            let x = x + d.dx * scale;
            ui.painter().line_segment([egui::pos2(x, screen.top()), egui::pos2(x, screen.bottom())], Stroke::new(1.5, SELECTED));
        }
        if resp.drag_stopped()
            && let Some(d) = drag.take()
            && let Some(id) = session.table_of_block(BlockId(tb.block))
        {
            let widths: Vec<f32> = tb.cols.iter().map(|c| c.x1 - c.x0).collect();
            let new = crate::col_width::drag(&widths, i, d.dx, MIN_COL_PT);
            let weights = crate::col_width::to_weights(&new).into_iter().map(Some).collect();
            ops.push(Op::Grid(GridOp::Weights(id, weights)));
        }
    }
}

/// The screen rectangle of a cell on the pages last drawn (for tests and scrolling).
pub(crate) fn cell_rect(session: &Session, visible: &[Visible], scale: f32, block: BlockId, row: RowId, col: ColId) -> Option<Rect> {
    let t = table(session, block)?;
    let (r, c) = index(t, row, col)?;
    visible.iter().find_map(|v| {
        v.boxes.iter().filter(|tb| tb.block == block.0).find_map(|tb| rect_of(t, tb, v.rect, scale, (r, r), (c, c)))
    })
}
