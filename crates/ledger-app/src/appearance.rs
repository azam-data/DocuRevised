//! How the interface looks (P16-S1): its size and a high-contrast theme. Kept
//! in `appearance.txt` in the profile folder. The document and the PDF are not
//! affected.

use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Stroke, Theme, Visuals};

use crate::app::LedgerApp;

const FILE: &str = "appearance.txt";
const SIZES: [f32; 6] = [0.9, 1.0, 1.15, 1.3, 1.5, 1.75];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookCmd {
    Larger,
    Smaller,
    DefaultSize,
    HighContrast,
}

#[derive(Debug)]
pub struct Appearance {
    file: Option<PathBuf>,
    pub scale: f32,
    pub high_contrast: bool,
    /// Not yet given to egui.
    pending: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self { file: None, scale: 1.0, high_contrast: false, pending: false }
    }
}

impl Appearance {
    pub fn load(profile: &Path) -> Self {
        let file = profile.join(FILE);
        let text = fs::read_to_string(&file).unwrap_or_default();
        let mut a = Self::default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("scale", v)) => {
                    a.scale = v.parse().ok().filter(|s| (SIZES[0]..=SIZES[5]).contains(s)).unwrap_or(1.0)
                }
                Some(("high_contrast", v)) => a.high_contrast = v == "true",
                _ => {}
            }
        }
        a.pending = !text.is_empty();
        a.file = Some(file);
        a
    }

    pub fn run(&mut self, cmd: LookCmd) {
        match cmd {
            LookCmd::Larger => self.scale = SIZES.into_iter().find(|s| *s > self.scale + 0.01).unwrap_or(SIZES[5]),
            LookCmd::Smaller => {
                self.scale = SIZES.into_iter().rev().find(|s| *s < self.scale - 0.01).unwrap_or(SIZES[0])
            }
            LookCmd::DefaultSize => self.scale = 1.0,
            LookCmd::HighContrast => self.high_contrast = !self.high_contrast,
        }
        self.pending = true;
        if let Some(file) = &self.file {
            let _ = file.parent().map(fs::create_dir_all);
            let _ = fs::write(file, format!("scale={}\nhigh_contrast={}\n", self.scale, self.high_contrast));
        }
    }

    /// Give a change to egui.
    pub fn apply(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.pending) {
            return;
        }
        ctx.set_zoom_factor(self.scale);
        for theme in [Theme::Dark, Theme::Light] {
            let dark = theme == Theme::Dark;
            let mut v = if dark { Visuals::dark() } else { Visuals::light() };
            if self.high_contrast {
                high_contrast(&mut v, dark);
            }
            ctx.set_visuals_of(theme, v);
        }
    }
}

/// Black on white (or white on black), a visible edge on every control and a
/// thick focus ring.
fn high_contrast(v: &mut Visuals, dark: bool) {
    let (fg, bg, mark) = if dark {
        (Color32::WHITE, Color32::BLACK, Color32::from_rgb(255, 215, 0))
    } else {
        (Color32::BLACK, Color32::WHITE, Color32::from_rgb(0, 60, 200))
    };
    v.override_text_color = Some(fg);
    v.weak_text_color = Some(fg);
    v.panel_fill = bg;
    v.window_fill = bg;
    v.extreme_bg_color = bg;
    v.window_stroke = Stroke::new(2.0, fg);
    v.selection.bg_fill = mark;
    v.selection.stroke = Stroke::new(2.0, bg);
    v.hyperlink_color = mark;
    let w = &mut v.widgets;
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.bg_stroke = Stroke::new(1.0, fg);
        s.fg_stroke = Stroke::new(1.5, fg);
        s.bg_fill = bg;
        s.weak_bg_fill = bg;
    }
    w.hovered.bg_stroke = Stroke::new(2.0, mark);
    w.active.bg_stroke = Stroke::new(3.0, mark);
}

impl LedgerApp {
    pub fn appearance(&self) -> &Appearance {
        &self.look
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_step_stop_and_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Appearance::load(dir.path());
        for _ in 0..10 {
            a.run(LookCmd::Larger);
        }
        assert_eq!(a.scale, 1.75);
        a.run(LookCmd::Smaller);
        a.run(LookCmd::HighContrast);
        let b = Appearance::load(dir.path());
        assert_eq!((b.scale, b.high_contrast), (1.5, true));
        a.run(LookCmd::DefaultSize);
        assert_eq!(a.scale, 1.0);
        fs::write(dir.path().join(FILE), "scale=99\nnonsense").unwrap();
        assert_eq!(Appearance::load(dir.path()).scale, 1.0);
    }
}
