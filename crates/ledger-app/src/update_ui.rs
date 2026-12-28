//! File > Help (P17-S2): check for updates, now or at start, and copy the crash
//! report. The check runs on its own thread.

use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui;

use crate::app::LedgerApp;
use crate::dialogs::Dialog;
use crate::session::Notice;
use crate::update::{self, Release, Settings, Web};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpCmd {
    Check,
    AtStart,
    CrashReport,
}

pub(crate) struct Offer(pub(crate) Release);

enum Answer {
    Checked { asked: bool, result: Result<Option<Release>, String> },
    Installed(Result<String, String>),
}

#[derive(Default)]
pub(crate) struct Updates {
    settings: Settings,
    answer: Option<Receiver<Answer>>,
    /// Found, and waiting until no dialog is open.
    found: Option<Release>,
}

impl Updates {
    pub(crate) fn at_start(&self) -> bool {
        self.settings.at_start
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl LedgerApp {
    pub(crate) fn start_updates(&mut self, profile: &Path) {
        if let Ok(exe) = std::env::current_exe() {
            update::remove_old(&exe);
        }
        self.updates.settings = Settings::load(profile);
        if self.updates.settings.due(now()) {
            self.check_updates(None, false);
        }
    }

    fn background(&mut self, ctx: Option<&egui::Context>, work: impl FnOnce() -> Answer + Send + 'static) {
        let (send, receive) = channel();
        self.updates.answer = Some(receive);
        let ctx = ctx.cloned();
        std::thread::spawn(move || {
            let _ = send.send(work());
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
    }

    fn check_updates(&mut self, ctx: Option<&egui::Context>, asked: bool) {
        if self.updates.answer.is_some() {
            return;
        }
        self.updates.settings.last = now();
        self.updates.settings.store();
        self.background(ctx, move || Answer::Checked { asked, result: update::check(&Web, VERSION) });
    }

    pub(crate) fn help_command(&mut self, ctx: &egui::Context, cmd: HelpCmd) {
        match cmd {
            HelpCmd::Check => {
                self.session.notice = Some(Notice::Info("Checking for updates…".into()));
                self.check_updates(Some(ctx), true);
            }
            HelpCmd::AtStart => {
                self.updates.settings.at_start = !self.updates.settings.at_start;
                self.updates.settings.store();
            }
            HelpCmd::CrashReport => {
                let read = |name| std::fs::read_to_string(crate::crash::file_path(name)).unwrap_or_default();
                let report = format!(
                    "Ledger {VERSION} on {} {}\n\n--- start log ---\n{}\n--- crash log ---\n{}",
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                    read(crate::crash::START_LOG_NAME),
                    read(crate::crash::LOG_NAME)
                );
                ctx.copy_text(report);
                self.session.notice = Some(Notice::Info("Crash report copied. Nothing was sent.".into()));
            }
        }
    }

    pub(crate) fn poll_updates(&mut self) {
        if let Some(Ok(answer)) = self.updates.answer.as_ref().map(|r| r.try_recv()) {
            self.updates.answer = None;
            match answer {
                Answer::Checked { result: Ok(Some(release)), .. } => self.updates.found = Some(release),
                Answer::Checked { asked: true, result: Ok(None) } => {
                    self.session.notice = Some(Notice::Info(format!("Ledger {VERSION} is the newest version.")))
                }
                Answer::Checked { asked: true, result: Err(e) } => {
                    self.session.notice = Some(Notice::Error(format!("Could not check for updates: {e}")))
                }
                // A check at start says nothing when there is nothing to say.
                Answer::Checked { .. } => {}
                Answer::Installed(Ok(version)) => {
                    self.session.notice =
                        Some(Notice::Info(format!("Ledger {version} is in place. Close and start Ledger to use it.")))
                }
                Answer::Installed(Err(e)) => self.session.notice = Some(Notice::Error(format!("Not updated: {e}"))),
            }
        }
        if self.dialog.is_none()
            && let Some(release) = self.updates.found.take()
        {
            self.dialog = Some(Dialog::Update(Offer(release)));
        }
    }

    pub(crate) fn update_dialog(&mut self, ctx: &egui::Context, offer: Offer) -> Option<Dialog> {
        let release = &offer.0;
        let exe = std::env::current_exe().ok().filter(|e| update::can_replace(e) && release.has_download());
        let (mut install, mut page, mut close) = (false, false, false);
        crate::modal::show(ctx, "update", &format!("Version {} is available", release.version), |ui| {
            ui.label(format!("You have {VERSION}."));
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| ui.label(&release.notes));
            ui.horizontal(|ui| {
                if exe.is_some() {
                    install = ui.button("Download and replace").clicked();
                }
                page = ui.button("Open download page").clicked();
                close = ui.button("Later").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
        });
        if page {
            ctx.open_url(egui::OpenUrl::new_tab(&release.page));
        }
        if install && let Some(exe) = exe {
            let release = release.clone();
            self.session.notice = Some(Notice::Info("Downloading the update…".into()));
            self.background(Some(ctx), move || {
                Answer::Installed(update::install(&Web, &release, &exe).map(|()| release.version))
            });
            return None;
        }
        (!(page || close)).then_some(Dialog::Update(offer))
    }
}
