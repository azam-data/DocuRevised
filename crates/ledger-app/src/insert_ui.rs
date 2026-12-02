//! Insert > Link (Ctrl+K), Symbol and Shapes in the app (P9-S11): the
//! dialogs and what their buttons do. The work is on `Session` in
//! `session/links.rs` and `shapes.rs`.

use eframe::egui::{self, ComboBox, DragValue, Ui};
use ledger_model::links::Link;
use ledger_model::{Alignment, BlockId, DocPos, DocRange, Rgb, ShapeKind, ShapeSpec};

use crate::app::LedgerApp;
use crate::dialogs::Dialog;
use crate::session::Caret;
use crate::symbols;

/// The Link dialog.
#[derive(Debug, Clone)]
pub struct LinkDraft {
    /// The text to link; a caret inserts `text` there.
    pub range: DocRange,
    pub text: String,
    pub to_heading: bool,
    pub address: String,
    pub heading: Option<usize>,
    pub headings: Vec<(BlockId, String)>,
    /// The text already has a link: offer Remove.
    pub existing: bool,
}

impl LinkDraft {
    fn inserts(&self) -> bool {
        self.range.anchor == self.range.focus
    }

    pub fn link(&self) -> Option<Link> {
        if self.to_heading {
            self.heading.and_then(|i| self.headings.get(i)).map(|h| Link::Heading(h.0))
        } else {
            Link::parse(&self.address)
        }
    }

    pub fn problem(&self) -> Option<String> {
        if self.link().is_none() {
            return Some(if self.to_heading { "Choose a heading." } else { "Type an address or a file." }.into());
        }
        None
    }
}

/// What the Link dialog's buttons ask for.
pub enum LinkAsk {
    Apply,
    Remove,
}

pub fn link_form(ui: &mut Ui, d: &mut LinkDraft) -> Option<LinkAsk> {
    if d.inserts() {
        let l = ui.label("Text to show");
        ui.add(egui::TextEdit::singleline(&mut d.text).desired_width(320.0).hint_text("the address")).labelled_by(l.id);
    }
    ui.horizontal(|ui| {
        ui.radio_value(&mut d.to_heading, false, "Web address or file");
        ui.radio_value(&mut d.to_heading, true, "Heading in this document");
    });
    if d.to_heading {
        let shown = d.heading.and_then(|i| d.headings.get(i)).map_or("Choose…", |h| h.1.as_str()).to_string();
        let l = ui.label("Heading");
        ComboBox::from_id_salt("link_heading")
            .selected_text(shown)
            .width(320.0)
            .show_ui(ui, |ui| {
                for (i, (_, t)) in d.headings.iter().enumerate() {
                    ui.selectable_value(&mut d.heading, Some(i), t);
                }
            })
            .response
            .labelled_by(l.id);
    } else {
        let l = ui.label("Address");
        ui.add(egui::TextEdit::singleline(&mut d.address).desired_width(320.0).hint_text("https://… or C:\\Reports\\May.pdf"))
            .labelled_by(l.id);
    }
    let mut ask = None;
    ui.separator();
    ui.horizontal(|ui| {
        if ui.add_enabled(d.problem().is_none(), egui::Button::new("OK")).clicked() {
            ask = Some(LinkAsk::Apply);
        }
        if d.existing && ui.button("Remove link").clicked() {
            ask = Some(LinkAsk::Remove);
        }
    });
    if let Some(p) = d.problem() {
        ui.weak(p);
    }
    ask
}

/// The Symbol dialog: a search box, recent symbols, then each group.
#[derive(Debug, Clone, Default)]
pub struct SymbolDraft {
    pub search: String,
}

const RECENT: &str = "recent_symbols";

fn symbol_button(ui: &mut Ui, c: char, name: &str) -> bool {
    let b = egui::Button::new(egui::RichText::new(c.to_string()).size(18.0)).min_size(egui::vec2(30.0, 30.0));
    let r = ui.add(b).on_hover_text(name);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Symbol {name}")));
    r.clicked()
}

fn symbol_row(ui: &mut Ui, list: &[symbols::Symbol], chosen: &mut Option<char>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
        for &(c, name) in list {
            if symbol_button(ui, c, name) {
                *chosen = Some(c);
            }
        }
    });
}

/// The symbol clicked, if any.
pub fn symbol_form(ui: &mut Ui, d: &mut SymbolDraft, recent: &[char]) -> Option<char> {
    let mut chosen = None;
    let l = ui.label("Search by name");
    ui.add(egui::TextEdit::singleline(&mut d.search).desired_width(320.0).hint_text("taka, arrow, sum…")).labelled_by(l.id);
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        ui.set_width(340.0);
        if !d.search.trim().is_empty() {
            let found = symbols::search(&d.search);
            if found.is_empty() {
                ui.weak("No symbol has that name.");
            }
            symbol_row(ui, &found, &mut chosen);
            return;
        }
        if !recent.is_empty() {
            ui.strong("Recent");
            let list: Vec<symbols::Symbol> = recent.iter().map(|c| (*c, symbols::name(*c).unwrap_or(""))).collect();
            symbol_row(ui, &list, &mut chosen);
        }
        for (group, list) in symbols::GROUPS {
            ui.strong(group);
            symbol_row(ui, list, &mut chosen);
        }
    });
    chosen
}

/// The Shape dialog: a new shape, or the selected one's properties.
#[derive(Debug, Clone)]
pub struct ShapeDraft {
    /// `None` inserts a new shape.
    pub block: Option<BlockId>,
    pub spec: ShapeSpec,
}

fn colour_pick(ui: &mut Ui, label: &str, value: &mut Option<Rgb>) {
    const SWATCHES: [Rgb; 6] =
        [ShapeSpec::FILL, ShapeSpec::OUTLINE, Rgb(255, 242, 204), Rgb(226, 239, 218), Rgb(192, 0, 0), Rgb(0, 0, 0)];
    ui.horizontal(|ui| {
        ui.label(label);
        for c in SWATCHES {
            let fill = egui::Color32::from_rgb(c.0, c.1, c.2);
            let r = ui.add(egui::Button::new("  ").fill(fill).selected(*value == Some(c)));
            if r.on_hover_text(format!("{label} {}", c.hex())).clicked() {
                *value = Some(c);
            }
        }
        if ui.selectable_label(value.is_none(), "None").clicked() {
            *value = None;
        }
    });
}

pub fn shape_form(ui: &mut Ui, d: &mut ShapeDraft) {
    let s = &mut d.spec;
    ui.horizontal(|ui| {
        let l = ui.label("Shape");
        ComboBox::from_id_salt("shape_kind")
            .selected_text(s.kind.name())
            .show_ui(ui, |ui| {
                for k in ShapeKind::ALL {
                    ui.selectable_value(&mut s.kind, k, k.name());
                }
            })
            .response
            .labelled_by(l.id);
    });
    ui.horizontal(|ui| {
        let l = ui.label("Width (% of text width)");
        ui.add(DragValue::new(&mut s.width_pct).range(5..=100)).labelled_by(l.id);
        if s.kind.is_box() {
            let l = ui.label("Height (mm)");
            ui.add(DragValue::new(&mut s.height_mm).range(5..=ShapeSpec::MAX_HEIGHT_MM)).labelled_by(l.id);
        }
    });
    if s.kind.is_box() {
        colour_pick(ui, "Fill", &mut s.fill);
    }
    colour_pick(ui, if s.kind.is_box() { "Outline" } else { "Colour" }, &mut s.outline);
    let l = ui.label("Text");
    ui.add(egui::TextEdit::multiline(&mut s.text).desired_rows(2).desired_width(320.0)).labelled_by(l.id);
    ui.horizontal(|ui| {
        ui.label("Position");
        for (a, name) in [(Alignment::Left, "Left"), (Alignment::Center, "Centre"), (Alignment::Right, "Right")] {
            ui.radio_value(&mut s.align, a, name);
        }
    });
}

impl LedgerApp {
    fn text_range(&self) -> Option<DocRange> {
        self.format_range()
    }

    fn put_caret(&mut self, at: DocPos) {
        if self.preview.page_active(&self.editor) {
            self.preview.set_selection(Some(DocRange::caret(at)));
        } else {
            self.editor.focus = Some(Caret::at(at.block, at.offset));
        }
    }

    /// The link under the caret or selection: the range it covers and where it goes.
    fn link_here(&self) -> Option<(DocRange, Link)> {
        let r = self.text_range()?;
        if let Some(l) = self.session.link_at(r.focus) {
            return Some(l);
        }
        let style = ledger_model::direct::style_at(&self.session.doc, r)?;
        Some((r, ledger_model::links::target(&self.session.doc, style.link)?.clone()))
    }

    pub(crate) fn link_draft(&self) -> Option<LinkDraft> {
        let r = self.text_range()?;
        let headings = ledger_model::captions::ref_targets(&self.session.doc);
        let mut d = LinkDraft {
            range: r,
            text: String::new(),
            to_heading: false,
            address: String::new(),
            heading: None,
            headings,
            existing: false,
        };
        let collapsed = r.anchor == r.focus;
        if let Some((range, link)) = self.link_here() {
            d.existing = true;
            if collapsed {
                d.range = range;
            }
            match link {
                Link::Heading(b) => {
                    d.to_heading = true;
                    d.heading = d.headings.iter().position(|h| h.0 == b);
                }
                other => d.address = other.address(),
            }
        }
        Some(d)
    }

    pub(crate) fn link_ask(&mut self, d: LinkDraft, ask: LinkAsk) {
        match ask {
            LinkAsk::Remove => {
                self.session.set_link(d.range, None);
            }
            LinkAsk::Apply => {
                let Some(link) = d.link() else { return };
                if d.inserts() {
                    let text = if !d.text.trim().is_empty() {
                        d.text.clone()
                    } else if let Some(h) = d.heading.and_then(|i| d.headings.get(i)).filter(|_| d.to_heading) {
                        h.1.clone()
                    } else {
                        d.address.trim().to_string()
                    };
                    if let Some(at) = self.session.insert_link(d.range.focus, &text, link) {
                        self.put_caret(at);
                    }
                } else {
                    self.session.set_link(d.range, Some(link));
                }
            }
        }
    }

    /// Insert > Remove link: the link at the caret, or every link in the selection.
    pub(crate) fn remove_link(&mut self) {
        let Some(r) = self.text_range() else { return };
        let r = if r.anchor == r.focus { self.session.link_at(r.focus).map(|l| l.0) } else { Some(r) };
        if let Some(r) = r {
            self.session.set_link(r, None);
        }
    }

    /// Insert > Open link: a web page or file in its program, or the heading.
    pub(crate) fn open_link(&mut self, ctx: &egui::Context) {
        match self.link_here().map(|l| l.1) {
            Some(Link::Heading(b)) => self.go_to_listed(b),
            Some(l) => {
                if let Some(url) = l.url() {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                }
            }
            None => self.session.notice = Some(crate::session::Notice::Info("There is no link here.".into())),
        }
    }

    /// Type the chosen symbol at the caret, and remember it.
    pub(crate) fn insert_symbol(&mut self, ctx: &egui::Context, c: char) {
        let Some(r) = self.text_range() else { return };
        if let Some(at) = self.session.insert_text(r, &c.to_string()) {
            self.put_caret(at);
            let id = egui::Id::unique(RECENT);
            ctx.data_mut(|m| symbols::remember(m.get_temp_mut_or_default::<Vec<char>>(id), c));
        }
    }

    pub(crate) fn recent_symbols(ctx: &egui::Context) -> Vec<char> {
        ctx.data(|m| m.get_temp::<Vec<char>>(egui::Id::unique(RECENT))).unwrap_or_default()
    }

    /// Insert > a shape: the dialog for a new one of `kind`.
    pub(crate) fn shape_draft(&self, kind: Option<ShapeKind>) -> Option<ShapeDraft> {
        match kind {
            Some(k) => Some(ShapeDraft { block: None, spec: ShapeSpec::new(k) }),
            None => {
                let block = self.editor.current.map(|c| c.block())?;
                Some(ShapeDraft { block: Some(block), spec: self.session.shape_of_block(block)?.clone() })
            }
        }
    }

    pub(crate) fn apply_shape(&mut self, d: ShapeDraft) {
        let block = match d.block {
            Some(b) => {
                self.session.set_shape(b, d.spec);
                b
            }
            None => {
                let after = self.editor.current.map(|c| c.block());
                let Some(b) = self.session.insert_shape(after, d.spec) else { return };
                b
            }
        };
        self.editor.focus = Some(Caret::Block(block));
    }

    /// The Link, Symbol and Shape dialogs. Returns the dialog to keep open.
    pub(crate) fn insert_dialog(&mut self, ctx: &egui::Context, dialog: Dialog) -> Option<Dialog> {
        let mut close = false;
        match dialog {
            Dialog::Link(mut d) => {
                let mut ask = None;
                let title = if d.existing { "Edit link" } else { "Insert link" };
                crate::modal::show(ctx, "link", title, |ui| {
                    ask = link_form(ui, &mut d);
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
                if let Some(a) = ask {
                    self.link_ask(d, a);
                    return None;
                }
                (!close).then_some(Dialog::Link(d))
            }
            Dialog::Symbol(mut d) => {
                let recent = Self::recent_symbols(ctx);
                let mut chosen = None;
                crate::modal::show(ctx, "symbol", "Symbol", |ui| {
                    chosen = symbol_form(ui, &mut d, &recent);
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
                if let Some(c) = chosen {
                    self.insert_symbol(ctx, c);
                }
                (!close).then_some(Dialog::Symbol(d))
            }
            Dialog::Shape(mut d) => {
                let mut apply = false;
                let title = if d.block.is_some() { "Shape properties" } else { "Insert shape" };
                crate::modal::show(ctx, "shape", title, |ui| {
                    shape_form(ui, &mut d);
                    crate::dialogs::ok_cancel(ui, None, &mut apply, &mut close);
                });
                if apply {
                    self.apply_shape(d);
                    return None;
                }
                (!close).then_some(Dialog::Shape(d))
            }
            other => Some(other),
        }
    }
}
