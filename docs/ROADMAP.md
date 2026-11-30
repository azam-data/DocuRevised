# Ledger roadmap: from MVP to a real document processor

As of 2026-11-30. Phases 0 to 6 are done (see `DEVLOG.md`). This file replaces the open-ended "Phase 7: Polish" in `docs/SPEC.md` with numbered phases and sessions. Start a session the usual way ("Do P7-S1"): read `CLAUDE.md`, then this file's section for the phase; write `docs/briefs/P<n>.md` at the start of each phase from the session list here.

## Target and principles

**Who it is for.** People who write recurring finance and banking reports (monthly board memos, treasury and liquidity reports, ALM annexes) where numbers, tables and charts must stay correct and update together. Each month starts from last month's report. Readers mostly receive a **PDF**; Word files are rarely edited by others.

**What "real document processor" means here.** The owner writes the whole report in Ledger, editing directly on the pages, starts next month from this month's file, and sends a PDF that looks right, prints right and keeps its tables readable when its text is copied out. Word, Excel and LaTeX exports exist for the cases that need them. Out of scope: collaboration, comments, track changes, mail merge, macros, drawing tools.

**Principles that order the work.**

1. Trust before features: never lose work, never show a wrong number, never break a file.
2. One source for every number: screen, PDF, .docx, .xlsx and .tex all format from the same value.
3. One layout engine: Typst decides pages for both screen and paper, so the page you edit is the page that prints (D5).
4. **LaTeX-compatible model (D6).** Every formatting feature must have a clean LaTeX equivalent before it enters the model (rules below). Typst stays the layout engine; LaTeX is an export.
5. PDF is the main deliverable: its fidelity, text extraction and accessibility come before Word fidelity.
6. Each feature lands in the model, the Typst output, the exports and the tests in the same session, so exports never lag behind.

## Decisions taken with the owner (2026-11-30)

- **D5 Editing on the page.** The owner edits directly on the rendered pages, as in Word. The block column goes. The P8-S1 spike is a risk check on speed, not a decision gate: if typing is too slow on long documents it finds the fix (see Risks), it does not reopen the choice.
- **D6 LaTeX export, LaTeX-compatible formatting.** A `.tex` export that compiles with LuaLaTeX or XeLaTeX and gives the same document. Model constraints are below.
- **D7 PDF text keeps table layout.** Text copied or extracted from an exported PDF (`pdftotext -layout`, a text viewer, copy from a PDF reader) keeps each table row on one line with columns aligned. Plan in Phase 10.
- **Priorities from the owner's answers.** Colleagues rarely edit Word files (Word export fidelity is low priority, PDF is high). Each month starts from last month's file (roll-forward and the one-time Word import matter). Workbooks vary widely, so formula work is broad coverage of the Excel library by family, not a short list.

### LaTeX compatibility rules (D6)

A feature enters the model only if it maps to standard LaTeX packages without hand-tuned output. In practice:

| Area | Allowed | Not allowed (or export as a picture) | LaTeX mapping |
| --- | --- | --- | --- |
| Text | Named paragraph and character styles; bold, italic, underline, colour, size from a style; alignment; soft break; non-breaking space | Free per-character font sizes outside styles, character spacing, text effects | Style = a macro or environment in the preamble; `\textbf`, `\emph`, `\underline`, `xcolor` |
| Fonts | Libertinus Serif and the bundled sans (both open, both in TeX Live) | Arbitrary system fonts in templates | `fontspec`, `\setmainfont{Libertinus Serif}` |
| Structure | Headings 1 to 3 (4 max), lists to 4 levels, footnotes, captions, cross-references, TOC, lists of tables and figures | Text boxes, absolutely positioned objects, text wrapping around images | `\section`, `enumitem`, `\footnote`, `\caption`, `\label`/`\ref`/`\pageref`, `\tableofcontents` |
| Pages | Sections with own orientation, margins, header, footer, page number style and restart | Different paper size mid-document | `geometry` + `\newgeometry`, `pdflscape`, `fancyhdr` |
| Tables | Column widths as weights, header rows repeated, merged cells in header rows, cell shading from a palette, borders from presets, totals row/column, alignment, unit caption | Diagonal borders, rotated text, merged cells in the body, nested tables | `longtable`/`xltabular` with `X` columns at weight ratios, `\multicolumn`, `colortbl`, `booktabs`-style rules |
| Numbers | Shown values as literal text (format already applied) | | Escaped text; right alignment per column |
| Fields | Live values exported as their current text | | Literal text, optionally a `\newcommand` per field |
| Charts and images | Block images, two side by side, width as % of text width | Floating anchored objects | `\includegraphics` of PDF made from the chart SVG (`svg2pdf`), `minipage` for two columns |

Typst can express everything in the left column, so the rule constrains features, not the layout engine.

## Where the MVP stands

| Area | Today |
| --- | --- |
| Editing | Block editor in a page-width column, live page preview beside it. Each paragraph is its own text box: no selection across paragraphs, no soft line break, a live field shows as `#` while editing |
| Text | Paragraphs, headings 1 to 3, bold/italic/underline, alignment, page breaks, inline live fields. No styles, lists, images, footnotes, TOC, captions, cross-references |
| Pages | A4/Letter, margins, landscape for the whole document, one header and footer text, page numbers, first page different. No sections |
| Tables | Presentation and computational tables, formulas, cross-table references by stable id, merged header cells, totals, borders and shading presets, unit caption, fit-to-content widths, lakh/crore and dash for zero |
| Calculation | IronCalc 0.9.1, D3 rounding, errors with origin. Function coverage not audited. No Trace Calculation, fill down, sort, named ranges, conditional formatting |
| Charts | Column, bar, line, pie, combo, stacked, second axis, limit line, bound to table ranges, two side by side |
| Files | Versioned `.ldg` zip, atomic save with `.bak`, migrations, read-only for newer files. No autosave, crash recovery or recent files |
| Interop | Paste TSV, import .xlsx values only; export PDF (untagged, default options), .docx, .xlsx. Nothing verified in real Word or Excel |
| Platforms | Portable builds for Windows, macOS, Linux; used on Windows; CI tests on Linux, smoke start on Windows |
| Tests | 184 tests: model, calc, layout snapshots, UI (egui_kittest), OOXML schema check |

## Gap analysis

Priority: **Must** = a report cannot be finished or trusted without it; **Should** = missed within weeks; **Later** = not blocking. Last column = phase.

### Against Word

| Feature | Ledger today | Priority | Phase |
| --- | --- | --- | --- |
| Autosave, crash recovery, recent files | none | Must | P7 |
| Editing on the page, selection across paragraphs and pages, Word keys | block column | Must | P8 |
| Paragraph and character styles | fixed look | Must | P9 |
| Bulleted and numbered lists | none | Must | P9 |
| Images (logo, signature, exhibit) | none | Must | P9 |
| Sections: portrait report with landscape annex, header/footer per section | one page setup | Must | P9 |
| Header and footer with fields (title, date, page x of y) and a logo | text only | Must | P9 |
| Start next month from this month (roll-forward), templates | none | Must | P9 |
| Find and replace | none | Must | P9 |
| Captions with numbering, cross-references, footnotes, table of contents | none | Should | P9 |
| Spell check | none | Should | P15 |
| Open .docx (one-time move of the current Word report) | none | Should | P13 |
| Comments, track changes, collaboration | none | out of scope | |

### Against Excel

| Feature | Ledger today | Priority | Phase |
| --- | --- | --- | --- |
| Broad function library (all common families) with a coverage test suite | not audited | Must | P11 |
| Plain-language errors, circular reference shown as a path | code with origin | Must | P11 |
| Trace precedents and dependents | none | Must | P11 |
| Fill down/right, relative copy of formulas | none | Must | P11 |
| Sort, named ranges, whole-column references, conditional formatting | none | Should | P11 |
| Dynamic arrays (FILTER, SORT, UNIQUE, spill) | none | Should | P11 (if IronCalc allows) |
| Import .xlsx with formulas and formats | values only | Must | P13 |
| Pivot tables, macros | none | Later | |

### Outputs

| Output | Today | Need | Phase |
| --- | --- | --- | --- |
| PDF | looks right, untagged | Tables survive text extraction; tagged PDF; fonts embedded with Unicode maps; optional PDF/A for archiving | P10 |
| LaTeX | none | `.tex` + charts that compile to the same document | P12 |
| Excel | native charts, formulas, schema-valid | opens in Excel without repair; recalculated values equal Ledger's | P14 |
| Word | readable, charts as pictures | styles, lists, sections, header/footer; enough for occasional editing | P14 |

### Quality

| Need | Today | Phase |
| --- | --- | --- |
| Undo never corrupts the document | per-command tests only | P7 |
| Files from every earlier version open forever | migrations, no fixture corpus or format spec | P7 |
| 200-page report stays responsive | not measured | P8-S1 (typing), P15 |
| Keyboard-only use, screen reader | accessible names exist for tests | P16 |
| macOS and Linux first-class | builds exist, untested by a user | P16 |
| Installer, signed builds, update notice | manual portable builds | P17 |

## Phases and sessions

Model per session: **Sonnet** unless marked **Opus**. Every Opus session needs the owner's yes first (standing rule); the reason is given with it. 44 sessions in total, 3 of them Opus.

### Phase 7: Never lose work (4 sessions)

- **P7-S1 Autosave and crash recovery.** Recovery file written on a worker thread after 30 s idle or every 2 minutes, deleted on clean save or close; on start, a found recovery file is offered with its time (Restore / Discard / Keep both). Recent files list. Acceptance: kill the process after an edit, restart, restore shows the edit.
- **P7-S2 Undo robustness.** `proptest` applies random command sequences (text, rows, columns, merges, formulas, charts, moves), undoes all and checks the document equals the original, redoes all and checks the end state; the same through `Session` so values match a fresh `Calc::new`. History capped by memory. Acceptance: 10,000 random sequences pass.
- **P7-S3 File format stability.** `docs/FORMAT.md` (every field, since which version). Fixture corpus `crates/ledger-io/tests/fixtures/v<N>/` opened in CI forever. Unknown fields from a newer minor version kept on save. `cargo fuzz` target for `open`: a damaged file never panics. "Open backup" when the file is damaged and a `.bak` exists.
- **P7-S4 Save edge cases.** Read-only folder, full disk, network drive, OneDrive holding the file (retry, then save a copy and say so); a second Ledger warns before opening the same file. Tests per failure path with simulated errors.

### Phase 8: Editing on the page (6 sessions)

Everything later builds its UI once, on the page. Phase 11 (calculation) can run in parallel threads because it touches other crates.

- **P8-S1 Page editing foundation and speed check. Opus.** Why Opus: it fixes the architecture of the editor for the rest of the project, needs Typst's frame and span internals, and the measurements must be judged, not just run. Map a click on a Typst page to block and offset through spans (`ledger-layout` writes the source, so spans map back to the model), draw a caret, type, recompile, repaint. Measure edit-to-paint on a generated 10, 50 and 100-page report with Typst's incremental cache. If too slow (budget 50 ms), choose the fix: compile only the changed page range, or draw the edited paragraph from a single-paragraph compile until the full compile lands. Result in DEVLOG and the spec (D5 section).
- **P8-S2 Document-wide positions and selection.** `DocPos { block, offset }` and `DocRange` in `ledger-model`; commands on ranges across blocks (delete, style, cut); copy and paste inside Ledger (own clipboard format), plain text and HTML out.
- **P8-S3 Text on the page. Opus.** Why Opus: caret, selection and hit-testing over paginated output, recompiling on a worker without dropped keystrokes, and keeping screen, model and undo in step are new and easy to get subtly wrong. Typing, deleting, selecting and styling text on pages; caret across page boundaries; IME input; live fields as real inline objects (removes the `#` workaround, deviation P3-S4).
- **P8-S4 Tables on the page.** Cell selection and the cell editor positioned over Typst's table cells (reuse `grid.rs` keys and `cell_editor.rs`); column border drag; formula pointing by clicking cells on the page.
- **P8-S5 Word-level keys and clipboard.** Ctrl+arrows, Home/End, Ctrl+Home/End, Shift and Ctrl+Shift selection, double and triple click, drag selection across pages, drag and drop; context menu.
- **P8-S6 Objects on the page; retire the block column.** Select, resize and move charts; insert at the caret; page and section breaks shown as marks; zoom (fit width, 100%, two pages). The block column becomes an Outline side panel (headings, drag to reorder); UI tests move to the page view.

### Phase 9: Document structure and the monthly cycle (7 sessions)

Each feature lands in the model, Typst output, page editor and the .docx export together, and follows the D6 rules (the LaTeX side is written in P12 from the same mapping table).

- **P9-S1 Named styles.** Paragraph styles (Normal, Heading 1-3, Title, Subtitle, Caption, Note, Quote) and character styles (Strong, Emphasis); font, size, colour, spacing, indent, keep with next; Format > Styles; modify a style and every use updates. Soft line break (Shift+Enter), non-breaking space.
- **P9-S2 Lists.** Bulleted and numbered, up to 4 levels, Tab/Shift+Tab, restart and continue, formats 1. a) i.
- **P9-S3 Images.** PNG, JPEG, SVG stored in the `.ldg` zip (`media/`, deduplicated); width as % of text width; alignment; in a two-column row (which now takes any block); paste from the clipboard.
- **P9-S4 Captions, cross-references, footnotes, table of contents.** Numbered captions on tables, charts and images; cross-reference fields to headings and captions (number or page); footnotes; TOC block and lists of tables and charts, click to go there. Typst `figure`, `ref`, `footnote`, `outline`.
- **P9-S5 Sections and page layout.** Section break: orientation, margins, header, footer, page number restart and format. Header and footer become rich text with fields (title, date, report period, page x of y) and a logo.
- **P9-S6 Roll forward to next month.** File > New period from this file: copy the document, advance a document-level "report date" that date fields and formulas can use (`=REPORT_DATE()` or a named cell), clear the cells marked as monthly inputs (new cell/column flag "input, clear on roll-forward"), keep formulas, styles, charts and text; optional "keep last month's values as a Previous column" for month-on-month comparisons. A checklist panel after roll-forward lists every cleared input still blank and every error. Acceptance: roll the sample forward, fill inputs, all totals, charts and sentences update.
- **P9-S7 Templates and find/replace.** `.ldgt` template (styles, page setup, sections, placeholder blocks); New from template; a "Monthly board memo" template from the reference layout with made-up content and a memo header block. Find and replace across text, captions and typed cell inputs (never calculated values).

### Phase 10: PDF fidelity (3 sessions)

- **P10-S1 Table text in extracted PDF (D7).** Goal: `pdftotext -layout` prints each table row on one line, cells in column order, columns separated by at least two spaces and aligned across rows, numbers intact (`1,234.50` not split). Check what breaks today on the sample (likely: wrapped cells, merged headers, tight columns, shading drawn after text, ligatures); fix in `prelude.typ` (a minimum column gap, no hyphenation inside cells, no ligatures in numbers, cells that wrap kept to one extracted line where possible). Golden tests: `pdftotext -layout` output of fixture reports committed under `crates/ledger-layout/tests/pdftext/`, compared in CI (poppler-utils installed in CI). Also check copy from a PDF reader by hand once (Edge, Acrobat Reader, SumatraPDF).
- **P10-S2 Tagged PDF.** Turn on Typst's tagged PDF output (check what `typst-pdf` 0.15.1 supports: document structure, `Table`/`TR`/`TH`/`TD` tags, reading order, alt text); header rows tagged as headers; charts and images get alt text from their caption or title; document title and language set. Acrobat and other readers use these tags for "copy as table" and screen readers. Test: dump the structure tree (`pdfinfo -struct-text` or `pikepdf`) and compare with a golden; veraPDF PDF/UA check if available.
- **P10-S3 Archival and print options.** Export dialog: PDF/A-2b (if `typst-pdf` supports it in this version), embed all fonts (already), document properties, bookmarks from headings, page range, "print-ready" (no hyperlink colours). Test with veraPDF in CI where possible.

### Phase 11: Spreadsheet depth (6 sessions)

Workbooks vary widely, so the target is the common Excel library by family, not a hand-picked list.

- **P11-S1 Function coverage suite.** A table of every Excel function (about 500) with its family and status: native in IronCalc, adapter, planned, out of scope (cube, web, legacy compatibility). Generated `docs/FUNCTIONS.md` coverage report. One test per supported function from Microsoft's documented examples, run in CI; unsupported functions give a clear "not supported yet: XYZ" error instead of `#NAME?`. Check the newest IronCalc release and what upgrading costs; upgrade here if it adds coverage.
- **P11-S2 Families: math, statistical, logical, information.** Close gaps in these families to full coverage of non-legacy functions (SUMIFS family, AGGREGATE, SUBTOTAL, RANK, PERCENTILE/QUARTILE, STDEV family, LET, SWITCH, IFS). Implement missing ones in the adapter or upstream in IronCalc (prefer upstream contributions where the maintainers accept them).
- **P11-S3 Families: lookup, text, date and time, financial.** XLOOKUP, XMATCH, INDEX/MATCH, OFFSET, INDIRECT (by id-aware rules), TEXT and TEXTJOIN, date functions including EOMONTH, EDATE, WORKDAY, NETWORKDAYS, YEARFRAC, DATEDIF; financial (NPV, IRR, XNPV, XIRR, PMT, RATE, PV, FV, NPER, day-count, bond functions). Then dynamic arrays (FILTER, SORT, UNIQUE, SEQUENCE, spill) if IronCalc supports spilling; otherwise record the gap.
- **P11-S4 Errors and Trace Calculation.** Plain sentence per error kind with the cell that started it and how to fix it; circular reference shown as the path; Problems panel listing every error in the document. Trace view: tree of precedents and dependents across tables with values and the first error highlighted.
- **P11-S5 Spreadsheet editing.** Fill down/right, copy/paste of formulas with relative adjustment, sort rows (totals row stays), named ranges usable in formulas and fields, whole-column references, calc sync without a full workbook reload (deviation P3-S1).
- **P11-S6 Conditional formatting.** Rules per range (negative red or in brackets, above/below a number or a limit cell, between), on screen, PDF, LaTeX (cell colour), .docx (direct formatting) and .xlsx (native rules).

### Phase 12: LaTeX export (3 sessions)

- **P12-S1 Text, structure and pages.** `ledger-latex` crate (no egui), File > Export LaTeX writes a folder: `report.tex`, `figures/` and a short README with the compile command (`lualatex report.tex`, twice for references). Preamble from the document's styles (macros per style), `fontspec` with Libertinus, `geometry` per section, `pdflscape`, `fancyhdr` headers and footers, `enumitem` lists, footnotes, `\label`/`\ref`, TOC, lists of tables and figures, `hyperref`. Escaping of `\ & % $ # _ { } ~ ^`. Readable source: one paragraph per line block, comments marking each Ledger block id.
- **P12-S2 Tables and charts.** `xltabular` (or `longtable`) with `X` columns at weight ratios, repeated header rows, `\multicolumn` for merged headers, `colortbl` shading, rules from border presets, totals row, unit caption, right-aligned numbers as shown values; charts and images as PDF through `svg2pdf` in `figures/`; two-column rows as `minipage`s.
- **P12-S3 Compile check in CI.** CI installs Tectonic (small, downloads packages once, cached) and compiles the exported sample and a stress document; tests fail on any LaTeX error or overfull table. Visual check: page count equal to the Typst PDF, and `pdftotext -layout` of both PDFs compared for the same table rows (D7 holds for the LaTeX PDF too).

### Phase 13: Import (3 sessions)

- **P13-S1 .xlsx import, full.** Formulas (A1 to id references), cross-sheet references become cross-table references, number formats, merged header cells, column widths as weights, bold and shading; sheet chooser with a row range; import report of what was not brought in.
- **P13-S2 .docx import (one-time move of the current report).** Paragraphs and runs, styles mapped to Ledger styles, lists, tables as presentation tables with numbers detected so "make computational" works, images, sections, headers and footers, footnotes; anything outside the D6 rules (text boxes, wrapped images) becomes the nearest allowed form and is listed in the import report.
- **P13-S3 Charts from Word and rich paste.** Embedded Word/Excel charts (chart XML with cached data) become a computational table plus a bound chart. Paste HTML from Word, Excel and browsers: styled text, lists and tables.

### Phase 14: Excel and Word export completeness (3 sessions)

Lower priority than PDF: colleagues rarely edit Word files.

- **P14-S1 Real-Office check script.** `scripts/office_check.ps1` for the owner's Windows PC: opens every export of a fixed corpus in Excel and Word through COM, records repair prompts, lets Excel recalculate and compares each value with Ledger's, and writes a pass/fail report to paste into the PR. LibreOffice headless conversion in CI as the earlier, cheaper check. Run it once right after P9-S1 as well, so problems surface early.
- **P14-S2 .xlsx completeness.** Column widths from weights, lakh/crore codes, limit lines, named ranges, conditional formats.
- **P14-S3 .docx completeness.** Styles as Word styles, lists as numbering, images, captions, cross-references, footnotes, TOC field, sections, rich headers and footers, minimum column widths so digits never wrap. Charts stay pictures (native Word charts: Later).

### Phase 15: Performance on big documents (3 sessions)

- **P15-S1 Benchmark corpus and budgets.** Generator for a 200-page report (100 tables, 50,000 cells, 40 charts, 30 images). Budgets: open under 2 s, keystroke under 50 ms, cell edit to every dependent updated under 100 ms, autosave never blocks typing. `cargo bench` plus a CI check at 2x the budget. Can run any time; useful before P8-S3.
- **P15-S2 Incremental pipeline. Opus.** Why Opus: caching across calc, chart rendering, Typst compile and the page editor on worker threads, where a stale cache shows a wrong number, the one failure this product cannot have. Memoised per-block Typst source and chart SVG keyed by inputs; only changed tables resynced to IronCalc; visible pages first; a debug-build check that compares incremental output with a full rebuild.
- **P15-S3 Large tables and memory.** 5,000 x 100 cell tables scroll smoothly; undo and image memory bounded; startup time of the portable exe.

### Phase 16: Accessibility, language and platforms (4 sessions)

- **P16-S1 Accessibility.** Every control usable by keyboard (dialogs, grid, page editor); AccessKit names and roles complete, checked with NVDA (Windows) and VoiceOver (macOS); document text readable by a screen reader; UI scale and high-contrast theme. Tagged PDF is in P10-S2.
- **P16-S2 Spell check and language.** Hunspell dictionaries (English first), per-document language; Bangla text and digits if needed (open question 1).
- **P16-S3 macOS.** Cmd shortcuts and native menu bar, `.app` bundle with `.ldg` association, Retina, CI tests on `macos-latest`; signing and notarisation if there is an Apple developer account.
- **P16-S4 Linux.** Wayland and X11, `.desktop` file and MIME type, AppImage or Flatpak; fonts and portal dialogs on GNOME and KDE.

### Phase 17: Release and updates (2 sessions)

- **P17-S1 Release pipeline.** SemVer for the app (file format version separate), `CHANGELOG.md`, tag push builds all platforms and publishes a GitHub Release with SHA-256 sums; per-user Windows installer (`cargo-wix`, no admin) beside the portable zip, with `.ldg` association; code signing if a certificate is bought. Release checklist: full tests, finish-line tests, fixture corpus, PDF text goldens, LaTeX compile, Office check, budgets.
- **P17-S2 Update notice.** Opt-in check against GitHub Releases on start (at most daily, nothing sent but the request); "Version X is available" with notes; for the portable build, download, checksum check, replace on restart. Crash logs stay local; a "Copy crash report" button.

## Order of priority

| Order | Phase | Why here |
| --- | --- | --- |
| 1 | P7 Never lose work | Cheapest and most important |
| 2 | P8 Editing on the page | Owner's decision (D5); every later feature builds its UI once, on the page |
| 2 (parallel) | P11 Spreadsheet depth | Other crates, so it runs alongside P8; protects numbers |
| 3 | P9 Structure and monthly cycle | Styles, lists, images, sections, roll-forward: the monthly report needs them |
| 4 | P10 PDF fidelity | PDF is what readers get; P10-S1 can start any time after P7 |
| 5 | P12 LaTeX export | Needs P9's structure to be worth exporting; D6 rules keep it cheap |
| 6 | P13 Import | One-time move of the current Word report and Excel workbooks |
| 7 | P15 Performance | P15-S1 early (before P8-S3); the rest once features settle |
| 8 | P14 Word/Excel completeness | Rarely edited by others |
| 9 | P16, P17 | Before others use it beyond the owner |

## Testing strategy

| Layer | What | Where |
| --- | --- | --- |
| Model | Unit tests per command; property tests: random sequences undo to the original, references survive any insert/delete/move | `ledger-model/tests` |
| Calculation | Function coverage suite (one test per supported function, Microsoft's documented examples); a fixture workbook with made-up numbers whose expected values the owner computes once in real Excel | `ledger-calc/tests` |
| Layout | Typst source snapshots; page count and block positions; a few pages compared to reference PNGs with a pixel tolerance | `ledger-layout/tests` |
| PDF text | `pdftotext -layout` goldens per fixture report: each table row one line, columns aligned (D7); structure tree goldens for tagged PDF | `ledger-layout/tests/pdftext` |
| LaTeX | Exported sample and stress document compile with Tectonic in CI without errors; same page count and table text as the Typst PDF | `ledger-latex/tests` |
| UI | `egui_kittest` by accessible name; logic in `Session` so most tests need no window | `ledger-app/tests` |
| Files | Fixture corpus per format version; fuzzed loader never panics; save failure paths | `ledger-io/tests`, `fuzz/` |
| Interop | Round trips (ldg to xlsx to ldg, ldg to docx to ldg); OOXML schema check; LibreOffice headless; real-Office script on the owner's PC before each release | `ledger-app/tests`, `scripts/` |
| Performance | Budgets in CI at 2x tolerance | `benches/` |

The 7 prototype finish-line tests from the spec stay in the suite and are the first thing every release checks.

## Risks

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Typst recompile too slow for typing on long documents | Laggy editing on the page | P8-S1 measures it early and picks a fix: compile only the changed pages, or draw the edited paragraph from a quick single-paragraph compile until the full one lands; P15-S2 caching |
| Typst span mapping not fine enough for caret placement in every construct (tables, fields, footnotes) | Caret in the wrong place | P8-S1 tests each block type; fall back to own hit boxes for objects |
| LaTeX output differs from the Typst PDF (line and page breaks) | Two slightly different documents | D6 rules keep features mappable; accept different line breaks, test same content and table text, not same pages |
| `pdftotext -layout` cannot keep wrapped or merged cells on one line | D7 only partly met | Tagged PDF (P10-S2) gives readers real table structure; record what stays imperfect |
| IronCalc lacks functions or differs from Excel | Wrong or missing results | Coverage suite (P11-S1); adapter functions; upstream contributions; Excel-checked fixture |
| Typst or IronCalc API changes on upgrade | Breaking sessions | Each behind one crate; upgrades in a dedicated session with the full suite |
| .docx import long tail | Imported report looks off | One-time move only; import report lists everything changed |
| Cache bugs show stale numbers | Wrong figures in a board memo | Debug-build comparison against a full rebuild |
| Scope creep toward a full Word clone | Never stable | Out-of-scope list; D6 rules; each phase has a finish line |

## Open questions for the owner

1. **Bangla:** is Bangla text or digits needed anywhere in reports? It affects fonts, the LaTeX engine choice and number formats.
2. **LaTeX use:** is the `.tex` file for someone to edit by hand (clean, readable source matters), for a journal or system that requires LaTeX (a specific class or template?), or for archiving? Is LuaLaTeX acceptable as the engine?
3. **PDF text:** which viewer or tool will read the text out of the PDF (a text viewer after `pdftotext`, copy from Adobe Reader, a bank system that parses PDFs)? The test should match it.
4. **PDF/A:** do reports need to meet an archiving standard (PDF/A) for the bank or regulator?
5. **Roll-forward:** which parts change each month: only input cells, or also commentary text and chart titles? Should last month's values be kept beside this month's automatically?
6. **Platforms and signing:** is Windows enough for now? Is a paid code-signing certificate acceptable, or do unsigned portable builds stay?
7. **Others using it:** will colleagues install Ledger (raises P16/P17 and IT approval questions), or is it for you alone for now?
8. **Out of scope check:** confirm that comments, track changes and collaboration stay out.
