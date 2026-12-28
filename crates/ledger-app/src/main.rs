// Release builds on Windows are GUI programs: no console window flashes up.
// Errors go to ledger-crash.log next to the executable and to a message box;
// ledger-start.log records how far each start got.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ExitCode;

use eframe::Renderer;
use ledger_app::{LedgerApp, NativePicker, Session, crash};

fn main() -> ExitCode {
    // `ledger --office-corpus <folder>` writes the files scripts/office_check.ps1 opens (P14-S1).
    let args: Vec<_> = std::env::args_os().skip(1).take(2).collect();
    if let [flag, folder] = args.as_slice()
        && flag == "--office-corpus"
    {
        return match ledger_app::office_corpus::write(std::path::Path::new(folder)) {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    let previous = crash::begin_start_log();
    crash::install_panic_hook();
    #[cfg(windows)]
    ledger_app::crash_win::install();
    let result = run(&previous);
    match result {
        Ok(()) => {
            crash::step("closed normally");
            ExitCode::SUCCESS
        }
        Err(error) => {
            crash::step(&format!("failed: {error}"));
            let log = crash::write_log(&format!("Ledger could not run:\n{error}"));
            eprintln!("Ledger could not run:\n{error}");
            crash::show_error(&crash::dialog_text(&error, log.as_deref()));
            ExitCode::FAILURE
        }
    }
}

fn start_session() -> Session {
    let mut session = Session::default();
    // `ledger <file.ldg>` opens a file at start-up; `ledger --sample` shows the sample document.
    // `--smoke-test` (CI) opens the window, paints two frames and closes.
    if matches!(std::env::args().nth(1).as_deref(), Some("--sample" | "--smoke-test")) {
        session = Session::with_document(ledger_model::sample::document());
    } else if let Some(path) = std::env::args_os().nth(1) {
        let path = std::path::PathBuf::from(path);
        if let Err(e) = session.open(&path) {
            session.notice = Some(ledger_app::session::Notice::Error(format!("Could not open: {e}")));
        }
    }
    session
}

/// The back ends to try, in order. `LEDGER_RENDERER` wins; then the remembered one;
/// if the previous start crashed while opening the window, the other back end goes
/// first and is remembered.
fn choose_renderers(previous_log: &str) -> Vec<Renderer> {
    if let Ok(forced) = std::env::var("LEDGER_RENDERER") {
        crash::step(&format!("LEDGER_RENDERER={forced}"));
        return crash::renderers(Some(&forced));
    }
    if let Some(crashed) = crash::crashed_renderer(previous_log) {
        let other = if crashed == Renderer::Wgpu { Renderer::Glow } else { Renderer::Wgpu };
        crash::step(&format!("previous start crashed while opening the window with {crashed:?}; using {other:?}"));
        crash::write_log(&format!("Previous start crashed while opening the window with {crashed:?}. Switched to {other:?}."));
        crash::remember_renderer(other);
        return crash::renderers(Some(&format!("{other:?}")));
    }
    let remembered = crash::remembered_renderer();
    if let Some(name) = &remembered {
        crash::step(&format!("remembered back end: {}", name.trim()));
    }
    crash::renderers(remembered.as_deref())
}

/// Open the window, trying each graphics back end in turn. A back end that fails
/// before the app is created (no adapter, driver refuses, panic in set-up) is
/// logged and the next one is tried; once the app has run, its result is final.
fn run(previous_log: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    ledger_app::macos::watch_open_events();
    let session = catch_unwind(start_session).map_err(|p| crash::last_panic().unwrap_or_else(|| crash::panic_message(&*p)))?;
    crash::step("document ready");
    let title = session.window_title();
    let session = Cell::new(Some(session));
    let renderers = choose_renderers(previous_log);
    let first = renderers[0];
    let mut failures = Vec::new();
    for renderer in renderers {
        let options = eframe::NativeOptions {
            renderer,
            viewport: eframe::egui::ViewportBuilder::default()
                .with_title(title.clone())
                // Matches packaging/linux/ledger.desktop (Wayland and X11).
                .with_app_id("ledger")
                .with_inner_size([1000.0, 800.0])
                .with_min_inner_size([480.0, 320.0]),
            ..Default::default()
        };
        #[cfg(windows)]
        let options = direct3d_only(options);
        crash::step(&format!("{}{renderer:?}", crash::OPENING));
        crash::set_opening(Some(renderer));
        let attempt = catch_unwind(AssertUnwindSafe(|| {
            eframe::run_native(
                "Ledger",
                options,
                Box::new(|cc| {
                    crash::step("window created");
                    if renderer != first {
                        crash::remember_renderer(renderer);
                    }
                    let s = session.take().unwrap_or_default();
                    let mut app = LedgerApp::new(s, Box::new(NativePicker));
                    // The page is where the document is edited; View > Classic block column goes back.
                    app.set_page_mode(true);
                    // Not for --smoke-test (CI): it must not touch the profile folder.
                    if std::env::args().nth(1).as_deref() != Some("--smoke-test")
                        && let Some(profile) = ledger_app::recovery::profile_dir()
                    {
                        app.enable_autosave(&profile);
                    }
                    #[cfg(target_os = "macos")]
                    ledger_app::macos::install_menu(&cc.egui_ctx);
                    cc.egui_ctx.request_repaint();
                    let smoke = std::env::args().nth(1).as_deref() == Some("--smoke-test");
                    Ok(Box::new(Started { app, frames: 0, smoke }))
                }),
            )
        }));
        crash::set_opening(None);
        let error = match attempt {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(e)) => e.to_string(),
            Err(p) => crash::last_panic().unwrap_or_else(|| crash::panic_message(&*p)),
        };
        // The creator took the session: the app ran, so do not open a second window.
        let app_started = peek(&session, |s| s.is_none());
        crash::step(&format!("{renderer:?} failed: {error}"));
        failures.push(format!("{renderer:?}: {error}"));
        if app_started {
            break;
        }
        crash::write_log(&format!("Graphics back end {renderer:?} failed to start: {error}"));
    }
    Err(failures.join("\n"))
}

/// On Windows, wgpu uses Direct3D 12 only, unless `WGPU_BACKEND` says otherwise.
/// By default wgpu also starts Vulkan, and some Intel Vulkan drivers crash the
/// process (access violation) while wgpu lists adapters; Direct3D 12 is the
/// native API and works there. If it is missing, the OpenGL back end follows.
#[cfg(windows)]
fn direct3d_only(mut options: eframe::NativeOptions) -> eframe::NativeOptions {
    use eframe::egui_wgpu::{WgpuSetup, wgpu};
    if std::env::var_os("WGPU_BACKEND").is_none()
        && let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup
    {
        setup.instance_descriptor.backends = wgpu::Backends::DX12;
    }
    options
}

fn peek<R>(cell: &Cell<Option<Session>>, f: impl FnOnce(Option<&Session>) -> R) -> R {
    let value = cell.take();
    let result = f(value.as_ref());
    cell.set(value);
    result
}

/// The app, plus a note in the start-up log once the second frame starts (so the
/// first one was painted).
struct Started {
    app: LedgerApp,
    frames: u32,
    smoke: bool,
}

impl eframe::App for Started {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, frame: &mut eframe::Frame) {
        if self.frames < 2 {
            self.frames += 1;
            if self.frames == 2 {
                crash::set_opening(None);
                crash::step(crash::RUNNING);
                if self.smoke {
                    ui.ctx().send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                }
            } else {
                ui.ctx().request_repaint();
            }
        }
        #[cfg(target_os = "macos")]
        ledger_app::macos::deliver(&mut self.app, ui.ctx());
        self.app.ui(ui, frame);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.shutdown();
    }
}
