# Speed baseline and budgets (P8-S1)

Measured with `cargo run -p ledger-app --release --example page_baseline` (made-up report from `ledger_layout::bench`: at 200 pages, 100 tables of 50 x 10 cells = 50,000 cells, 40 charts, 30 pictures; "TOC" columns add a contents list, cross-references, "page x of y" and the pictures, written as Typst source because Ledger has none of these yet). Cloud machine, 4 shared cores, so repeat runs vary by about 30%. Pages at 2.0 pixels per point (what the preview uses). Times in ms.

| Target pages | Real pages | Cell/calc build | Full compile | Raster all | One edit in the middle: sync + source + compile | Pages that changed | TOC: full compile | TOC: one edit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 10 | 10 | 10 | 420 | 368 | 3 + 5 + 8 | 1 | 489 | 16 |
| 50 | 48 | 88 | 1,813 | 1,489 | 20 + 25 + 30 | 1 | 2,235 | 86 |
| 100 | 95 | 191 | 4,582 | 2,448 | 76 + 58 + 77 | 1 | 4,914 | 172 |
| 200 | 190 | 319 | 10,344 | 4,689 | 405 + 109 + 140 | 1 | 10,362 | 451 |

Other numbers: one page is 8.02 MB of pixels (1190 x 1684 x 4); converting all 190 pages to egui images takes 350 ms (about 2 ms a page; the GPU upload itself is not measured here, run the app on Windows for that); the PDF of 200 pages is 16 MB with the pictures; the generated source is 1.6 MB.

## What it shows

- One edit changes one page. Re-rasterising only changed pages (about 25 ms a page) is enough; rasterising everything (4.7 s) is not.
- The recompile after an edit grows with the document: 8, 30, 77, 140 ms. Typst's cache reuses unchanged tables and paragraphs, but layout still walks the whole document. At 100 pages it is already over the 50 ms budget. P8-S2 must pick the fix (compile from the changed page, or a quick single-paragraph compile shown until the full one lands).
- Rebuilding the source and syncing the calculation after an edit costs 60 to 500 ms at 100 to 200 pages, as much as the compile. The source is rewritten whole and `Calc::sync` diffs everything. S2 needs per-block source caching.
- A contents list with "page x of y" makes the edit cost about 3 times more (Typst lays the document out again until page numbers settle): 172 ms at 95 pages, 451 ms at 190.
- All pages as pixels is 1.5 GB at 190 pages. Pages must be rendered and uploaded on demand (visible and neighbours only), at a lower scale when zoomed out.

## After P8-S2

`cargo run -p ledger-app --release --example page_edit`: five one-character edits in a middle paragraph, mean (worst) in ms. "Keystroke" is calculation sync + source cache + window layout + rasterising the changed page; the full layout then runs in the background. Window pages matched the full layout every time.

| Pages | Sync | Source | Window | Raster | Keystroke | Full layout after | With "page x of y": keystroke, full |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 10 | 0.1 | 0.3 | 3.0 | 16 | 20 (36) | 13 | 17 (21), 24 |
| 48 | 1.0 | 1.3 | 3.2 | 24 | 30 (50) | 74 | 25 (31), 126 |
| 95 | 2.0 | 4.9 | 4.6 | 18 | 29 (42) | 153 | 30 (38), 242 |
| 190 | 3.2 | 4.9 | 4.1 | 19 | 31 (45) | 153 | 30 (40), 255 |

- Sync and source were 405 + 109 ms at 190 pages; now 3 + 5. A keystroke through `Session` (undo step, unsaved flag, sync) is about 1 ms.
- The first keystroke in a new place costs 100 to 300 ms when Typst has not laid out that window yet; a click warms it (the "warm" column, run on the window thread while the user is not typing).
- Pixels: 12 page textures at most (about 100 MB); only pages on screen and their neighbours are rasterised.
- Evicting Typst's cache after every layout (as the Typst CLI does) doubled the full layout; it is now done every 25 layouts.
- Not measured: a cell edit in a big table (IronCalc still recalculates the workbook), the window with a contents list (Ledger has none until P9-S5).

## After P8-S6 (row marks for table cells)

Same example. Every table row now carries two invisible marks (10,000 at 200 pages). Keystroke mean (worst): 25 (42) ms at 90 pages, 28 (47) at 181; full layout after an edit 86 and 189 ms (was 153 at 190 pages: within the 30% run-to-run spread, but watch it). Full compile 9.0 s at 181 pages. Pages are fewer than before because P10-S1 changed table padding.

## Budgets (checked in CI, job `speed`)

`cargo bench -p ledger-app --bench budgets` fails when a time is over twice its budget.

| What | Budget | P15-S1 | P15-S2 |
| --- | --- | --- | --- |
| Keystroke to changed page on screen, 100 pages with contents list (median of 5) | 50 ms | 24 ms | 32 ms |
| Open a 200-page file and calculate | 2 s | 0.7 s | 0.7 s |
| Open to the first page on screen, 200 pages | 2 s | 11.7 s | 1.5 s |
| Every page laid out, 200 pages (in the background) | 12 s | 11.0 s | 11.7 s |
| Cell edit to every dependent updated, 200 pages (median of 5) | 100 ms | 43 ms | 45 ms |
| Row inserted, every dependent updated, 200 pages (median of 5) | 100 ms | not measured (a whole reload) | 56 ms |
| Autosave, time taken from typing (median of 5) | 50 ms | 6 ms | 9 ms |

A 5,000 x 100 table (P15-S3):

| What | Budget | Before | P15-S3 |
| --- | --- | --- | --- |
| Cell edit | 250 ms | 640 ms | 135 ms |
| Frame while scrolling, data view | 30 ms | 42 ms | 2 ms |
| Frame while scrolling, block column | 60 ms | 3,000 ms | 29 ms |

Undo history is trimmed at 64 MB, page pictures at 12, chart pictures at 24. The Windows CI job prints the time the release build takes to start, paint two frames and close. A table that long printed on pages is still slow to lay out: keep it off the page (data view).

Cloud machine, 4 shared cores: runs vary by about 30%. Page pixels held at once stay at 12 pages (about 100 MB, P8-S2); not timed here. Drawing all 40 charts as SVG takes 4 ms, so they have no cache of their own beyond the block sources.

## What is carried over, and what checks it (P15-S2)

- Calculation: cell edits, and the cells that rows and columns inserted, deleted or moved put elsewhere, are sent to the engine one by one (`Engine::reshape`, compared by position). Tables added, deleted or renamed, and documents with formulas that fill cells, still reload when a layout changes.
- Block sources: rebuilt when something they show changes (`source.rs`).
- Debug builds compare both with a fresh calculation and fresh sources after every change (up to 20,000 cells and 200 blocks) and panic on a difference, so every test checks it; `ledger-calc/tests/incremental.rs` does it for random edits.
- Until the first full layout is there, the page view shows the first pages (`Compiler::layout_head`); contents page numbers are blank and the page total is "…".
