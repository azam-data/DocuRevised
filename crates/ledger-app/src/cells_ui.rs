//! Cell formatting buttons in the app (P9-S12): the Table Design tab's
//! Number, Borders, Fill and painter commands, and the Borders and Fill
//! colour dialogs. The work is on `Session` in `cell_format.rs`.

use eframe::egui::{self, ComboBox, Ui};
use ledger_model::{ColId, Edge, LineStyle, Rgb, RowId, TableId};

use crate::app::LedgerApp;
use crate::cell_format::{EdgeSet, NumStep};
use crate::dialogs::Dialog;

/// One cell formatting command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellCmd {
    Num(NumStep),
    /// Draw the pen on these edges.
    Edges(EdgeSet),
    /// Choose the pen (style, width, colour) and the edges.
    BordersDialog,
    FillDialog,
    NoFill,
    CopyLook,
    PasteLook,
}

/// Theme colours for fills: light tints first, then the strong ones.
pub const THEME: [Rgb; 12] = [
    Rgb(242, 242, 242),
    Rgb(221, 235, 247),
    Rgb(226, 239, 218),
    Rgb(255, 242, 204),
    Rgb(252, 228, 214),
    Rgb(237, 226, 246),
    Rgb(191, 191, 191),
    Rgb(31, 56, 100),
    Rgb(84, 130, 53),
    Rgb(191, 143, 0),
    Rgb(192, 0, 0),
    Rgb(0, 0, 0),
];

/// Line widths offered, in eighths of a point.
pub const WIDTHS: [(u8, &str); 4] = [(4, "½ pt"), (8, "1 pt"), (12, "1½ pt"), (18, "2¼ pt")];

/// The Borders dialog.
#[derive(Debug, Clone)]
pub struct BordersDraft {
    pub pen: Edge,
    pub set: EdgeSet,
    pub color: String,
}

/// The Fill colour dialog.
#[derive(Debug, Clone, Default)]
pub struct FillDraft {
    pub hex: String,
}

const RECENT: &str = "recent_fills";

fn swatch(ui: &mut Ui, c: Rgb, selected: bool) -> bool {
    let b = egui::Button::new("    ").fill(egui::Color32::from_rgb(c.0, c.1, c.2)).selected(selected);
    let r = ui.add(b).on_hover_text(c.hex());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Colour {}", c.hex())));
    r.clicked()
}

/// The colour picked, if a swatch was clicked.
pub fn fill_form(ui: &mut Ui, d: &mut FillDraft, recent: &[Rgb]) -> Option<Rgb> {
    let mut picked = None;
    ui.strong("Theme colours");
    ui.horizontal_wrapped(|ui| {
        for c in THEME {
            if swatch(ui, c, false) {
                picked = Some(c);
            }
        }
    });
    if !recent.is_empty() {
        ui.strong("Recent colours");
        ui.horizontal_wrapped(|ui| {
            for &c in recent {
                if swatch(ui, c, false) {
                    picked = Some(c);
                }
            }
        });
    }
    ui.horizontal(|ui| {
        let l = ui.label("Other colour (hex)");
        ui.add(egui::TextEdit::singleline(&mut d.hex).desired_width(80.0).hint_text("FCE4D6")).labelled_by(l.id);
        if ui.add_enabled(Rgb::parse(&d.hex).is_some(), egui::Button::new("Use")).clicked() {
            picked = Rgb::parse(&d.hex);
        }
    });
    picked
}

pub fn borders_form(ui: &mut Ui, d: &mut BordersDraft) {
    ui.horizontal(|ui| {
        let l = ui.label("Line");
        ComboBox::from_id_salt("pen_style")
            .selected_text(d.pen.style.name())
            .show_ui(ui, |ui| {
                for s in LineStyle::ALL {
                    ui.selectable_value(&mut d.pen.style, s, s.name());
                }
            })
            .response
            .labelled_by(l.id);
        let l = ui.label("Width");
        let shown = WIDTHS.iter().find(|w| w.0 == d.pen.eighths).map_or("1 pt", |w| w.1);
        ComboBox::from_id_salt("pen_width")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (w, name) in WIDTHS {
                    ui.selectable_value(&mut d.pen.eighths, w, name);
                }
            })
            .response
            .labelled_by(l.id);
    });
    ui.horizontal(|ui| {
        let l = ui.label("Colour (hex)");
        ui.add(egui::TextEdit::singleline(&mut d.color).desired_width(80.0)).labelled_by(l.id);
        for c in [Rgb(0, 0, 0), Rgb(128, 128, 128), Rgb(31, 56, 100), Rgb(192, 0, 0)] {
            if swatch(ui, c, d.color.eq_ignore_ascii_case(&c.hex())) {
                d.color = c.hex();
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Edges");
        for s in EdgeSet::ALL {
            ui.radio_value(&mut d.set, s, s.name());
        }
    });
}

/// The table, the selected rows and columns, and the cursor cell.
type CellSel = (TableId, Vec<RowId>, Vec<ColId>, (RowId, ColId));

impl LedgerApp {
    /// The selected cells of the grid: table, rows, columns and the cursor cell.
    fn cell_selection(&self) -> Option<CellSel> {
        let g = self.editor.grid.as_ref()?;
        let t = self.session.doc.tables.get(&g.table)?;
        let (rows, cols) = g.selected(t);
        let (_, r, c) = g.cursor_cell();
        Some((g.table, rows, cols, (r, c)))
    }

    pub(crate) fn cell_cmd(&mut self, cmd: CellCmd) {
        match cmd {
            CellCmd::BordersDialog => {
                let pen = self.session.pen;
                self.dialog = Some(Dialog::Borders(BordersDraft { pen, set: EdgeSet::Outside, color: pen.color.hex() }));
                return;
            }
            CellCmd::FillDialog => return self.dialog = Some(Dialog::Fill(FillDraft::default())),
            _ => {}
        }
        let Some((table, rows, cols, (r, c))) = self.cell_selection() else { return };
        let s = &mut self.session;
        match cmd {
            CellCmd::Num(n) => s.number_step(table, &rows, &cols, n),
            CellCmd::Edges(set) => {
                let pen = s.pen;
                s.set_cell_borders(table, &rows, &cols, set, pen)
            }
            CellCmd::NoFill => s.set_cell_fill(table, &rows, &cols, None),
            CellCmd::CopyLook => {
                s.cell_painter = s.cell_look(table, r, c);
                false
            }
            CellCmd::PasteLook => match s.cell_painter.clone() {
                Some(look) => s.paste_cell_look(table, &rows, &cols, &look),
                None => false,
            },
            CellCmd::BordersDialog | CellCmd::FillDialog => false,
        };
    }

    /// Fill the selected cells with `c`, and remember it among the recent colours.
    pub(crate) fn apply_fill(&mut self, ctx: &egui::Context, c: Rgb) {
        if let Some((table, rows, cols, _)) = self.cell_selection() {
            self.session.set_cell_fill(table, &rows, &cols, Some(c));
        }
        ctx.data_mut(|m| {
            let v = m.get_temp_mut_or_default::<Vec<Rgb>>(egui::Id::unique(RECENT));
            v.retain(|x| *x != c);
            v.insert(0, c);
            v.truncate(8);
        });
    }

    pub(crate) fn apply_borders(&mut self, d: &BordersDraft) {
        let pen = Edge { color: Rgb::parse(&d.color).unwrap_or(d.pen.color), ..d.pen };
        self.session.pen = pen;
        if let Some((table, rows, cols, _)) = self.cell_selection() {
            self.session.set_cell_borders(table, &rows, &cols, d.set, pen);
        }
    }

    /// The Borders and Fill colour dialogs. Returns the dialog to keep open.
    pub(crate) fn cells_dialog(&mut self, ctx: &egui::Context, dialog: Dialog) -> Option<Dialog> {
        let (mut apply, mut close) = (false, false);
        match dialog {
            Dialog::Borders(mut d) => {
                let problem = Rgb::parse(&d.color).is_none().then(|| "Colour is six hex digits, such as 1F3864.".to_string());
                crate::modal::show(ctx, "borders", "Borders", |ui| {
                    borders_form(ui, &mut d);
                    crate::dialogs::ok_cancel(ui, problem, &mut apply, &mut close);
                });
                if apply {
                    self.apply_borders(&d);
                }
                (!close).then_some(Dialog::Borders(d))
            }
            Dialog::Fill(mut d) => {
                let recent = ctx.data(|m| m.get_temp::<Vec<Rgb>>(egui::Id::unique(RECENT))).unwrap_or_default();
                let mut picked = None;
                crate::modal::show(ctx, "fill", "Fill colour", |ui| {
                    picked = fill_form(ui, &mut d, &recent);
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                });
                if let Some(c) = picked {
                    self.apply_fill(ctx, c);
                    return None;
                }
                (!close).then_some(Dialog::Fill(d))
            }
            other => Some(other),
        }
    }
}
