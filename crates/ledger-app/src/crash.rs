//! Start-up and crash reporting for the desktop executable.
//!
//! The release build on Windows has no console, so a panic or a failed start would
//! otherwise vanish without a trace. Every panic is appended to `ledger-crash.log`
//! next to the executable (portable: no registry, no admin rights; falls back to the
//! temp folder when that folder is read-only), and `main` shows the final error in a
//! native message box.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

pub const LOG_NAME: &str = "ledger-crash.log";
/// Rewritten on every start: one line per start-up step, so a silent exit shows
/// how far start-up got.
pub const START_LOG_NAME: &str = "ledger-start.log";
/// Remembered graphics back end ("glow" or "wgpu"); delete the file to retry the default.
pub const RENDERER_NAME: &str = "ledger-renderer.txt";

/// The last panic seen, as "message (at file:line)", for the error dialog.
static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);

/// The folder for Ledger's own files: the executable's folder if it is writable,
/// otherwise the temp folder. Decided once, by appending to the start-up log.
pub fn app_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
        // Inside a macOS app bundle or a Linux AppImage nothing is written next to the program.
        let packaged = exe_dir.as_ref().is_some_and(|d| d.ends_with("Contents/MacOS")) || std::env::var_os("APPIMAGE").is_some();
        if packaged
            && let Some(dir) = crate::recovery::profile_dir()
            && std::fs::create_dir_all(&dir).is_ok()
        {
            return dir;
        }
        match exe_dir {
            Some(dir) if OpenOptions::new().create(true).append(true).open(dir.join(START_LOG_NAME)).is_ok() => dir,
            _ => std::env::temp_dir(),
        }
    })
}

pub fn file_path(name: &str) -> PathBuf {
    app_dir().join(name)
}

/// Which back end is opening the window and has not painted yet (0: none,
/// 1: wgpu, 2: glow). The native crash handler restarts with OpenGL when wgpu
/// crashes the process at this point.
pub static OPENING_WITH: AtomicU8 = AtomicU8::new(0);

pub fn set_opening(renderer: Option<eframe::Renderer>) {
    let v = match renderer {
        None => 0,
        Some(eframe::Renderer::Wgpu) => 1,
        Some(eframe::Renderer::Glow) => 2,
    };
    OPENING_WITH.store(v, Ordering::SeqCst);
}

pub fn log_path() -> PathBuf {
    file_path(LOG_NAME)
}

fn stamp() -> String {
    chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).format("%Y-%m-%d %H:%M:%S%.3f UTC").to_string()
}

/// Start a fresh start-up log and return what the previous start wrote.
pub fn begin_start_log() -> String {
    let path = file_path(START_LOG_NAME);
    let previous = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::write(&path, "");
    step(&format!("start: Ledger {} {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
    previous
}

/// Append one start-up step to the start-up log.
pub fn step(text: &str) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(file_path(START_LOG_NAME)) {
        let _ = writeln!(file, "{}  {text}", stamp());
        let _ = file.flush();
    }
}

pub const OPENING: &str = "opening window with ";
pub const RUNNING: &str = "running";

/// If the previous start died while opening the window with a back end (the log
/// ends at that step), that back end crashed the process: return it.
pub fn crashed_renderer(previous_log: &str) -> Option<eframe::Renderer> {
    let last = previous_log.lines().rev().find(|l| !l.trim().is_empty())?;
    let name = last.split_once(OPENING)?.1.trim();
    parse_renderer(name)
}

fn parse_renderer(name: &str) -> Option<eframe::Renderer> {
    match name.trim().to_ascii_lowercase().as_str() {
        "glow" | "opengl" | "gl" => Some(eframe::Renderer::Glow),
        "wgpu" => Some(eframe::Renderer::Wgpu),
        _ => None,
    }
}

/// The remembered back end, if any.
pub fn remembered_renderer() -> Option<String> {
    std::fs::read_to_string(file_path(RENDERER_NAME)).ok().filter(|s| !s.trim().is_empty())
}

pub fn remember_renderer(renderer: eframe::Renderer) {
    let name = match renderer {
        eframe::Renderer::Glow => "glow",
        eframe::Renderer::Wgpu => "wgpu",
    };
    let _ = std::fs::write(file_path(RENDERER_NAME), name);
}

/// Append a dated entry to the crash log. Returns where it went, or `None` if
/// nothing could be written.
pub fn write_log(text: &str) -> Option<PathBuf> {
    write_log_to(log_path(), text)
}

fn write_log_to(path: PathBuf, text: &str) -> Option<PathBuf> {
    let mut file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
    let header = format!("==== {}  Ledger {}  {} {}\n", stamp(), env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    file.write_all(header.as_bytes()).ok()?;
    file.write_all(text.as_bytes()).ok()?;
    file.write_all(b"\n\n").ok()?;
    Some(path)
}

/// Log every panic (any thread) with a backtrace, and remember the last one.
/// The default hook still runs, so a console, when there is one, shows it too.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = panic_message(info.payload());
        let place = info.location().map(|l| format!(" (at {}:{})", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let backtrace = std::backtrace::Backtrace::force_capture();
        write_log(&format!("panic in thread '{thread}': {message}{place}\n{backtrace}"));
        if let Ok(mut last) = LAST_PANIC.lock() {
            *last = Some(format!("{message}{place}"));
        }
        default(info);
    }));
}

/// The last panic message recorded by the hook.
pub fn last_panic() -> Option<String> {
    LAST_PANIC.lock().ok().and_then(|l| l.clone())
}

pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Graphics back ends to try, in order: the chosen one first (`LEDGER_RENDERER`
/// or the remembered one), then the other; by default wgpu, then OpenGL.
pub fn renderers(choice: Option<&str>) -> Vec<eframe::Renderer> {
    use eframe::Renderer::{Glow, Wgpu};
    match choice.and_then(parse_renderer) {
        Some(Glow) => vec![Glow, Wgpu],
        _ => vec![Wgpu, Glow],
    }
}

/// Text for the error dialog when the app could not start or stopped with an error.
pub fn dialog_text(error: &str, log: Option<&std::path::Path>) -> String {
    let mut text = format!("Ledger stopped because of an error:\n\n{error}");
    match log {
        Some(path) => text.push_str(&format!("\n\nDetails were saved to:\n{}", path.display())),
        None => text.push_str("\n\nThe details could not be saved to a log file."),
    }
    text
}

/// Show a native error message box. Blocks until the user closes it.
pub fn show_error(text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Ledger")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::Renderer::{Glow, Wgpu};

    #[test]
    fn renderer_order() {
        assert_eq!(renderers(None), vec![Wgpu, Glow]);
        assert_eq!(renderers(Some(" GLOW\n")), vec![Glow, Wgpu]);
        assert_eq!(renderers(Some("wgpu")), vec![Wgpu, Glow]);
        assert_eq!(renderers(Some("other")), vec![Wgpu, Glow]);
    }

    #[test]
    fn crash_while_opening_is_detected() {
        let log = "t  start: Ledger\nt  session ready\nt  opening window with Wgpu\n";
        assert_eq!(crashed_renderer(log), Some(Wgpu));
        assert_eq!(crashed_renderer(&format!("{log}t  window created\nt  running\n")), None);
        assert_eq!(crashed_renderer(""), None);
        assert_eq!(crashed_renderer("t  opening window with Glow"), Some(Glow));
    }

    #[test]
    fn log_appends_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOG_NAME);
        write_log_to(path.clone(), "first").unwrap();
        write_log_to(path.clone(), "second").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("==== ").count(), 2);
        assert!(text.contains("first") && text.contains("second"));
    }

    #[test]
    fn panic_payloads() {
        assert_eq!(panic_message(&"boom"), "boom");
        assert_eq!(panic_message(&String::from("bang")), "bang");
        assert_eq!(panic_message(&3_u8), "unknown panic");
    }

    #[test]
    fn dialog_names_the_log() {
        let text = dialog_text("no adapter", Some(std::path::Path::new("C:/Ledger/ledger-crash.log")));
        assert!(text.contains("no adapter") && text.contains("ledger-crash.log"));
    }
}
