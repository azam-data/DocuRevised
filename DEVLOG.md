# Dev log

Newest first. One entry per session.

## 2026-11-30 · P2-S1 Grid editor

**Result: tables are edited in place as a grid. All P2-S1 items pass; 11 new tests in `ledger-app/tests/tables.rs` (8 session, 3 kittest).**

| Item | Result |
| --- | --- |
| Insert presentation or computational table (name, rows, columns, header rows) | Pass. Insert > Table… dialog; name checked live (valid, unique ignoring case) |
| Cell selection, keyboard and mouse | Pass. Click, Shift+arrows; arrows, Tab, Shift+Tab; arrows leave the table at its edges; Escape selects the whole table (Delete removes it), F2 goes back |
| Edit cells | Pass. Typing replaces, Enter/F2 edits; Enter, Tab, up/down store and move; Escape cancels; Delete clears a range in one step |
| Insert/delete rows and columns, header rows | Pass. Table menu; a table keeps one row and column; deleting a header row lowers the count |
| Convert presentation ↔ computational | Pass. Table properties… (rename, header rows, kind) is one undo step; to presentation warns and keeps content as text |

**Findings**: computational cells read `=…` as formula, numbers with digit-group commas, TRUE/FALSE, ISO dates; presentation cells are always text. `dialogs.rs` was split out of `app.rs` (726 → 650 lines); session table operations live in `table_edit.rs`. egui labels expose their text as the accesskit *value*, not label.

## 2026-11-26 · P1-S2 App shell

**Result: the Ledger window opens, saves and reopens documents, has a page setup dialog, and shows the document in a column exactly as wide as the page's text area. All P1-S2 acceptance items pass.**

Run it with `cargo run -p ledger-app --release -- --sample`.

| Acceptance item | Result |
| --- | --- |
| eframe window and menu (New, Open, Save, Save As, Export PDF placeholder) | Pass. File, Edit, Format and View menus with keyboard shortcuts (Ctrl+N, O, S, Shift+S, Z, Y, Shift+Z, plus, minus, 0). Export PDF is shown greyed out with a note that it comes in Phase 4. File > Open sample document loads the dummy sample. |
| Page setup dialog (A4 or Letter, orientation, margins) | Pass. Changes apply as one undoable step. Margins that leave less than 50 mm of text either way are refused, with a message in the dialog. |
| Editor column sized to the text width at 100% zoom | Pass. 96 pixels per inch, so A4 with 20 mm margins gives 170 mm, about 642.5 pixels. The paper strip around it shows the margins. |
| Zoom control | Pass. Steps from 50% to 300%, from the View menu, the status bar or Ctrl plus and minus. egui's own interface zoom is turned off so these keys zoom the document only. |

**Also in this session**

- Unsaved changes are tracked against the last saved document, so undoing back to it clears the `*` in the title. New, Open and closing the window ask Save, Don't save or Cancel when there are unsaved changes.
- A file from a newer version opens read-only: Page setup is disabled and Save asks for a new name. A damaged file that opened from its backup is marked unsaved so the next save repairs it. Both show a message in the status bar.
- The document view is read-only for now: headings, paragraphs with inline fields shown as `[value]`, tables as plain grids showing what was typed (formulas as text), chart placeholders and page breaks. Writing comes in P1-S3, the grid editor in P2-S1.
- `PageSetup` gained `page_size_mm`, `text_width_mm`, `text_height_mm` and `is_valid` in `ledger-model`.

**Findings**

1. **egui 0.37, not 0.29.** 0.37 is current and comes with `egui_kittest`, which draws the real app headless and clicks through its menus and dialogs by their accessible names. The UI tests use it. Logged as a deviation.
2. **The default egui font has no bold face.** Bold runs and headings show at the right size but not bold. P4-S1 already plans to bundle a sans font for charts and PDF; the editor should load the same font so screen and page match.
3. **Linux needs `libxkbcommon-x11` and a GL or Vulkan driver** to open the window; they were missing on the cloud build machine and were installed to take the screenshot. Windows needs nothing extra.

Tests: 19 new (session 8, UI 9, model 1, file names 1); 45 in the workspace, all pass. `cargo clippy --workspace --all-targets -- -D warnings` is clean.

## 2026-11-26 · P1-S1 Model and file format

**Result: the document model, undo and redo, and the `.ldg` file format with safe saving are in place. All P1-S1 acceptance items pass.**

New crates:

- **`ledger-model`**: documents made of blocks (paragraph, heading, table, chart, page break), tables with permanent row, column and table ids (D4), and presentation or computational table kinds. Cells store what the user typed (number, text, date, formula and so on), never calculated values. Every change is a `Command`; applying one returns its inverse, which is how `History` does undo and redo. Table names must start with a letter, use letters, digits and `_`, and be unique ignoring case. `sample::document()` builds a small document with made-up numbers.
- **`ledger-io`**: the `.ldg` file is a zip holding `manifest.json`, `document.json`, and one `tables/<id>.json` and `charts/<id>.json` per table and chart. Saving writes a temporary file and syncs it, copies the previous good file to `<name>.ldg.bak`, then renames the temporary file over the original. Opening a damaged file falls back to the `.bak`. A file written by a newer version opens read-only and is never saved over; a file that needs a newer reader is refused with a clear message. The migration list is empty until format 2.

| Acceptance item | Result |
| --- | --- |
| Round trip of every block type | Pass. The sample has all five block types plus an inline field; JSON and `.ldg` round trips are equal. |
| Undo of 100 random edits returns the original document | Pass for 4 seeds, and redo returns the edited document. Invalid random edits are checked to leave the document unchanged. |
| A save killed part way leaves an openable file (finish-line test 7) | Pass. A test stops the save at three points; another starts a real process saving a 1,000-row document in a loop and kills it 12 times at different moments. The file opens every time, at least one finished save is seen, and the next normal save removes leftover temporary files. |
| A file from a newer version opens read-only and is never overwritten | Pass. The file's bytes are unchanged after the refused save. |

**Notes**

- A row inserted above a cell moves it down but its id-keyed cell stays the same (test `row_insert_keeps_cells_on_their_ids`), which is what lets formulas follow their data in P3-S3.
- Table blocks are only added and removed together with their table (`AddTable`, `RemoveTable`), so a block can never point at a missing table.
- The owner shared a monthly board memo as a layout reference. Its structure is now in the spec under "Reference report layout" (two-column rows, merged header cells, unit captions, dash for zero, chart limit lines). Nothing from it is in the repo.

Tests: 15 new (model 6, io 9), 26 in the workspace, all pass. `cargo clippy --workspace --all-targets -- -D warnings` is clean.

## 2026-11-26 · P0-S2 Calc spike (IronCalc 0.9.1)

**Result: IronCalc gets references and functions right but computes in `f64` only. Owner decision (D2/D3): keep IronCalc and round results.** Full output: `spikes/calc-spike/RESULTS.txt`; run `cargo run --release -p calc-spike`. (Shortened 2026-11-30; full entry in git history before that date.)

- Pass: cross-table refs, rename table, row insert above/inside a range (refs rewritten), deleted row gives `#REF!`, 26 of 26 functions (PMT/NPV to 1e-12, IRR/XIRR to 9 digits), blank is not zero, 5,000-cell recalc about 1.5 ms. Checked against independent calculations and Microsoft's examples (no Excel workbook available).
- Inexact in raw `f64`: `0.1+0.2`, `1.1*1.1`, `SUM(10 x 0.1)-1`, `123456789.12+0.01-123456789.13`. `ROUND` itself behaves like Excel.
- Rounding rule (7 of 7 exact): fixed-decimal cells stored as `=ROUND(f, places)`; other results snapped to 15 significant digits; `-0` -> `0`; half away from zero. P2-S2 should default computational number columns to 2 places.
- IronCalc API: `f64` in and out, no custom functions; errors carry no origin, so error sources and Trace Calculation need our own dependency graph.

## 2026-11-25 · P0-S1 Typst spike

**Result: Typst 0.15.1 works as the page and PDF engine; all acceptance items pass.** Run `cargo run --release -p typst-spike` (writes `out/spike.pdf`, PNGs, `main.typ`). (Shortened 2026-11-30.)

- 6- and 9-column tables fill the text width exactly (asserted inside Typst); header repeats on page 2; 6 pages compile cold about 150 ms, after a one-cell edit about 20 ms; PDF export about 10 ms.
- Fit to content must be the default column sizing: equal `fr` weights let lakh/crore values overflow. Typst measures natural widths and uses them as `fr` weights, shrinking font to 7pt if needed.
- Embedded fonts have no sans-serif: P4-S1 must bundle one.
- Typst 0.15 API notes: `World::today` takes `Option<Duration>`; files via `RootedPath::new(VirtualRoot::Project, VirtualPath::new(..)).intern()`; fonts `FontStore::new()` + `extend(typst_kit::fonts::embedded())`; `PagedDocument` is in `typst-layout`; render with `RenderOptions { pixel_per_pt: 2.0.into(), .. }`.
- Numbers are formatted in Rust before reaching Typst; `ledger-numfmt` stays the single formatter.
