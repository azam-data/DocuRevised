# Ledger roadmap: from MVP to a real document processor

As of 2026-11-30. Phases 0 to 6 are done (see `DEVLOG.md`). This file replaces the open-ended "Phase 7: Polish" in `docs/SPEC.md` with numbered phases and sessions. Start a session the usual way ("Do P7-S1"): read `CLAUDE.md`, then this file's section for the phase; write `docs/briefs/P<n>.md` at the start of each phase from the session list here.

## Target and principles

**Who it is for.** People who write recurring finance and banking reports (monthly board memos, treasury and liquidity reports, ALM annexes) where numbers, tables and charts must stay correct and update together. They live in Word and Excel today, and colleagues still receive Word, Excel or PDF files.

**What "real document processor" means here.** A person can write the whole report in Ledger without opening Word or Excel, open last month's Word or Excel file to start from, and send colleagues a .docx, .xlsx or PDF that opens cleanly in Office. It does not mean matching all of Word: no collaboration, track changes, mail merge, macros or drawing tools in this roadmap.

**Principles that order the work.**

1. Trust before features: never lose work, never show a wrong number, never break a file.
2. One source for every number: screen, PDF, .docx and .xlsx all format from the same value (unchanged from the MVP).
3. One layout engine: Typst decides pages for both screen and paper, so what you see is what prints.
4. Each feature lands in the model, the Typst output, the .docx/.xlsx export and the tests in the same session, so exports never lag behind.

## Where the MVP stands

| Area | Today |
| --- | --- |
| Editing | Block editor in a page-width column, live page preview beside it (D1). Each paragraph is its own text box: no selection across paragraphs, no soft line break, a live field shows as `#` while editing |
| Text | Paragraphs, headings 1 to 3, bold/italic/underline, alignment, page breaks, inline live fields. No styles, lists, images, footnotes, TOC, captions, cross-references |
| Pages | A4/Letter, margins, landscape for the whole document, one header and footer text, page numbers, first page different. No sections, so no landscape annex inside a portrait report |
| Tables | Presentation and computational tables, formulas, cross-table references by stable id, merged header cells, totals row/column, borders and shading presets, unit caption, fit-to-content widths, number formats with lakh/crore and dash for zero |
| Calculation | IronCalc 0.9.1, D3 rounding, errors with origin. No Trace Calculation view, no fill down, no sort, no named ranges, no conditional formatting, no whole-column references |
| Charts | Column, bar, line, pie, combo, stacked, second axis, limit line, bound to table ranges, two side by side |
| Files | Versioned `.ldg` zip, atomic save with `.bak`, migrations, read-only for newer files. No autosave or crash recovery, no recent files |
| Interop | Paste TSV, import .xlsx values only; export PDF, .docx (no header/footer, charts as PNG), .xlsx (native charts, formulas). Nothing verified in real Word or Excel yet |
| Platforms | Portable builds for Windows, macOS and Linux; used on Windows. CI tests on Linux, smoke test on Windows |
| Tests | 184 tests: model, calc, layout snapshots, UI (egui_kittest), OOXML schema check |

## Gap analysis against Word and Excel

Priority: **Must** = a finance report cannot be finished or trusted without it; **Should** = users will miss it within weeks; **Later** = nice, not blocking. The last column is the phase that closes the gap.

### Against Word

| Feature | Ledger today | Priority | Phase |
| --- | --- | --- | --- |
| Autosave, crash recovery, recent files | none | Must | P7 |
| Selection, copy and paste across paragraphs; Word keys (Ctrl+arrows, Shift+click, triple click) | single paragraph only | Must | P8, P10 |
| Editing on the page (WYSIWYG) | block column plus preview | Should (decision gate) | P8, P10 |
| Paragraph and character styles (Normal, Heading 1-3, Caption, Note), change once update all | fixed look | Must | P9 |
| Bulleted and numbered lists, multi-level | none | Must | P9 |
| Images (logo, signature, scanned exhibit) | none | Must | P9 |
| Captions with numbering ("Table 3"), cross-references ("see Table 3 on page 7") | none | Should | P9 |
| Footnotes | none | Should | P9 |
| Table of contents, list of tables and charts | none | Should | P9 |
| Sections: portrait report with landscape annex, header/footer per section, page number restart | one page setup | Must | P9 |
| Header and footer with fields (title, date, page x of y) and images | text only | Must | P9 |
| Templates (monthly memo with memo header block, styles, page setup) | none | Must | P9 |
| Find and replace (text, and values in tables) | none | Must | P9 |
| Spell check | none | Should | P15 |
| Soft line break, non-breaking space, keep with next, widow control | partial (headings keep with next) | Should | P9 |
| Open .docx | none | Must | P12 |
| Paste rich text and tables from Word | none (TSV only) | Should | P12 |
| Comments, track changes, collaboration | none | Later (out of scope here) | |

### Against Excel

| Feature | Ledger today | Priority | Phase |
| --- | --- | --- | --- |
| Function coverage for finance (SUMIFS, XLOOKUP, EOMONTH, EDATE, YEARFRAC, XIRR, XNPV, PMT, RATE, IRR, NPV, TEXT, IFERROR) | whatever IronCalc 0.9.1 has, not audited | Must | P11 |
| Error explanations in plain language, circular reference shown as a path | error code with origin | Must | P11 |
| Trace precedents and dependents (Trace Calculation view) | none | Must | P11 |
| Fill down/right, copy formulas with relative references | none | Must | P11 |
| Sort rows, named ranges, whole-column references (`B:B`) | none | Should | P11 |
| Conditional formatting (negative in red, ratio below limit highlighted) | none | Should | P11 |
| Import .xlsx with formulas, formats, merges, cross-sheet references | values only | Must | P12 |
| Export .xlsx that opens in Excel with no repair prompt | schema-valid, not verified in Excel | Must | P13 |
| Pivot tables, array formulas, macros, data validation | none | Later | |

### Against both: quality

| Need | Today | Phase |
| --- | --- | --- |
| Undo never corrupts the document; undo all returns the original exactly | tested per command, not as random sequences | P7 |
| Files from any earlier version open forever | migrations exist, no fixture corpus or written format spec | P7 |
| 200-page report stays responsive | not measured; table layout change reloads the whole workbook | P14 |
| Keyboard-only use, screen reader, tagged PDF | accessible names exist for tests only | P15 |
| macOS and Linux as first-class | builds exist, not tested by a user | P15 |
| Installer, signed builds, update notice | portable zips from a manual workflow | P16 |

## The big decision: editing on the page (D5)

D1 chose a block editor so the MVP could ship. Writing long text in separate boxes is the main thing that will make Ledger feel unlike Word. There are three ways forward:

| Option | How | Cost | Risk |
| --- | --- | --- | --- |
| A. Pages are the editor | Show Typst's own page frames in the editor; hit-test glyph positions (Typst frames carry spans back to the source `ledger-layout` writes, which maps to block and offset); draw caret and selection over them; every edit goes to the model and recompiles incrementally | about 5 sessions (P10) | Keystroke latency on long documents; Typst's incremental compile must stay under about 50 ms per edit |
| B. Continuous draft view | Keep the page-width column but make it one rich-text flow: selection across paragraphs, page-break lines drawn where Typst breaks pages | about 3 sessions | Screen still differs from pages (line breaks); this is Word's "Draft view", not WYSIWYG |
| C. Different toolkit (web view) | Rewrite the editor in HTML/JS inside a web view | Phases 1 to 4 again | Two layout engines that disagree; loses the Rust-only build |

**Recommendation: A, with B as the fallback, decided by a spike (P8-S1).** A is the only option where screen and paper match by construction, and it reuses everything built so far (Typst output, grid logic, preview click-to-block). The spike measures the latency on a generated 100-page report before any feature work depends on it. Option C is not recommended.

Whichever wins, P8-S2 first moves the text model to a document-wide position and selection (block + offset, ranges across blocks), which both A and B need. Phase 9 features (styles, lists, images) are built in the model and Typst output, so they work in either editor.

## Phases and sessions

Model per session: **Sonnet** unless marked **Opus**. Every Opus session below needs the owner's yes first (standing rule); the reason is given with it. 40 sessions in total, 3 of them Opus.

### Phase 7: Never lose work (4 sessions)

Small, high value, no dependence on the editing decision. Do this first.

- **P7-S1 Autosave and crash recovery.** Recovery file (`<name>.ldg.recover`, or in the user data folder for an unsaved document) written on a worker thread after 30 s idle or every 2 minutes; deleted on clean save or close; on start, a found recovery file is offered with its time ("Restore / Discard / Keep both"). Recent files list (File menu, last 10). Acceptance: kill the process after an edit, restart, restore shows the edit. Tests in `tests/session.rs`.
- **P7-S2 Undo robustness.** Property test (`proptest`) that applies random command sequences from `ledger-model` (text, rows, columns, merges, formulas, charts, moves), then undoes all and checks the document equals the original, then redoes all and checks it equals the end state; same through `Session` so calc values match a fresh `Calc::new`. Undo restores the selection and scrolls to the change. Cap history by memory (about 50 MB). Acceptance: 10,000 random sequences pass.
- **P7-S3 File format stability.** Write `docs/FORMAT.md` (every JSON field, its meaning, since which version). Fixture corpus `crates/ledger-io/tests/fixtures/v<N>/` with one file per format version, opened in CI forever. Unknown fields from a newer minor version are kept on save (serde `flatten` extra map) instead of dropped. A damaged zip or JSON never panics: `cargo fuzz` target for `open`, run 10 minutes in the session. "Open backup" in the error dialog when the file is damaged and a `.bak` exists.
- **P7-S4 Recovery and save edge cases.** Save to a folder that is read-only, full, on a network drive or synced by OneDrive (rename can fail while the sync client holds the file: retry with backoff, then save as a copy and say so). File lock so a second Ledger warns before opening the same file. Acceptance: tests for each failure path with a simulated file system error.

### Phase 8: Editing model (2 sessions, then the owner decides D5)

- **P8-S1 Spike: editing on Typst pages. Opus.** Why Opus: it decides the architecture of the next three phases, needs reading Typst's frame and span internals, and the latency measurements have to be judged, not just run. Build in `spikes/page-edit/`: render one page's frame in egui, map a click to block and offset through spans, draw a caret, type a character, recompile, repaint; measure edit-to-paint time on a generated 10, 50 and 100-page report, with and without Typst's incremental cache. Output: numbers in DEVLOG and a recommendation for D5 with its reason.
- **P8-S2 Document-wide positions and selection.** `DocPos { block, offset }` and `DocRange` in `ledger-model`; commands that act on a range across blocks (delete, style, cut); copy and paste of a multi-block range inside Ledger (own clipboard format) and as plain text and HTML out. Needed by both A and B. Routine once P8-S1 has fixed the shape.

**Gate:** the owner reads the P8-S1 numbers and chooses A or B (open question 1).

### Phase 9: Document structure (7 sessions)

Each session adds the model, the Typst output, the .docx export and the editor control together.

- **P9-S1 Named styles.** Paragraph styles (Normal, Heading 1-3, Title, Subtitle, Caption, Note, Quote) and character styles (Strong, Emphasis); a style has font, size, colour, spacing before/after, indent, keep with next; Format > Styles dialog; modify a style and every use updates. Typst `set`/`show` rules; .docx real Word styles. Soft line break (Shift+Enter) and non-breaking space.
- **P9-S2 Lists.** Bulleted and numbered, up to 4 levels, Tab/Shift+Tab to change level, restart and continue numbering, number formats (1. a) i.). Typst `enum`/`list`; .docx numbering part.
- **P9-S3 Images.** Insert PNG, JPEG, SVG into the `.ldg` zip (`media/`, deduplicated by hash); width as % of text width, alignment, inside a two-column row; paste an image from the clipboard. Typst `image`; .docx picture. The two-column row block takes any block, not only charts.
- **P9-S4 Captions, cross-references, footnotes.** Caption on tables, charts and images with automatic numbering ("Table 3: Deposit mix"); cross-reference field to a heading, caption or table that shows its number or page and updates; footnotes. Typst `figure`, `ref`, `footnote`; .docx captions with SEQ fields, REF fields and footnotes part.
- **P9-S5 Sections and page layout.** A section break block that starts a new page setup: orientation, margins, header and footer, page number restart and format (i, ii for front matter). Header/footer content becomes rich text with fields (title, date, section title, page x of y) and an image (logo). Typst page set rules per section; .docx `sectPr` per section.
- **P9-S6 Table of contents and lists of tables and charts.** TOC block from headings with page numbers, updates on every compile; click an entry to go there. Typst `outline`; .docx TOC field marked dirty so Word refreshes it.
- **P9-S7 Templates and find/replace.** `.ldgt` template = a document with styles, page setup, sections and placeholder blocks; File > New from template; ship a "Monthly board memo" template built from the reference layout (made-up content), with a memo header block (agenda item, memo number, date). Find and replace across text, captions and table cells (presentation cells and typed inputs, never calculated values), with match case and whole word.

### Phase 10: On-page editor (5 sessions if D5 = A; 3 if B)

If D5 = B, P10-S1 becomes "continuous draft view" and S2/S4 shrink; the session list keeps the same goals.

- **P10-S1 Text on the page. Opus.** Why Opus: caret, selection and hit-testing over paginated Typst output, incremental recompile on a worker without dropped keystrokes, and the hand-off between page view and the model are new, intertwined and easy to get subtly wrong. Typing, deleting, selecting and styling text directly on pages; caret across page boundaries; IME input.
- **P10-S2 Tables on the page.** Cell selection and the cell editor positioned over Typst's table cells (reuse `grid.rs` key handling and `cell_editor.rs`); column border drag on the page; formula pointing by clicking cells on the page.
- **P10-S3 Word-level keys and clipboard.** Ctrl+arrows, Home/End, Ctrl+Home/End, Shift and Ctrl+Shift selection, double and triple click, drag selection across pages, drag and drop of text; rich paste from Ledger and HTML; context menu (cut, copy, paste, style, insert).
- **P10-S4 Objects on the page.** Select, resize and move charts and images; insert blocks at the caret; page breaks and section breaks shown as marks; zoom (fit width, 100%, two pages).
- **P10-S5 Retire the block column.** The block column becomes an "Outline" side panel (headings and blocks, drag to reorder); all UI tests move to the page view; remove the `#` field workaround (deviation P3-S4).

### Phase 11: Spreadsheet depth (5 sessions)

- **P11-S1 Function coverage audit.** List every function IronCalc 0.9.x supports against a finance checklist (SUMIFS, COUNTIFS, AVERAGEIFS, XLOOKUP, INDEX, MATCH, IFERROR, ROUND/ROUNDUP/ROUNDDOWN, TEXT, SUMPRODUCT, EOMONTH, EDATE, NETWORKDAYS, YEARFRAC, DAYS360, XIRR, XNPV, IRR, NPV, PMT, RATE, PV, FV); golden tests from Microsoft's documented examples; missing ones implemented in the adapter or reported with "not supported yet" instead of `#NAME?`. Check whether a newer IronCalc release closes gaps and what upgrading costs.
- **P11-S2 Error explanations.** Every error kind gets a plain sentence: what went wrong, which cell started it, how to fix it ("Rates!C4 divides by B4, which is blank"). Circular reference shown as the path of cells. Shown in a cell's tooltip, the formula bar and a Problems panel listing every error in the document with a click to go there.
- **P11-S3 Trace Calculation view.** Select a cell, see the tree of cells it depends on and the cells depending on it across tables, with values at each step and the first error highlighted (from the spec's Phase 7 list).
- **P11-S4 Spreadsheet editing.** Fill down/right (Ctrl+D/R) and copy/paste of formulas with relative references adjusted; sort rows by a column (body rows only, totals row stays); named ranges usable in formulas and fields; whole-column references (`B:B`); calc sync without a full workbook reload on row/column changes (deviation P3-S1).
- **P11-S5 Conditional formatting.** Rules per range: negative in red or in brackets, value above/below a number or a limit cell, between; shown on screen, PDF, .docx (as direct formatting) and .xlsx (as native conditional formats).

### Phase 12: Import fidelity (4 sessions)

- **P12-S1 .xlsx import, full.** Formulas (A1 to id references through `formula`), cross-sheet references become cross-table references when both sheets are imported, number formats, merged header cells, column widths as weights, bold/shading; sheet chooser with a row range ("rows 1 to 40"); an import report listing what was not brought in (pivot tables, array formulas, unsupported functions).
- **P12-S2 .docx import: text and tables.** Paragraphs and runs, styles mapped to Ledger styles (unknown styles become new ones), lists, tables as presentation tables with numbers detected so "convert to computational" works, images, sections and page setup, headers and footers, footnotes. Crate choice in the session (`docx-rs` reader or own `quick-xml` reader). Import report as above.
- **P12-S3 .docx import: charts and fields.** Embedded Word/Excel charts (chart XML with its cached data) become a new computational table plus a bound `ChartSpec`; TOC, page and caption fields become Ledger blocks and fields; equations and SmartArt become a placeholder with a note.
- **P12-S4 Rich paste.** Paste HTML from Word, Excel, Outlook and browsers: styled text keeps bold/italic/lists, an Excel range keeps formats, a Word table becomes a table.

### Phase 13: Export fidelity and real-Office checks (4 sessions)

- **P13-S1 .docx completeness.** Styles, lists, images, captions, cross-references, footnotes, TOC, sections, rich headers and footers, page numbers, conditional formatting as direct formatting; minimum column widths so digits never wrap (open item from P6-S3).
- **P13-S2 Native Word charts.** Charts in .docx as Word chart parts with an embedded workbook, so colleagues can restyle them in Word; PNG stays as an option.
- **P13-S3 .xlsx completeness.** Column widths from weights, lakh/crore codes, limit lines, named ranges, conditional formats; option to put all tables of a section on one sheet.
- **P13-S4 Real-Office verification harness.** A PowerShell script for the owner's Windows PC (`scripts/office_check.ps1`) that opens every export of a fixed test corpus in Word and Excel through COM automation, records repair prompts, lets Excel recalculate and compares every value with Ledger's cached value, saves Word's own PDF, and writes a short pass/fail report to paste into the PR. Plus LibreOffice headless conversion in CI as a cheaper, earlier check, and the existing OOXML schema validation.

### Phase 14: Performance on big documents (3 sessions)

- **P14-S1 Benchmark corpus and budgets.** Generator for a 200-page report (100 tables, 50,000 cells, 40 charts, 30 images); measure open, save, autosave, keystroke-to-paint, cell edit to all dependents updated, and full compile; budgets (open under 2 s, keystroke under 50 ms, cell edit under 100 ms, autosave never blocks typing); `cargo bench` plus a CI check that fails at 2x the budget.
- **P14-S2 Incremental pipeline. Opus.** Why Opus: caching across calc, chart rendering, Typst compile and the editor, on worker threads, where a stale cache shows a wrong number, which is the one failure this product cannot have. Memoised per-block Typst source and chart SVG keyed by inputs; only changed tables resynced to IronCalc; visible pages rendered first; correctness check in debug builds that compares the incremental result with a full rebuild.
- **P14-S3 Memory and large tables.** Tables of 5,000 x 100 cells scroll smoothly (virtualised grid painting); undo history and image memory bounded; startup time of the portable exe.

### Phase 15: Accessibility, language and platforms (4 sessions)

- **P15-S1 Accessibility.** Every control reachable and usable by keyboard, including dialogs and the grid; AccessKit names and roles complete (they exist for tests) and checked with NVDA on Windows and VoiceOver on macOS; document text readable by a screen reader; UI scale and high-contrast theme; tagged PDF with alt text for charts and images if the pinned Typst version supports it (check; otherwise note the gap).
- **P15-S2 Spell check and language.** Spell check with Hunspell dictionaries (English first), per-document language; Bangla text and digits if the owner needs them (open question 4): font fallback, shaping in egui and Typst, Bangla digit number format.
- **P15-S3 macOS.** Cmd shortcuts and the native menu bar, `.app` bundle with icon and `.ldg` file association, Retina rendering, file dialogs, CI test job on `macos-latest`; signing and notarisation if the owner gets an Apple developer account (open question 6).
- **P15-S4 Linux.** Wayland and X11, `.desktop` file and MIME type for `.ldg`, AppImage or Flatpak, CI already runs tests here; check fonts and portal dialogs on GNOME and KDE.

### Phase 16: Release and updates (2 sessions)

- **P16-S1 Release pipeline.** Version numbers (SemVer; file format version separate), `CHANGELOG.md` from DEVLOG results, tag push builds all three platforms and publishes a GitHub Release with SHA-256 sums; Windows installer (MSI through `cargo-wix`, per-user so no admin) alongside the portable zip, with `.ldg` file association; code signing if the owner gets a certificate (open question 6). A release checklist: full tests, P13-S4 Office check, P14 budgets, fixture corpus.
- **P16-S2 Update notice.** Opt-in check against the GitHub Releases API on start (at most daily, no data sent beyond the request); "Version X is available" with release notes and a download link; for the portable build, optional download, checksum verification and replace-on-restart. Crash logs stay local; a "Copy crash report" button for the user to send by hand.

## Order of priority

| Order | Phase | Why here |
| --- | --- | --- |
| 1 | P7 Never lose work | Cheapest and most important: losing a report once ends trust |
| 2 | P8 Editing model spike | Every later writing feature depends on the answer; decide before building on it |
| 3 | P9 Document structure | Styles, lists, images, sections and templates are what a real report needs first |
| 4 | P11 Spreadsheet depth | Can run in parallel threads with P9 (different crates); errors and functions protect numbers |
| 5 | P13-S4 Office check harness | Pull forward right after P9-S1: verify exports before building more on them |
| 6 | P10 On-page editor | Largest change; lands on a model that already has styles, lists and images |
| 7 | P12 Import, P13 Export | Lets users start from last month's Word and Excel files and send results out |
| 8 | P14 Performance | Measure early (P14-S1 can run any time); fix once features settle |
| 9 | P15 Platforms and accessibility, P16 Release | Needed before others use it beyond the owner |

P9 and P11 touch different crates and can run as parallel threads. P14-S1 (benchmarks only) can run any time and is useful before P10.

## Testing strategy

| Layer | What | Where |
| --- | --- | --- |
| Model | Unit tests per command; property tests: random command sequences undo to the original (P7-S2), references survive any insert/delete/move | `ledger-model/tests` |
| Calculation | Golden values from Microsoft's documented examples and from a fixture workbook (made-up numbers) whose expected values the owner computes once in real Excel and commits as CSV | `ledger-calc/tests` |
| Layout | Typst source snapshots; page count and block positions; a few rendered pages compared to reference PNGs with a pixel tolerance | `ledger-layout/tests` |
| UI | `egui_kittest` by accessible name, logic in `Session` so most tests need no window | `ledger-app/tests` |
| Files | Fixture corpus per format version opened in CI forever; fuzzed loader never panics; save failure paths | `ledger-io/tests`, `fuzz/` |
| Interop | Round trips (ldg -> xlsx -> ldg, ldg -> docx -> ldg) compare text and values; OOXML schema check; LibreOffice headless in CI | `ledger-app/tests`, `scripts/` |
| Real Office | P13-S4 script on the owner's Windows PC before each release: opens in Word and Excel with no repair prompt, Excel's recalculated values equal Ledger's | `scripts/office_check.ps1` |
| Performance | Budgets from P14-S1 in CI at 2x tolerance | `benches/` |
| Platforms | Tests on Linux, Windows and macOS runners; smoke start on each | `.github/workflows` |

The 7 prototype finish-line tests from the spec stay in the suite and are the first thing every release checks.

## Risks

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Typst incremental compile too slow for typing on pages | Option A fails | P8-S1 measures it before anything depends on it; B is the fallback |
| Typst or IronCalc API changes on upgrade | Breaking sessions | Keep each behind one crate (already so); upgrade in a dedicated session with the full suite |
| IronCalc lacks finance functions or differs from Excel | Wrong numbers | P11-S1 audit with golden tests; adapter-side functions; Excel-checked fixture |
| .docx import is a long tail (Word has thousands of features) | Imports look broken | Map the common 90%, always show an import report of what was dropped, never silently lose text |
| Exports never checked in real Office | Colleagues get repair prompts | P13-S4 harness on the owner's PC, pulled forward in the order |
| Editor rewrite (P10) breaks working features | Regressions | UI tests by accessible name carry over; block column stays until P10-S5 |
| Cache bugs show stale numbers (P14) | Wrong figures in a board memo | Debug-build check against a full rebuild; incremental work only after budgets show it is needed |
| Code signing costs money and paperwork | SmartScreen and Gatekeeper warnings | Portable builds keep working unsigned; decide in open question 6 |
| Scope creep toward a full Word clone | Never stable | Out-of-scope list above; each phase has a finish line |

## Open questions for the owner

1. **D5 editing model:** after the P8-S1 spike, on-page editing (A) or continuous draft view (B)? The spike will give numbers to decide with.
2. **Who receives the files?** If colleagues edit the .docx (not just read it), native Word charts (P13-S2) and real Word styles matter more; if PDF is what goes to the board, P13 can move later.
3. **Starting point each month:** do you start from last month's Word file (P12 earlier) or would you rebuild once in Ledger and copy the .ldg forward (P12 later)?
4. **Bangla:** is Bangla text or digits needed anywhere in reports?
5. **Excel functions:** can you share a workbook with dummy numbers that uses the functions your current reports rely on? It makes P11-S1's checklist real instead of guessed.
6. **Signing and platforms:** is Windows enough for now, or do others use macOS? Is a paid code-signing certificate (Windows) or Apple developer account acceptable, or do portable unsigned builds stay?
7. **Others using it:** will other people at work install it (raises P15/P16 priority, and questions about IT approval), or is it for you alone for now?
8. **Out of scope check:** confirm that comments, track changes and collaboration stay out of this roadmap.
