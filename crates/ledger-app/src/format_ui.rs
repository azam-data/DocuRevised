//! Direct text and paragraph formatting in the app (P9-S10): the Home tab's
//! Font and Paragraph groups, the Font and Paragraph dialogs, change case,
//! clear formatting and the format painter (copy, then paste a look).

use eframe::egui::{self, ComboBox, Ui};
use ledger_model::direct::{self, Case};
use ledger_model::{DocPos, DocRange, FontFamily, ParaFormat, Rgb, Script, TextStyle};

use crate::app::LedgerApp;
use crate::session::Caret;

/// One-click formatting commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direct {
    Grow,
    Shrink,
    Strike,
    Superscript,
    Subscript,
    Highlight,
    Case(Case),
    Clear,
    CopyFormat,
    PasteFormat,
    /// Line spacing in percent.
    Spacing(u16),
    IndentMore,
    IndentLess,
    Border,
}

/// Word's size steps, in half points.
const SIZES: [u16; 16] = [14, 16, 18, 20, 21, 22, 24, 28, 32, 36, 40, 48, 56, 72, 96, 144];
const BODY_HALF_PT: u16 = 22;
pub const YELLOW: Rgb = Rgb(255, 240, 80);
/// Colours offered in the dialogs: dark blue, red, green, grey, orange.
const SWATCHES: [Rgb; 6] = [Rgb(0, 0, 0), Rgb(31, 56, 100), Rgb(192, 0, 0), Rgb(0, 128, 64), Rgb(110, 110, 110), Rgb(220, 110, 0)];

/// The Font dialog.
#[derive(Debug, Clone, Default)]
pub struct FontDraft {
    pub font: Option<FontFamily>,
    /// Points as typed, empty for the style's.
    pub size: String,
    pub color: String,
    pub highlight: String,
    pub strike: bool,
    pub script: Option<Script>,
}

impl FontDraft {
    fn of(s: &TextStyle) -> Self {
        Self {
            font: s.font,
            size: s.half_pt.map(|h| { let pt = f32::from(h) / 2.0; if pt.fract() == 0.0 { format!("{pt:.0}") } else { format!("{pt}") } }).unwrap_or_default(),
            color: s.color.map(Rgb::hex).unwrap_or_default(),
            highlight: s.highlight.map(Rgb::hex).unwrap_or_default(),
            strike: s.strike,
            script: s.script,
        }
    }

    pub fn problem(&self) -> Option<String> {
        if !self.size.trim().is_empty() && self.size().is_none() {
            return Some("Size is a number of points from 1 to 400.".into());
        }
        for (name, c) in [("Colour", &self.color), ("Highlight", &self.highlight)] {
            if !c.trim().is_empty() && Rgb::parse(c).is_none() {
                return Some(format!("{name} is six hex digits, such as 1F3864."));
            }
        }
        None
    }

    fn size(&self) -> Option<u16> {
        let pt: f32 = self.size.trim().parse().ok()?;
        (1.0..=400.0).contains(&pt).then(|| (pt * 2.0).round() as u16)
    }

    fn apply(&self, s: &mut TextStyle) {
        s.font = self.font;
        s.half_pt = self.size();
        s.color = Rgb::parse(&self.color);
        s.highlight = Rgb::parse(&self.highlight);
        s.strike = self.strike;
        s.script = self.script;
    }
}

/// The Paragraph dialog: numbers as typed, empty for the style's.
#[derive(Debug, Clone, Default)]
pub struct ParaDraft {
    pub line: String,
    pub before: String,
    pub after: String,
    pub indent: String,
    pub first: String,
    pub shading: String,
    pub border: bool,
}

fn opt(v: Option<u16>) -> String {
    v.map(|v| v.to_string()).unwrap_or_default()
}

fn num(s: &str) -> Result<Option<u16>, ()> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    s.parse::<u16>().ok().filter(|v| *v <= 500).map(Some).ok_or(())
}

impl ParaDraft {
    fn of(f: &ParaFormat) -> Self {
        Self {
            line: opt(f.line_pct),
            before: opt(f.before_pt),
            after: opt(f.after_pt),
            indent: opt(f.indent_mm),
            first: opt(f.first_mm),
            shading: f.shading.map(Rgb::hex).unwrap_or_default(),
            border: f.border,
        }
    }

    pub fn format(&self) -> Result<ParaFormat, String> {
        let bad = |what: &str| format!("{what} is a whole number from 0 to 500, or empty.");
        let shading = match self.shading.trim() {
            "" => None,
            s => Some(Rgb::parse(s).ok_or("Shading is six hex digits, such as F2F2F2.")?),
        };
        Ok(ParaFormat {
            line_pct: num(&self.line).map_err(|_| bad("Line spacing"))?,
            before_pt: num(&self.before).map_err(|_| bad("Space before"))?,
            after_pt: num(&self.after).map_err(|_| bad("Space after"))?,
            indent_mm: num(&self.indent).map_err(|_| bad("Indent"))?,
            first_mm: num(&self.first).map_err(|_| bad("First line"))?,
            shading,
            border: self.border,
        })
    }
}

fn colour_row(ui: &mut Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        let l = ui.label(label);
        ui.add(egui::TextEdit::singleline(value).desired_width(70.0).hint_text("style")).labelled_by(l.id);
        for c in SWATCHES {
            let fill = egui::Color32::from_rgb(c.0, c.1, c.2);
            let b = egui::Button::new("  ").fill(fill);
            if ui.add(b).on_hover_text(format!("{label} {}", c.hex())).clicked() {
                *value = c.hex();
            }
        }
        if ui.button("None").clicked() {
            value.clear();
        }
    });
}

pub fn font_form(ui: &mut Ui, d: &mut FontDraft) {
    ui.horizontal(|ui| {
        let l = ui.label("Font");
        let name = |f: Option<FontFamily>| f.map_or("As the style", FontFamily::name);
        ComboBox::from_id_salt("font_family")
            .selected_text(name(d.font))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.font, None, "As the style");
                for f in FontFamily::ALL {
                    ui.selectable_value(&mut d.font, Some(f), f.name());
                }
            })
            .response
            .labelled_by(l.id);
        let l = ui.label("Size (pt)");
        ui.add(egui::TextEdit::singleline(&mut d.size).desired_width(40.0).hint_text("style")).labelled_by(l.id);
    });
    colour_row(ui, "Colour", &mut d.color);
    colour_row(ui, "Highlight", &mut d.highlight);
    ui.horizontal(|ui| {
        ui.checkbox(&mut d.strike, "Strikethrough");
        let mut sup = d.script == Some(Script::Super);
        let mut sub = d.script == Some(Script::Sub);
        if ui.checkbox(&mut sup, "Superscript").changed() {
            d.script = sup.then_some(Script::Super);
        }
        if ui.checkbox(&mut sub, "Subscript").changed() {
            d.script = sub.then_some(Script::Sub);
        }
    });
}

pub fn para_form(ui: &mut Ui, d: &mut ParaDraft) {
    egui::Grid::new("para_grid").num_columns(2).show(ui, |ui| {
        for (label, v, hint) in [
            ("Line spacing (%)", &mut d.line, "100"),
            ("Space before (pt)", &mut d.before, "style"),
            ("Space after (pt)", &mut d.after, "style"),
            ("Left indent (mm)", &mut d.indent, "0"),
            ("First line (mm)", &mut d.first, "0"),
        ] {
            let l = ui.label(label);
            ui.add(egui::TextEdit::singleline(v).desired_width(60.0).hint_text(hint)).labelled_by(l.id);
            ui.end_row();
        }
    });
    colour_row(ui, "Shading", &mut d.shading);
    ui.checkbox(&mut d.border, "Border around the paragraph");
}

impl LedgerApp {
    /// What formatting acts on: the page selection, or the block column's.
    pub(crate) fn format_range(&self) -> Option<DocRange> {
        if self.preview.page_active(&self.editor) {
            return self.preview.selection();
        }
        match self.editor.last_text.or(self.editor.current)? {
            Caret::Text { block, start, end } => Some(DocRange::new(DocPos::new(block, start), DocPos::new(block, end))),
            Caret::Block(_) => None,
        }
    }

    pub(crate) fn font_draft(&self) -> Option<FontDraft> {
        let r = self.format_range()?;
        Some(FontDraft::of(&direct::style_at(&self.session.doc, r).unwrap_or_default()))
    }

    pub(crate) fn apply_font(&mut self, d: &FontDraft) {
        let Some(r) = self.format_range() else { return };
        let d = d.clone();
        self.session.restyle(r, &move |s| d.apply(s));
    }

    pub(crate) fn para_draft(&self) -> Option<ParaDraft> {
        let r = self.format_range()?;
        let doc = &self.session.doc;
        let (s, _) = r.ordered(doc)?;
        let p = crate::session::TextBlock::of(&doc.blocks[doc.block_index(s.block)?].kind)?;
        Some(ParaDraft::of(&p.format))
    }

    pub(crate) fn apply_para(&mut self, f: ParaFormat) {
        let Some(r) = self.format_range() else { return };
        self.session.para_format(r, &move |p| *p = f);
    }

    pub(crate) fn direct(&mut self, op: Direct) {
        let Some(r) = self.format_range() else { return };
        let cur = direct::style_at(&self.session.doc, r).unwrap_or_default();
        if op == Direct::CopyFormat {
            let para = self.para_draft().and_then(|d| d.format().ok()).unwrap_or_default();
            self.session.painter = Some((cur, para));
            return;
        }
        let s = &mut self.session;
        let _changed = match op {
            Direct::Grow | Direct::Shrink => {
                let now = cur.half_pt.unwrap_or(BODY_HALF_PT);
                let next = if op == Direct::Grow {
                    SIZES.iter().copied().find(|v| *v > now).unwrap_or(now)
                } else {
                    SIZES.iter().rev().copied().find(|v| *v < now).unwrap_or(now)
                };
                s.restyle(r, &move |st| st.half_pt = Some(next))
            }
            Direct::Strike => s.restyle(r, &move |st| st.strike = !cur.strike),
            Direct::Superscript | Direct::Subscript => {
                let want = if op == Direct::Superscript { Script::Super } else { Script::Sub };
                let to = (cur.script != Some(want)).then_some(want);
                s.restyle(r, &move |st| st.script = to)
            }
            Direct::Highlight => {
                let to = if cur.highlight.is_some() { None } else { Some(YELLOW) };
                s.restyle(r, &move |st| st.highlight = to)
            }
            Direct::Case(c) => s.change_case(r, c),
            Direct::Clear => s.clear_format(r),
            Direct::CopyFormat => false,
            Direct::PasteFormat => match s.painter {
                Some((look, para)) => {
                    let a = s.restyle(r, &move |st| *st = look);
                    s.para_format(r, &move |p| *p = para) || a
                }
                None => false,
            },
            Direct::Spacing(pct) => s.para_format(r, &move |p| p.line_pct = (pct != 100).then_some(pct)),
            Direct::IndentMore => s.para_format(r, &|p| p.indent_mm = Some(p.indent_mm.unwrap_or(0) + 10)),
            Direct::IndentLess => s.para_format(r, &|p| p.indent_mm = p.indent_mm.and_then(|m| m.checked_sub(10)).filter(|m| *m > 0)),
            Direct::Border => s.para_format(r, &|p| p.border = !p.border),
        };
    }
}
