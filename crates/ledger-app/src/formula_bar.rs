//! The formula bar above the document, and pointing: while a formula is typed
//! (in the cell or in the bar), clicking a cell of any computational table
//! puts its reference in at the caret; another click replaces that reference,
//! Shift+click turns it into a range. What counts as a place for a reference
//! is `formula_edit` (no egui).
//!
//! Formula bar keys: Enter stores the text and moves down, Tab moves right,
//! Escape cancels. Clicking the bar with a cell selected starts editing it there.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, Context, EventFilter, Id, Key, Modifiers, Rect, TextEdit, Ui};
use ledger_model::Table;

use crate::doc_view::EditorState;
use crate::formula_edit::{cell_label, put_ref, ref_text, wants_ref};
use crate::grid::{CellEdit, GridSel, Pointed, editor_id};
use crate::session::{Caret, Session};
use crate::table_edit::edit_text;

/// The egui id of the formula bar's text box.
pub fn bar_id() -> Id {
    Id::unique("ledger-formula-bar")
}

/// Table grids drawn this frame and last frame, to tell whether a click that
/// took the focus from a formula landed on a cell.
#[derive(Clone, Default)]
struct GridRects {
    pass: u64,
    now: Vec<Rect>,
    before: Vec<Rect>,
}

fn rects_id() -> Id {
    Id::unique("ledger-grid-rects")
}

/// Record where a table's cells were drawn this frame.
pub(crate) fn note_grid(ctx: &Context, rect: Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let r: &mut GridRects = d.get_temp_mut_or_default(rects_id());
        if r.pass != pass {
            r.before = std::mem::take(&mut r.now);
            r.pass = pass;
        }
        r.now.push(rect);
    });
}

fn pointer_on_grid(ctx: &Context) -> bool {
    let Some(pos) = ctx.pointer_interact_pos() else {
        return false;
    };
    let r: GridRects = ctx.data(|d| d.get_temp(rects_id())).unwrap_or_default();
    r.now.iter().chain(&r.before).any(|g| g.contains(pos))
}

/// The caret (char index) in text box `id`, or the end of `text`.
fn caret(ctx: &Context, id: Id, text: &str) -> usize {
    egui::TextEdit::load_state(ctx, id)
        .and_then(|s| s.cursor.char_range())
        .map_or(text.chars().count(), |r| r.primary.index.into())
}

/// When a formula's text box loses the focus: keep it if the click was on a
/// cell and the formula expects a reference there (the click then points).
pub(crate) fn keeps_focus(ctx: &Context, e: &CellEdit, id: Id) -> bool {
    let at = caret(ctx, id, &e.text);
    wants_ref(&e.text, at, e.pointed.as_ref().map(|p| &p.span)) && pointer_on_grid(ctx)
}

/// A click on cell (r, c) of `t` while `g` is editing. Returns true if the
/// click was taken as a reference (presentation tables take it and add nothing).
pub(crate) fn point(
    ctx: &Context,
    session: &Session,
    g: &mut GridSel,
    t: &Table,
    (r, c): (usize, usize),
    shift: bool,
) -> bool {
    let own = g.table;
    if !crate::formula_edit::can_reference(&session.doc, own) {
        return false;
    }
    let Some(e) = g.editing.as_mut() else {
        return false;
    };
    let id = if e.in_bar { bar_id() } else { editor_id() };
    let at = caret(ctx, id, &e.text);
    let last = e.pointed.clone().filter(|p| p.span.end == at);
    if !wants_ref(&e.text, at, last.as_ref().map(|p| &p.span)) {
        return false;
    }
    let from = match &last {
        Some(p) if shift && p.table == t.id => p.from,
        _ => (r, c),
    };
    let Some(reference) = ref_text(own, t, from, (r, c)) else {
        return true;
    };
    let (text, span) = put_ref(&e.text, at, last.map(|p| p.span), &reference);
    e.text = text;
    let end = span.end;
    e.pointed = Some(Pointed {
        span,
        table: t.id,
        from,
    });
    // Put the caret after the reference and give the focus back to the text box.
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(end))));
    egui::TextEdit::store_state(ctx, id, state);
    e.focused = false;
    true
}

/// The formula bar: the selected cell's name and its content as typed.
pub(crate) fn show(ui: &mut Ui, session: &mut Session, ed: &mut EditorState) {
    let bid = bar_id();
    let writable = !session.is_read_only();
    let current = ed.grid.as_ref().and_then(|g| {
        let t = session.doc.tables.get(&g.table)?;
        let (r, c) = g.cursor();
        Some((
            cell_label(t, r, c),
            t.cell_at(r, c)
                .map(|x| edit_text(&session.doc, t.id, &x.input))
                .unwrap_or_default(),
        ))
    });

    // Keys while typing in the bar, before the text box sees them.
    let focused = ui.memory(|m| m.has_focus(bid));
    if focused
        && let Some(g) = ed.grid.as_mut()
        && g.editing.as_ref().is_some_and(|e| e.in_bar)
    {
        let key = |ui: &mut Ui, k: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let step = if key(ui, Key::Escape) {
            g.editing = None;
            Some((0, 0))
        } else if key(ui, Key::Enter) {
            Some((1, 0))
        } else if key(ui, Key::Tab) {
            Some((0, 1))
        } else {
            None
        };
        if let Some(step) = step {
            finish(session, ed, step);
            return;
        }
    }

    let mut done = false;
    ui.horizontal(|ui| {
        let (name, mut shown) = current.clone().unwrap_or_default();
        ui.add_sized([140.0, 20.0], egui::Label::new(name).truncate());
        ui.label("fx");
        let editing = ed.grid.as_mut().and_then(|g| g.editing.as_mut());
        let text = match editing {
            Some(e) => &mut e.text,
            None => &mut shown,
        };
        let resp = ui.add_enabled(
            writable && current.is_some(),
            TextEdit::singleline(text)
                .id(bid)
                .desired_width(f32::INFINITY)
                .event_filter(EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                }),
        );
        ui.ctx()
            .accesskit_node_builder(bid, |n| n.set_label("Formula bar"));
        let Some(g) = ed.grid.as_mut() else {
            return;
        };
        match g.editing.as_mut() {
            // Clicked into the bar with a cell selected: edit that cell here.
            None if resp.has_focus() => {
                g.start_edit(shown);
                if let Some(e) = g.editing.as_mut() {
                    (e.in_bar, e.focused) = (true, true);
                }
            }
            // Moved from the cell's own editor to the bar.
            Some(e) if resp.has_focus() && !e.in_bar => (e.in_bar, e.focused) = (true, true),
            Some(e) if e.in_bar && !e.focused => {
                resp.request_focus();
                e.focused = true;
            }
            Some(e) if e.in_bar && resp.lost_focus() => {
                if keeps_focus(ui.ctx(), e, bid) {
                    resp.request_focus();
                } else {
                    done = true;
                }
            }
            _ => {}
        }
    });
    if done {
        finish(session, ed, (0, 0));
    }
}

/// Store the bar's text (unless editing was cancelled) and move the cursor by
/// `(rows, columns)`; the keyboard goes back to the table.
fn finish(session: &mut Session, ed: &mut EditorState, (dr, dc): (usize, usize)) {
    let Some(g) = ed.grid.as_mut() else {
        return;
    };
    if let Some(e) = g.editing.take() {
        session.set_cell_text(g.table, e.row, e.col, &e.text);
    }
    if let Some(t) = session.doc.tables.get(&g.table) {
        let (r, c) = g.cursor();
        g.go(t, r + dr, c + dc, false);
    }
    ed.focus = Some(Caret::Block(g.block));
}
