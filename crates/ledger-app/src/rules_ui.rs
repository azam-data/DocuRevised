//! Table Design > Conditional format (P11-S7).

use eframe::egui::{self, Button, ComboBox, Ui};
use ledger_model::{ColId, Rgb, RowId, TableId};

use crate::app::LedgerApp;
use crate::dialogs::Dialog;
use crate::session::TestKind;

const TESTS: [(TestKind, &str); 4] = [
    (TestKind::Negative, "Is negative"),
    (TestKind::Above, "Is above"),
    (TestKind::Below, "Is below"),
    (TestKind::Between, "Is between"),
];

/// Name, text colour, fill colour.
const LOOKS: [(&str, Option<Rgb>, Option<Rgb>); 5] = [
    ("Red text", Some(Rgb(0xC0, 0x00, 0x00)), None),
    ("Green text", Some(Rgb(0x00, 0x70, 0x30)), None),
    ("Red fill", None, Some(Rgb(0xF8, 0xCB, 0xCB))),
    ("Amber fill", None, Some(Rgb(0xFF, 0xE5, 0x99))),
    ("Green fill", None, Some(Rgb(0xCD, 0xEB, 0xC5))),
];

#[derive(Debug, Clone, Default)]
pub(crate) struct RulesDraft {
    table: Option<TableId>,
    rows: Vec<RowId>,
    cols: Vec<ColId>,
    kind: TestKind,
    limits: [String; 2],
    look: usize,
}

#[derive(Default)]
struct Ask {
    add: bool,
    delete: Option<usize>,
}

fn form(ui: &mut Ui, d: &mut RulesDraft, rules: &[(usize, String)]) -> Ask {
    let mut ask = Ask::default();
    let name = |k: TestKind| TESTS.iter().find(|t| t.0 == k).map_or("", |t| t.1);
    ui.horizontal(|ui| {
        let label = ui.label("Cell value");
        ComboBox::from_id_salt("rule-test")
            .selected_text(name(d.kind))
            .show_ui(ui, |ui| {
                for (k, n) in TESTS {
                    ui.selectable_value(&mut d.kind, k, n);
                }
            })
            .response
            .labelled_by(label.id);
    });
    let limits = match d.kind {
        TestKind::Negative => 0,
        TestKind::Between => 2,
        _ => 1,
    };
    for (i, title) in ["Limit", "And"].into_iter().take(limits).enumerate() {
        ui.horizontal(|ui| {
            let label = ui.label(title);
            ui.add(egui::TextEdit::singleline(&mut d.limits[i]).desired_width(140.0).hint_text("100 or B2"))
                .labelled_by(label.id);
        });
    }
    ui.horizontal(|ui| {
        let label = ui.label("Show as");
        ComboBox::from_id_salt("rule-look")
            .selected_text(LOOKS[d.look].0)
            .show_ui(ui, |ui| {
                for (i, l) in LOOKS.iter().enumerate() {
                    ui.selectable_value(&mut d.look, i, l.0);
                }
            })
            .response
            .labelled_by(label.id);
    });
    ask.add = ui.add_enabled(d.table.is_some(), Button::new("Add rule")).clicked();
    ui.separator();
    for (i, text) in rules {
        ui.horizontal(|ui| {
            ui.label(text);
            if ui.button("Delete").clicked() {
                ask.delete = Some(*i);
            }
        });
    }
    if rules.is_empty() {
        ui.weak("No rules on this table yet.");
    }
    ask
}

impl LedgerApp {
    pub(crate) fn rules_draft(&self) -> RulesDraft {
        let cells = self.editor.grid.as_ref().and_then(|g| {
            let (rows, cols) = g.selected(self.session.doc.tables.get(&g.table)?);
            Some((g.table, rows, cols))
        });
        match cells {
            Some((table, rows, cols)) => RulesDraft { table: Some(table), rows, cols, ..Default::default() },
            None => RulesDraft::default(),
        }
    }

    pub(crate) fn rules_dialog(&mut self, ctx: &egui::Context, dialog: Dialog) -> Option<Dialog> {
        let Dialog::Rules(mut d) = dialog else { return Some(dialog) };
        let rules = d.table.map(|t| self.session.rules_of(t)).unwrap_or_default();
        let mut ask = Ask::default();
        let mut close = false;
        crate::modal::show(ctx, "rules", "Conditional format", |ui| {
            ask = form(ui, &mut d, &rules);
            close = ui.button("Close").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        if ask.add
            && let Some(table) = d.table
        {
            let (_, text, fill) = LOOKS[d.look];
            self.session.add_rule(table, &d.rows, &d.cols, d.kind, [&d.limits[0], &d.limits[1]], text, fill);
        }
        if let Some(i) = ask.delete {
            self.session.remove_rule(i);
        }
        (!close).then_some(Dialog::Rules(d))
    }
}
