// Windows gives the main thread a 1 MB stack (Linux and macOS: 8 MB). PDF export
// compiles Typst on the main thread, and Typst recurses deeply, so ask for 8 MB.
fn main() {
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if windows_msvc {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
}
