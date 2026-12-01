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

## Budgets (checked in CI by P15-S1)

| What | Budget | Now (190 pages) |
| --- | --- | --- |
| Keystroke to changed page on screen, 100-page document | 50 ms (S2 sets the final figure; one page rasterising alone is 25 ms) | about 400 ms (sync, source, compile and raster) |
| Full compile, 200 pages | 12 s on this machine | 10.3 s |
| Open a 200-page document to first page shown | 3 s (first pages first) | not measured; all-pages compile is 10 s |
| Page pixels held at once | 12 pages (about 100 MB) | all of them (1.5 GB) |
| With contents list and "page x of y", one edit | 2 times the plain edit | about 3 times |
