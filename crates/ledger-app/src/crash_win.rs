//! Windows only: catch crashes that are not Rust panics (an access violation in a
//! graphics driver, for example), which would otherwise end the process silently.
//! The exception code, address and the DLL it happened in go to the crash log and
//! the start-up log, then a message box says where the log is.

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

/// End the process here, without Windows Error Reporting's own dialog.
const EXCEPTION_EXECUTE_HANDLER: i32 = 1;

pub fn install() {
    // SAFETY: registers a plain function pointer; no state is shared.
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
    }
}

/// The DLL or EXE that contains `address`, if Windows knows it.
fn module_of(address: *const core::ffi::c_void) -> String {
    let mut module: HMODULE = std::ptr::null_mut();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: `address` is only used as a lookup key; the buffer outlives the call.
    unsafe {
        if GetModuleHandleExW(flags, address as *const u16, &mut module) == 0 {
            return "unknown module".to_string();
        }
        let mut buf = [0u16; 520];
        let len = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) as usize;
        String::from_utf16_lossy(&buf[..len.min(buf.len())])
    }
}

fn describe(code: u32) -> &'static str {
    match code {
        0xC000_0005 => "access violation",
        0xC000_001D => "illegal instruction",
        0xC000_00FD => "stack overflow",
        0xC000_0094 => "integer divide by zero",
        0xC000_0409 => "stack buffer overrun / fail-fast",
        0xC000_0135 => "DLL not found",
        0xC000_0139 => "entry point not found",
        0x8000_0003 => "breakpoint",
        _ => "native exception",
    }
}

unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows passes valid pointers to the filter; both are checked for null.
    let (code, address) = unsafe {
        match info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) {
            Some(record) => (record.ExceptionCode as u32, record.ExceptionAddress as *const core::ffi::c_void),
            None => (0, std::ptr::null()),
        }
    };
    let module = if address.is_null() { "unknown module".to_string() } else { module_of(address) };
    let text = format!("native crash: 0x{code:08X} ({}) at {address:?} in {module}", describe(code));
    crate::crash::step(&text);
    let wgpu_opening = crate::crash::OPENING_WITH.load(std::sync::atomic::Ordering::SeqCst) == 1;
    let log = crate::crash::write_log(&format!("{text}\n{}", std::backtrace::Backtrace::force_capture()));
    // wgpu crashed the process while opening the window (a driver fault): remember
    // OpenGL and start again with it, quietly. The new process has LEDGER_RENDERER
    // set, so it cannot loop back here.
    if wgpu_opening && std::env::var_os("LEDGER_RENDERER").is_none() {
        crate::crash::remember_renderer(eframe::Renderer::Glow);
        crate::crash::step("restarting with Glow");
        let restarted = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe).args(std::env::args_os().skip(1)).env("LEDGER_RENDERER", "glow").spawn()
        });
        if restarted.is_ok() {
            return EXCEPTION_EXECUTE_HANDLER;
        }
    }
    let message = crate::crash::dialog_text(&text, log.as_deref());
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (message, title) = (wide(&message), wide("Ledger"));
    // SAFETY: both strings are NUL-terminated and live until the call returns.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
    }
    EXCEPTION_EXECUTE_HANDLER
}
