//! The editor column: a strip of paper as wide as the page's text, where
//! paragraphs and headings are typed in place. Tables, charts and page breaks
//! are blocks that can be selected, moved and deleted; a table's cells are
//! edited by the grid editor in `grid.rs`.

use eframe::egui::{
    self, Align, Color32, FontFamily, FontId, Key, Margin, Modifiers, Rect, RichText, Sense, Stroke, TextEdit, Ui,
    Vec2,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
};
use ledger_model::{Alignment, BlockId, BlockKind, TextStyle};

use crate::fonts;
use crate::grid::{self, GridOp, GridSel};
use crate::rich::{Attr, StyledText};
use crate::session::{BlockType, Caret, PX_PER_MM, PX_PER_PT, Session, TextBlock};

const PAPER: Color32 = Color32::WHITE;
/// The area around the pages, in the editor and the preview: a light sky blue.
pub(crate) const CANVAS: Color32 = Color32::from_rgb(214, 234, 248);
pub(crate) const INK: Color32 = Color32::from_gray(20);
pub(crate) const FAINT: Color32 = Color32::from_gray(140);
pub(crate) const SELECTED: Color32 = Color32::from_rgb(40, 110, 220);
const FIELD_FG: Color32 = Color32::from_rgb(30, 90, 170);
const FIELD_BG: Color32 = Color32::from_rgb(225, 236, 250);
const BODY_PT: f32 = 11.0;

/// Font sizes in points for heading levels 1 to 3.
pub fn heading_pt(level: u8) -> f32 {
    match level {
        1 => 16.0,
        2 => 13.0,
        _ => 11.5,
    }
}

/// Where the user is in the document, kept between frames.
#[derive(Debug, Default)]
pub struct EditorState {
    /// The caret in a text block, or the selected block.
    pub current: Option<Caret>,
    /// Where to put the caret on the next frame, after an edit or a key that leaves a block.
    pub focus: Option<Caret>,
    /// The style the next typed characters get, after Bold, Italic or Underline
    /// with nothing selected: the block, the caret position, and the style.
    pub typing_style: Option<(BlockId, usize, TextStyle)>,
    /// The selected cells, while a table is the current block and not selected as a whole.
    pub grid: Option<GridSel>,
    /// The last caret that was in a text block: where Insert > Field goes.
    pub last_text: Option<Caret>,
    /// A block the editor should scroll into view (set by the preview pane).
    pub scroll_to: Option<BlockId>,
    /// Whether the caret was on the first or last row of its block last frame.
    nav: Option<Nav>,
}

#[derive(Debug, Clone, Copy)]
struct Nav {
    block: BlockId,
    first_row: bool,
    last_row: bool,
}

/// Changes found while drawing, carried out once all blocks are drawn.
pub(crate) enum Op {
    Grid(GridOp),
    Type(BlockId, StyledText, usize),
    StartWriting(String, usize),
    JoinBackward(BlockId),
    JoinForward(BlockId),
    Go(Caret),
    Delete(BlockId),
    ParagraphAfter(BlockId),
}

/// The egui id of a text block's text box.
pub fn text_id(block: BlockId) -> egui::Id {
    egui::Id::unique(("ledger-text", block.0))
}

/// The egui id of a table, chart or page break block.
pub fn block_id(block: BlockId) -> egui::Id {
    egui::Id::unique(("ledger-block", block.0))
}

/// The egui id of the text box shown in an empty document.
pub fn start_id() -> egui::Id {
    egui::Id::unique("ledger-start")
}

pub fn show(ui: &mut Ui, session: &mut Session, ed: &mut EditorState) {
    let zoom = session.zoom();
    let page = session.doc.page.clone();
    let text_w = session.text_width_px();
    let side = |mm: f32| (mm * PX_PER_MM * zoom).round() as i8;
    // egui margins are i8: cap very wide margins on screen only (the page itself is unchanged).
    let margin = |mm: f32| side(mm.min(33.0));
    let mut ops = Vec::new();

    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        ui.add_space(16.0);
        let avail = ui.available_width();
        let paper_w = text_w + (page.margins.left_mm + page.margins.right_mm).min(66.0) * PX_PER_MM * zoom;
        let left = ((avail - paper_w) / 2.0).max(16.0);
        ui.horizontal(|ui| {
            ui.add_space(left);
            egui::Frame::new()
                .fill(PAPER)
                .stroke(Stroke::new(1.0, Color32::from_gray(200)))
                .inner_margin(Margin {
                    left: margin(page.margins.left_mm),
                    right: margin(page.margins.right_mm),
                    top: margin(page.margins.top_mm),
                    bottom: margin(page.margins.bottom_mm),
                })
                .show(ui, |ui| {
                    // The surrounding row is horizontal; blocks stack top to bottom.
                    ui.vertical(|ui| {
                        ui.set_width(text_w);
                        ui.style_mut().visuals.override_text_color = Some(INK);
                        // Text selection on white paper, whatever the interface theme.
                        ui.style_mut().visuals.selection.bg_fill = Color32::from_rgb(180, 210, 250);
                        ui.style_mut().visuals.text_cursor.stroke = Stroke::new(1.5, INK);
                        blocks(ui, session, ed, text_w, &mut ops);
                    });
                });
        });
        ui.add_space(16.0);
    });

    for op in ops {
        run(ui.ctx(), session, ed, op);
    }
    // A pending style only holds while the caret stays where it was set.
    if let Some((block, pos, _)) = ed.typing_style
        && ed.current != Some(Caret::at(block, pos))
    {
        ed.typing_style = None;
    }
}

fn run(ctx: &egui::Context, session: &mut Session, ed: &mut EditorState, op: Op) {
    let caret = match op {
        Op::Grid(g) => {
            grid::run(session, g);
            None
        }
        Op::Type(id, text, caret) => session.type_text(id, text, caret),
        Op::StartWriting(text, caret) => session.insert_paragraph_after(None).and_then(|c| {
            session.type_text(c.block(), StyledText::plain(&text), caret).or(Some(Caret::at(c.block(), caret)))
        }),
        Op::JoinBackward(id) => session.join_backward(id),
        Op::JoinForward(id) => session.join_forward(id),
        Op::Go(c) => {
            session.end_typing();
            Some(c)
        }
        Op::Delete(id) => {
            let c = session.delete_block(id);
            if c.is_none() {
                ed.current = None;
            }
            c
        }
        Op::ParagraphAfter(id) => session.insert_paragraph_after(Some(id)),
    };
    if let Some(c) = caret {
        ed.focus = Some(c);
        ctx.request_repaint();
    }
}

fn blocks(ui: &mut Ui, session: &Session, ed: &mut EditorState, width: f32, ops: &mut Vec<Op>) {
    let zoom = session.zoom();
    let px = |pt: f32| pt * PX_PER_PT * zoom;
    let read_only = session.is_read_only();
    if session.doc.blocks.is_empty() {
        start_writing(ui, ed, px(BODY_PT), width, read_only, ops);
        return;
    }
    let families = DocFonts::get(ui.ctx());
    for block in session.doc.blocks.clone() {
        let id = block.id;
        let top = ui.cursor().min.y;
        if let Some(tb) = TextBlock::of(&block.kind) {
            if let BlockType::Heading(_) = tb.kind {
                ui.add_space(px(6.0));
            }
            text_block(ui, session, ed, id, &tb, &families, width, ops);
        } else if let BlockKind::Table { table } = &block.kind
            && let Some(t) = session.doc.tables.get(table)
        {
            let size = px(t.style.font_pt.unwrap_or(BODY_PT - 1.0));
            let top = ui.cursor().min;
            grid::table_block(ui, session, ed, id, t, (size, px(ledger_model::TableStyle::MIN_FONT_PT)), width, ops);
            if session.doc.unprinted.contains(table) {
                let drawn = eframe::egui::Rect::from_min_max(top, ui.cursor().min + eframe::egui::vec2(width, 0.0));
                crate::print_ui::mark(ui, drawn);
            }
        } else {
            let rect = match &block.kind {
                BlockKind::Table { .. } => missing(ui, "table", px(BODY_PT)),
                BlockKind::Chart { .. } | BlockKind::Columns { .. } => crate::chart_view::block(ui, session, &block.kind, width),
                BlockKind::Shape { shape } => crate::chart_view::shape(ui, session, shape, width),
                _ => page_break(ui, px(BODY_PT - 2.0), width),
            };
            object_block(ui, session, ed, id, rect, ops);
        }
        ui.add_space(px(6.0));
        if ed.scroll_to == Some(id) {
            let r = Rect::from_min_max(egui::pos2(ui.max_rect().left(), top), egui::pos2(ui.max_rect().right(), ui.cursor().min.y));
            ui.scroll_to_rect(r, Some(Align::Center));
            ed.scroll_to = None;
        }
    }
}

/// The text box shown in an empty document. Typing in it makes the first paragraph.
fn start_writing(ui: &mut Ui, ed: &mut EditorState, size: f32, width: f32, read_only: bool, ops: &mut Vec<Op>) {
    let id = start_id();
    if !read_only && ui.memory(|m| m.focused().is_none()) {
        ui.memory_mut(|m| m.request_focus(id));
    }
    let mut text = String::new();
    let out = TextEdit::multiline(&mut text)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(0.0)
        .desired_width(width)
        .desired_rows(1)
        .font(FontId::proportional(size))
        .hint_text(RichText::new("Start writing here").italics().color(FAINT).size(size))
        .interactive(!read_only)
        .show(ui);
    ui.ctx().accesskit_node_builder(id, |n| n.set_label("Start writing here"));
    if !text.is_empty() {
        let caret = out.cursor_range.map(|r| r.primary.index.0).unwrap_or(text.chars().count());
        ops.push(Op::StartWriting(text, caret));
        ed.current = None;
    }
}

/// A paragraph or heading, typed in place.
#[allow(clippy::too_many_arguments)]
fn text_block(
    ui: &mut Ui,
    session: &Session,
    ed: &mut EditorState,
    id: BlockId,
    tb: &TextBlock,
    families: &DocFonts,
    width: f32,
    ops: &mut Vec<Op>,
) {
    let wid = text_id(id);
    let ctx = ui.ctx().clone();
    let read_only = session.is_read_only();

    if let Some(Caret::Text { block, start, end }) = ed.focus
        && block == id
    {
        let mut state = TextEdit::load_state(&ctx, wid).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(start), CCursor::new(end))));
        TextEdit::store_state(&ctx, wid, state);
        ctx.memory_mut(|m| m.request_focus(wid));
        ed.focus = None;
        ed.current = Some(Caret::Text { block: id, start, end });
        ed.nav = None;
    }

    if !read_only && ctx.memory(|m| m.has_focus(wid)) {
        leave_keys(ui, session, ed, id, tb.text.len(), ops);
    }

    let zoom = session.zoom();
    let (size, heading) = match tb.kind {
        BlockType::Paragraph => (BODY_PT, false),
        BlockType::Heading(level) => (heading_pt(level), true),
    };
    let size = size * PX_PER_PT * zoom;
    let typing = ed.typing_style.filter(|t| t.0 == id).map(|t| t.2);
    let justify = tb.align == Alignment::Justify;
    let halign = match tb.align {
        Alignment::Left | Alignment::Justify => Align::LEFT,
        Alignment::Center => Align::Center,
        Alignment::Right => Align::RIGHT,
    };
    // While the caret is in the block a field is one placeholder character, so
    // text positions match the edited string; otherwise it shows its value.
    let show_values = !ctx.memory(|m| m.has_focus(wid));
    let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let mut st = tb.text.clone();
        st.update_text(buf.as_str(), typing);
        let job = layout_job(&st, families, size, heading, (halign, justify), wrap, show_values.then_some(session));
        ui.ctx().fonts_mut(|f| f.layout_job(job))
    };
    let mut text = tb.text.text.clone();
    let out = TextEdit::multiline(&mut text)
        .id(wid)
        .frame(egui::Frame::NONE)
        .margin(0.0)
        .desired_width(width)
        .desired_rows(1)
        .align(egui::Align2([halign, Align::TOP]))
        .interactive(!read_only)
        .layouter(&mut layouter)
        .show(ui);
    let name = match tb.kind {
        BlockType::Paragraph => "Paragraph text".to_string(),
        BlockType::Heading(level) => format!("Heading {level} text"),
    };
    ctx.accesskit_node_builder(wid, |n| n.set_label(name));

    if out.response.has_focus()
        && let Some(r) = out.cursor_range
    {
        let (a, b) = (r.primary.index.0, r.secondary.index.0);
        ed.current = Some(Caret::Text { block: id, start: a.min(b), end: a.max(b) });
        ed.last_text = ed.current;
        let row = out.galley.layout_from_cursor(r.primary).row;
        ed.nav = Some(Nav { block: id, first_row: row == 0, last_row: row + 1 >= out.galley.rows.len() });
    }
    if text != tb.text.text {
        let mut st = tb.text.clone();
        st.update_text(&text, typing);
        let caret = out.cursor_range.map(|r| r.primary.index.0).unwrap_or(st.len());
        ops.push(Op::Type(id, st, caret));
        ed.typing_style = None;
    }
}

/// Keys that take the caret out of a text block, or join it to its neighbour.
fn leave_keys(ui: &mut Ui, session: &Session, ed: &EditorState, id: BlockId, len: usize, ops: &mut Vec<Op>) {
    let Some(Caret::Text { block, start, end }) = ed.current else {
        return;
    };
    if block != id || start != end || !ui.input(|i| i.modifiers.is_none()) {
        return;
    }
    let nav = ed.nav.filter(|n| n.block == id);
    let key = |k: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
    let up = session.neighbour(id, true);
    let down = session.neighbour(id, false);
    if start == 0 && up.is_some() && key(Key::Backspace) {
        ops.push(Op::JoinBackward(id));
    } else if start == len && down.is_some() && key(Key::Delete) {
        ops.push(Op::JoinForward(id));
    } else if let Some(up) = up
        && ((nav.is_some_and(|n| n.first_row) && key(Key::ArrowUp)) || (start == 0 && key(Key::ArrowLeft)))
    {
        ops.push(Op::Go(session.caret_in(up, true)));
    } else if let Some(down) = down
        && ((nav.is_some_and(|n| n.last_row) && key(Key::ArrowDown)) || (start == len && key(Key::ArrowRight)))
    {
        ops.push(Op::Go(session.caret_in(down, false)));
    }
}

/// A table, chart or page break: click to select it; Delete removes it, Enter
/// adds a paragraph after it, and the arrows move to the blocks around it.
fn object_block(ui: &mut Ui, session: &Session, ed: &mut EditorState, id: BlockId, rect: Rect, ops: &mut Vec<Op>) {
    let wid = block_id(id);
    let response = ui.interact(rect, wid, Sense::click());
    if ed.focus == Some(Caret::Block(id)) {
        ui.memory_mut(|m| m.request_focus(wid));
        ed.focus = None;
        ed.current = Some(Caret::Block(id));
    }
    let label = match session.doc.block_index(id).map(|i| &session.doc.blocks[i].kind) {
        Some(BlockKind::Table { .. }) => "Table block",
        Some(BlockKind::Chart { .. }) => "Chart block",
        Some(BlockKind::Columns { .. }) => "Two-column row block",
        Some(BlockKind::Shape { .. }) => "Shape block",
        _ => "Page break block",
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if response.clicked() {
        response.request_focus();
        // Selecting a block ends the current typing step.
        ops.push(Op::Go(Caret::Block(id)));
        ed.current = Some(Caret::Block(id));
    }
    let selected = ed.current == Some(Caret::Block(id));
    if selected {
        ui.painter().rect_stroke(rect.expand(3.0), 2.0, Stroke::new(2.0, SELECTED), egui::StrokeKind::Outside);
    }
    if !selected || !ui.memory(|m| m.has_focus(wid)) {
        return;
    }
    block_keys(ui, session, id, ops);
}

/// Keys for a block selected as a whole: Delete removes it, Enter adds a
/// paragraph after it, and the arrows move to the blocks around it.
pub(crate) fn block_keys(ui: &mut Ui, session: &Session, id: BlockId, ops: &mut Vec<Op>) {
    let key = |k: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
    let writable = !session.is_read_only();
    if writable && (key(Key::Delete) || key(Key::Backspace)) {
        ops.push(Op::Delete(id));
    } else if writable && key(Key::Enter) {
        ops.push(Op::ParagraphAfter(id));
    } else if key(Key::ArrowUp) || key(Key::ArrowLeft) {
        if let Some(up) = session.neighbour(id, true) {
            ops.push(Op::Go(session.caret_in(up, true)));
        }
    } else if (key(Key::ArrowDown) || key(Key::ArrowRight))
        && let Some(down) = session.neighbour(id, false)
    {
        ops.push(Op::Go(session.caret_in(down, false)));
    }
}

/// The four document font families, or egui's own font with slanted italics
/// until the document fonts are installed.
struct DocFonts([Option<FontFamily>; 4]);

impl DocFonts {
    fn get(ctx: &egui::Context) -> Self {
        let style = |bold, italic| TextStyle { bold, italic, ..TextStyle::default() };
        Self([
            fonts::family(ctx, style(false, false)),
            fonts::family(ctx, style(true, false)),
            fonts::family(ctx, style(false, true)),
            fonts::family(ctx, style(true, true)),
        ])
    }

    /// The family and whether egui must slant it.
    fn pick(&self, s: TextStyle) -> (FontFamily, bool) {
        let i = usize::from(s.bold) + 2 * usize::from(s.italic);
        match &self.0[i] {
            Some(f) => (f.clone(), false),
            None => (FontFamily::Proportional, s.italic),
        }
    }
}

fn layout_job(
    st: &StyledText,
    fonts: &DocFonts,
    size: f32,
    heading: bool,
    (halign, justify): (Align, bool),
    wrap: f32,
    values: Option<&Session>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    job.halign = halign;
    // Justified rows end flush right: the space where a row wraps is left out.
    job.justify = justify;
    job.keep_trailing_whitespace = !justify;
    let format = |a: &Attr| {
        let mut style = a.style;
        style.bold |= heading;
        let (family, slant) = fonts.pick(style);
        let field = a.field.is_some() || a.reference.is_some() || a.note.is_some();
        // A hyperlink (P9-S11) is blue and underlined, as on the page.
        let link = style.link.is_some();
        let color = if field { FIELD_FG } else if link { Color32::from_rgb(31, 78, 156) } else { INK };
        TextFormat {
            font_id: FontId::new(size, family),
            color,
            italics: slant,
            underline: if style.underline || link { Stroke::new(1.0, color) } else { Stroke::NONE },
            background: if field { FIELD_BG } else { Color32::TRANSPARENT },
            ..Default::default()
        }
    };
    let mut run = String::new();
    let mut run_attr: Option<Attr> = None;
    for (ch, attr) in st.text.chars().zip(&st.attrs) {
        if run_attr.as_ref() != Some(attr) {
            if let Some(a) = &run_attr {
                job.append(&std::mem::take(&mut run), 0.0, format(a));
            }
            run_attr = Some(attr.clone());
        }
        match (attr.field, values) {
            (Some(f), Some(session)) => run.push_str(&crate::field::field_text(session, f)),
            (Some(_), None) => run.push('#'),
            _ if attr.reference.is_some() => run.push_str(&values.map(|s| s.ref_shown(attr.reference.unwrap())).unwrap_or_else(|| "#".into())),
            // A footnote (P9-S5) shows as a star; its words are on the page view.
            _ if attr.note.is_some() => run.push('*'),
            // A soft line break (P9-S1) shows as a new line; one character either way.
            _ if ch == '\u{2028}' => run.push('\n'),
            _ => run.push(ch),
        }
    }
    match run_attr {
        Some(a) => job.append(&run, 0.0, format(&a)),
        // An empty block still needs the row height of its font for the caret.
        None => job.append("", 0.0, format(&Attr::default())),
    }
    job
}

fn page_break(ui: &mut Ui, size: f32, width: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, size * 2.0), Sense::hover());
    let p = ui.painter_at(rect);
    let y = rect.center().y;
    let stroke = Stroke::new(1.0, FAINT);
    p.extend(egui::Shape::dashed_line(&[egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], stroke, 6.0, 4.0));
    let label = p.layout_no_wrap("Page break".into(), FontId::proportional(size), FAINT);
    let bg = egui::Rect::from_center_size(rect.center(), label.size() + Vec2::new(12.0, 2.0));
    p.rect_filled(bg, 0.0, PAPER);
    p.galley(bg.min + Vec2::new(6.0, 1.0), label, FAINT);
    rect
}

fn missing(ui: &mut Ui, what: &str, size: f32) -> Rect {
    ui.label(RichText::new(format!("(missing {what})")).size(size).color(Color32::RED)).rect
}
