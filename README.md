# DocuRevised

A Rust desktop document writer with live, Excel-like tables and charts inside the document (working name "Ledger").

Write a report as you would in Word, but every table is a spreadsheet: formulas, references to cells in other tables, and charts bound to table ranges. Change a number once and every dependent table, chart, inline value and printed page updates. Each table fits the page width on its own, so tables with different column counts sit cleanly on one page.

Status: MVP done (Phases 0 to 6): block editor with live page preview, computational tables with cross-table formulas, charts bound to tables, PDF, Word and Excel export. See [docs/SPEC.md](docs/SPEC.md) for the architecture and [docs/ROADMAP.md](docs/ROADMAP.md) for the plan from here. Work proceeds by session ids from the spec (for example P0-S1).

## Run it

```
cargo run -p ledger-app --release            # empty document
cargo run -p ledger-app --release -- --sample  # sample document with every block type
cargo run -p ledger-app --release -- report.ldg
```

## Portable download (no install, no admin)

Build it from GitHub: Actions > Portable build > Run workflow, choose Windows, macOS (Apple silicon) or Linux, then download the artifact. It holds one folder, `Ledger`, with a single `ledger` executable. Fonts and Typst assets are inside the executable, so the app needs no other files, installer, registry entry or system-wide setup. Unpack it anywhere, even a USB stick.

- **Windows (x64):** unzip, double-click `ledger.exe`. If SmartScreen warns, choose More info > Run anyway. The C runtime is linked in, so no Visual C++ package is needed.
  - If it will not start, look at `ledger-start.log` (how far start-up got, rewritten every start) and `ledger-crash.log` (errors and crashes) next to `ledger.exe`, or in `%TEMP%` if that folder is read-only. Errors also show in a message box.
  - Graphics: Ledger uses Direct3D 12 by default. If that crashes or is missing it switches to OpenGL and remembers it in `ledger-renderer.txt` (delete the file to try Direct3D again). To force one, put `glow` or `wgpu` in that file, or set `LEDGER_RENDERER=glow`; `WGPU_BACKEND=vulkan` (or `dx12`, `opengl`) picks wgpu's API.
- **macOS (Apple silicon):** unzip, then right-click `ledger` > Open > Open (needed once, because the app is not notarised). Or in Terminal: `xattr -d com.apple.quarantine ledger`, then `./ledger`. Neither needs admin rights.
- **Linux (x64):** `tar xzf Ledger-linux-x64-portable.tar.gz && ./Ledger/ledger`. Needs a desktop session with X11 or Wayland, an OpenGL/Vulkan driver and glibc 2.35 or newer. Open/save dialogs use the desktop portal.

Pull requests also run clippy and `cargo test` (CI workflow), and build the Windows release exe and start it once (`ledger --smoke-test` opens the window, paints and closes).

Writing keys: Enter starts a new paragraph, Ctrl+Enter inserts a page break, Ctrl+Alt+1 to 3 make a heading and Ctrl+Alt+0 a paragraph, Ctrl+B/I/U style text, Ctrl+L/E/R/J align, Alt+Shift+Up/Down move a block. Click a table, chart or page break to select it; Delete removes it.

On Linux the window needs `libxkbcommon-x11` and an OpenGL or Vulkan driver; file dialogs use the desktop portal. `cargo test --workspace` runs everything, including headless UI tests.
