//! The "Recover unsaved changes?" dialog shown at start-up (P7-S1).

use eframe::egui;

use crate::recovery::{self, Found};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Open the recovered document in place of the file it came from.
    Restore,
    /// Open it as a new unsaved document and leave the file as it is.
    KeepBoth,
    Discard,
    /// Close the dialog; the recovery file stays for the next start.
    Later,
}

pub(crate) fn show(ctx: &egui::Context, found: &Found, more: usize) -> Option<Choice> {
    let mut choice = None;
    crate::modal::show(ctx, "recovery", "Recover unsaved changes?", |ui| {
        ui.label("Ledger closed before these changes were saved:");
        let name = match &found.meta.original {
            Some(p) => p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            None => format!("{} (never saved)", found.meta.title),
        };
        ui.strong(name);
        ui.label(format!("Recovered version from {}", recovery::describe(&found.meta)));
        if let Some(p) = &found.meta.original {
            ui.label(p.display().to_string());
        }
        ui.add_space(4.0);
        ui.label("Restore replaces the file's content when you save. Keep both opens the recovered version as a new document and leaves the file alone.");
        if more > 0 {
            ui.label(format!("{more} more recovered document(s) will be offered next time."));
        }
        ui.horizontal(|ui| {
            if ui.button("Restore").clicked() {
                choice = Some(Choice::Restore);
            }
            if ui.button("Keep both").clicked() {
                choice = Some(Choice::KeepBoth);
            }
            if ui.button("Discard").clicked() {
                choice = Some(Choice::Discard);
            }
            if ui.button("Decide later").clicked() {
                choice = Some(Choice::Later);
            }
        });
    });
    choice
}
