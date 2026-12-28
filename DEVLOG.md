# Dev log

Newest first. One entry per session.

## 2026-12-28 · P17-S2 Update notice

Result: File > Help: check for updates, check at start (off by default, at most daily) and copy the crash report. A portable Windows copy can download the release, check its SHA-256 sum and replace itself; other copies open the download page.

| Item | Result |
| --- | --- |
| Newer version offered; damaged download changes nothing | pass (fake network) |
| Against a real GitHub release | **not run**: there is no release yet |

Findings: the sums catch a damaged download, not a forged release, since nothing is signed. Phases 16 and 17 complete; that is the end of the roadmap.

## 2026-12-28 · P17-S1 Release pipeline

Result: pushing a `v<version>` tag runs all of CI, builds every platform and publishes a GitHub Release with SHA-256 sums. Windows also gets a per-user installer (no admin) that opens `.ldg` files. `CHANGELOG.md`, `docs/RELEASE.md`. No tag was pushed.

| Item | Result |
| --- | --- |
| Installer builds, installs and uninstalls on windows-latest | CI |
| Release workflow run | **not run**: needs the owner's tag |

Findings: WiX 4 instead of `cargo-wix` (per-user scope is direct). Nothing is code signed.

## 2026-12-28 · P16-S4 Linux

Result: an AppImage, a `.desktop` file, the `.ldg` file type and `install.sh` (per user, no root) in the Linux build; the window's app id matches the desktop file. Wayland, X11 and the portal file dialogs were already on.

| Item | Result |
| --- | --- |
| AppImage builds and opens a window in CI | CI |
| GNOME and KDE desktops by hand | **not run** |

## 2026-12-28 · P16-S3 macOS

Result: `Ledger.app` with the `.ldg` file type (`scripts/macos_bundle.sh`), a native menu bar, documents opened from Finder (asking about unsaved changes first), Ctrl+Tab for the data view, and a `macos` CI job that runs the tests and opens a document through the app.

| Item | Result |
| --- | --- |
| Tests and Finder open on macos-latest | CI |
| A real Mac, VoiceOver | **not run** |

Findings: unsigned (no Apple developer account), so the first start needs right-click > Open. "Quit" from the Dock skips the unsaved changes question; autosave recovery covers it. Settings and logs go to `~/Library/Application Support/Ledger`.

## 2026-12-28 · P16-S2 Spell check

Result: misspelled words have a red wavy underline on the page. Right-click gives suggestions, Ignore word and Add to dictionary (`words.txt` in the profile folder). Review tab: next misspelling, English (UK, the default), English (US) or none, saved per document.

| Item | Result |
| --- | --- |
| UK and US spelling, added words kept, correction is one undo step | pass |
| Language saved in the `.ldg` | pass |

Findings: `spellbook` reads the SCOWL Hunspell dictionaries, built into the executable (about 1.1 MB). Paragraphs and headings are checked; table cells, footnotes and the classic block column are not.

## 2026-12-28 · P16-S1 Accessibility

Result: View > Appearance sets the interface size (90% to 175%) and a high-contrast theme, kept in the profile folder. `tests/access.rs` checks that every control on every ribbon tab, the classic menus, the main dialogs and side panes has a name.

| Item | Result |
| --- | --- |
| No unnamed controls | pass |
| Size and contrast change and are kept | pass |
| NVDA, VoiceOver | **not run**: on the owner's checklist |

Findings: dialogs already close on Escape and the ribbon is reachable with Alt. Resizing a column by dragging has no keyboard equivalent on the page; Table properties sets widths.

## 2026-12-28 · P14-S3 Word export completeness

Result: the .docx now has the header's logo and the page watermark. Styles, numbering, images, captions, cross-references, footnotes, contents field, sections, headers and footers and no-wrap column widths were already done in Phase 9. Phases 18 and 14 complete.

| Item | Result |
| --- | --- |
| Logo and watermark in every header, shown by LibreOffice | pass |
| Real Word | **not run**: run `scripts/office_check.ps1` |

Findings: docx-rs has no shapes, so the watermark is added to the header parts after packing. One watermark for the whole document: a section's own watermark is not exported. Charts stay pictures.

## 2026-12-28 · P14-S2 Excel export completeness

Result: the .xlsx export now has column widths from the table's own widths, lakh/crore grouping, thousand and million units, chart limit lines and named ranges (conditional formats were already there).

| Item | Result |
| --- | --- |
| Names, limit line, widths and unit scaling in the workbook | pass |
| LibreOffice shows lakh grouping and million figures | pass |
| Real Excel | **not run**: run `scripts/office_check.ps1` |

Findings: Excel cannot divide by lakh or crore, so those units keep the full figure. A negative figure has Excel's own grouping. A limit line is a helper column beside the table; bar and pie charts have none.

## 2026-12-28 · P14-S1 Real-Office check

Result: `scripts/office_check.ps1` opens Ledger's exports in Excel and Word on a Windows PC and compares every formula cell. `ledger --office-corpus <folder>` writes the files. CI job `office` opens them in LibreOffice.

| Item | Result |
| --- | --- |
| Four documents (sample, board memo, comments and changes, large) convert in LibreOffice with no error cells | pass |
| Script parses (PowerShell 7.4); run against real Excel and Word | **not run**: needs the owner's PC |

Run: `powershell -ExecutionPolicy Bypass -File office_check.ps1 -Ledger .\ledger.exe`

## 2026-12-28 · P18-S3 Track Changes on page and exports

Result: the page shows changes (new text underlined, deleted struck, in the author's colour; changed cells show the old value). Review tab and a Changes pane: track on/off, accept or reject one or all, next/previous; View tab: markup, final, original. PDF options has "Show tracked changes"; Word export writes real revisions. Phase 18 complete.

| Item | Result |
| --- | --- |
| Page marks without changing the document's text positions | pass |
| Accept and reject from the pane and the Review tab | pass |
| PDF with markup; .docx with `w:ins`/`w:del` | pass (not checked in real Word) |

Findings: the original view is read-only. Added rows and columns are coloured; deleted ones are a struck line under the table. In Word, a deleted paragraph break is not marked, so accepting can leave an empty line. Added fields and footnotes are not coloured.

## 2026-12-28 · P18-S2 Track Changes model

Result: with tracking on, every edit to text, blocks, rows, columns and cells is recorded with author and time, and can be accepted or rejected one by one or all together. File format 12. No buttons yet (P18-S3).

| Item | Result |
| --- | --- |
| Random edits: text and figures are the same as without tracking; reject all, or one by one in any order, gives the original; accept keeps the document; undo restores both | pass (400 runs in the test; `long_search` found no more failures in 3 minutes on all cores) |
| Rows and columns brought back return to every total, chart, name and rule | pass |
| Saved, reopened and answered; pictures only in deleted text are kept | pass |
| Typing in the 200-page report | as fast as without tracking (628 and 638 ms for 63 letters, debug) |

Findings: records are net, so typing and deleting leaves nothing. Not tracked: page setup, styles, table looks, number formats, column widths, chart settings, moved rows and columns. A new period starts with all changes taken as accepted.

## 2026-12-28 · P18-S1 Comments

Result: comments on text and table cells with replies and resolve, a pane beside the page, highlights on the page, and Word comments in the .docx export. File format 11.

| Item | Result |
| --- | --- |
| A comment follows its text through typing, delete, undo, cut and move; a copy does not carry it | pass |
| A cell comment stays with its row and column by id; saved and reopened | pass |
| Word export has comments and replies | pass (schema not checked in real Word) |

Findings: a second comment cannot overlap the first. PDF annotations are not possible with typst-pdf. Word's "resolved" tick is written as "(Resolved)" text. Changes only to styles, names, rules, filters, sources or tabs did not count as unsaved; fixed.

## 2026-12-28 · P15-S3 Large tables

Result: a 5,000 x 100 table edits in 135 ms (was 640) and scrolls at 2 ms a frame in data view (was 42) and 29 ms in the block column (was 3 s). Phase 15 complete.

| Item | Result |
| --- | --- |
| Grid draws only rows in view; a long table's column widths come from its first 300 and last 20 rows | pass |
| Cells that are no formula go to the engine without rebuilding the table (`incremental.rs`, debug checks) | pass |
| Undo and image memory bounded | pass (already were) |
| Startup time of the portable exe | printed by the Windows CI job |

Findings: the data view copied the whole table every frame. A 5,000-row table printed on pages is still slow to lay out; not addressed.

## 2026-12-28 · P15-S2 Incremental pipeline

Result: a 200-page document shows its first page in 1.5 s (was 11.7 s); a row or column change no longer reloads the workbook (56 ms at 200 pages). Another document opened in the same window no longer shows the old pages while it is laid out.

| Item | Result |
| --- | --- |
| First pages equal those of the full layout, nothing moves when the rest arrives (`ledger-layout/tests/head.rs`) | pass |
| 2,160 random edits, row, column, filter and undo steps equal a new calculation (`ledger-calc/tests/incremental.rs`) | pass |
| Debug builds check carried-over values and sources against fresh ones | pass, all tests |
| Typing before the whole document is laid out (`tests/preview.rs`) | pass |

Findings: IronCalc ignores input into a cell inside a merged area, so the closed edges around a table are opened before cells move. IronCalc's own row operations are not used: comparing by position cannot leave a formula behind. A chart SVG cache was not worth it (0.1 ms each).

## 2026-12-28 · P15-S1 Speed budgets in CI

Result: CI job `speed` runs `crates/ledger-app/benches/budgets.rs` and fails at twice a budget (`docs/PERF.md`).

| Item | Result |
| --- | --- |
| Keystroke under 50 ms, cell edit under 100 ms, autosave does not block, open and calculate under 2 s | pass |
| First page of a 200-page document under 2 s | fail: 11 s, the whole document is laid out first (P15-S2) |

## 2026-12-28 · P13-S3 LaTeX compile check in CI

Result: a `latex` CI job compiles the sample, a stress document and a table document with XeLaTeX. Phase 13 complete.

| Item | Result |
| --- | --- |
| No LaTeX error, overfull box, missing character or unresolved reference | pass |
| Every table row on one line, cells in order, in both the LaTeX PDF and Ledger's | pass |

Findings: TeX Live from apt on Ubuntu 24.04 (the 22.04 one has an old `tabularray`), so Tectonic was not needed. MiKTeX on Windows not tried.

## 2026-12-28 · P13-S2 LaTeX tables and charts

Result: tables are `longtblr` with the column widths Typst measured; charts, shapes and SVG pictures are one-page PDFs in `figures/`.

| Item | Result |
| --- | --- |
| Header rows repeat, merged headers, totals, fills, edge lines, unit caption | pass (checked on the page image) |
| 80-row table, sample tables, chart, shape, two charts side by side compile, no overfull box | pass |

Findings: a fitted column is exactly as wide as its longest text, so the padding, not the column, makes room for the rules.

## 2026-12-28 · P13-S1 LaTeX export: text, structure and pages

Result: File > Export LaTeX writes `report.tex`, `fonts/`, `media/` and a README. New `ledger-latex` crate.

| Item | Result |
| --- | --- |
| Sample and stress document compile with XeLaTeX (TeX Live 2023) | pass (local; CI in S3) |
| `\ & % $ # _ { } ~ ^`, `--`, quotes and ৳ print as typed | pass |
| Styles, lists, footnotes, references, contents, sections, header, footer, watermark | pass |

Findings: tables, charts, shapes and SVG pictures are comments until S2. A landscape section sets the paper size instead of using `pdflscape`.

## 2026-12-28 · P10-S3 Markdown inside the PDF (D9)

Result: "Markdown text layer" in Export PDF with options (off by default): `report.md` is attached, and invisible marks (headings, bold and italic, bullets, table pipes) make `pdftotext -layout` read as Markdown.

| Item | Result |
| --- | --- |
| Extracted sample parses with `pulldown-cmark`: headings, bold, list item, all three tables | pass |
| Tags unchanged by the option (except the bullet, drawn as a shape); PDF/A-3b and PDF/UA-1 pass veraPDF | pass |
| Copy from Edge and Acrobat | not run; owner |

Findings: indentation from `-layout` has to be trimmed before the text is read as Markdown; a table with two header rows reads with its first header row as plain text. Mark size matters to poppler (8pt).

## 2026-12-28 · Markdown export (P13-S4, pulled into Phase 10)

Result: File > Export Markdown writes `name.md`, with charts as PNG and pictures in `name_files/`. New `ledger-layout/src/markdown.rs`.

| Item | Result |
| --- | --- |
| Sample golden, parsed back with `pulldown-cmark`: same headings, tables and rows; no formulas | pass |
| Markup-like text stays text; bold and footnotes read back; chart PNG written | pass |

Findings: merged headers fold into one row ("Outflow / Total"). Markdown has no pages, so page references show the label.

## 2026-12-28 · P10-S2 Tagged PDF and standards

Result: exports have a title and a creation date. File > Export PDF with options adds PDF/A (2b, or 3b when tables are attached), PDF/UA-1 and a page range; pictures and charts without text get their caption as alternative text.

| Item | Result |
| --- | --- |
| Tags (H1, Table, TH, TD, Figure), title, "Tagged: yes" read back with `pdfinfo` | pass |
| Sample and board memo pass veraPDF 1.28.2 for PDF/A-3b and PDF/UA-1 (CI runs it) | pass |
| Page range keeps only those pages; bad ranges refused | pass |
| Bookmarks from headings (Typst default) | not separately tested |
| Copy and screen reader checks in Edge and Acrobat | not run; owner |

Findings: Typst cannot tag a PDF with pages left out, so a page range is untagged and cannot be PDF/UA.

## 2026-12-28 · P12-S6 HTML templates: tables and placeholders
Result: template tables keep header rows, column widths, lines and backgrounds; `data-ledger-table`, `data-ledger-name`, `{{name}}` and `data-ledger-chart` make a template live. Phase 12 is complete.

| Acceptance | |
| --- | --- |
| Table widths, lines, fills; computational table with formulas; field and chart bound to it | pass (`html_import`) |
| Sample templates, Chromium vs Ledger, pixels differing: memo 4.0%, newsletter 3.1%, statement 11.1% | recorded (`docs/html-templates/`) |

Findings: fixed a bug since P9-S4: list bullets and numbers showed with a stray `|` in the page view and PDF. Table rows are tighter than in a browser (Ledger's cell padding is fixed), which is most of the statement's difference; boxes have fixed padding; fonts are the two bundled ones.

## 2026-12-28 · P12-S5 HTML templates: styles and pages
Result: File > Import HTML template opens an `.html` file and its CSS as a new document with its page size and margins, named styles, header and footer, lists, pictures and two-picture rows.

| Acceptance | |
| --- | --- |
| `@page`, computed styles of headings, `p` and classes, box background and border | pass (`html_import`) |
| Header/footer with `{{date}}`, `{{page}}`; two pictures in a flex row side by side | pass |
| Report lists what was left out; files outside the template's folder are not read; nothing is downloaded | pass |

Findings: own small CSS reader instead of `lightningcss`. Template fonts are not stored (Ledger has only its two bundled fonts); the report names them. Two columns of text are placed one after the other. Table cell styles and placeholders come with S6.

## 2026-12-28 · P12-S4 Charts from Word and rich paste
Result: a Word chart imports as a computational data table (not on the page) plus a bound chart; on the page, HTML from Word, Excel or a browser pastes with styles, headings, lists, links and tables.

| Acceptance | |
| --- | --- |
| Word chart: saved numbers, kind, title, legend, width, second axis | pass (`word_import`) |
| Paste HTML: styles, links, Word and HTML lists, Excel range as table, one undo | pass (`rich_paste`) |
| Stale or unformatted HTML pastes as plain text | pass |

Findings: not tried with a real Word file or Windows clipboard. Pasted styles come from tags and inline CSS only (Excel cell classes are not read). Classic layout and table-cell paste stay plain text. Pictures in pasted HTML are left out.

## 2026-12-28 · P12-S7 Linked data tables

Result: done. Data view: "New table from file", "Link to file" and "Refresh all" with the link status on the tab. A link can add and remove rows to match the file and refresh when the document opens. Cells names or Excel tables can be given instead of a cell range. Calculated columns and totals follow new rows.

| Acceptance | Result |
| --- | --- |
| Rows added and removed, totals include them, `#REF!` explained, one undo | pass (`ledger-app/tests/refresh.rs`) |
| New table from a file, refresh on open, missing file shown | pass |

Findings: charts keep their old rows when rows are added. The data view buttons have no UI test.

## 2026-12-28 · P12-S3 Refresh data from a file

Result: done. Table Design > Link to file ties a table to a workbook sheet (or range) or a CSV file, with `*` for the newest file. References > Refresh data reads it: columns by heading, rows by the label column, typed cells only, one undo step, with a list of what changed or could not be matched. File format 10.

| Acceptance | Result |
| --- | --- |
| Rows and columns found after moving, formulas untouched, undo | pass (`ledger-app/tests/refresh.rs`) |
| Link saved; workbook and CSV sources | pass |

Findings: the dialog has no UI test. The owner has not yet said where monthly numbers come from.

## 2026-12-28 · P12-S2 Excel import, full

Result: done. Import Excel sheets now asks which sheets and rows, and brings formulas (as table references, across sheets, named ranges), number formats, fills, alignment, header merges, column widths and total rows. A formula Ledger cannot keep, or would compute differently, keeps Excel's value and is listed.

| Acceptance | Result |
| --- | --- |
| Formulas and looks come in, one undo step | pass (`ledger-app/tests/excel_import.rs`) |
| Ledger's own Excel export keeps every formula | pass |

Findings: bold inside a table is not kept (Ledger has no bold cells). `.xls`/`.ods` give values and formulas only.

## 2026-12-28 · P12-S1 Word import

Result: done. File > Import Word document opens a .docx as a new unsaved document: headings and styles, lists, tables (presentation, numbers kept as typed), pictures, footnotes, sections, header, footer, watermark, contents and links. A report lists what changed or was left out. "Make computational" now reads "(1,234)", "12.5%" and lakh numbers with a matching format.

| Acceptance | Result |
| --- | --- |
| A Word report comes in with its structure, lays out, saves | pass (`ledger-app/tests/word_import.rs`) |
| Ledger's own Word export imports again | pass |

Findings: not tried on a file made by real Word; the owner's report is the real test. Charts wait for P12-S4.

## 2026-12-27 · P11-S10 Data view

Result: done; Phase 11 complete. View > Data view (Ctrl+Tab): every table as a sheet tab; add, rename, colour, reorder, delete (says who uses it first); "Place on page"; "Go to" a referenced data table; formulas take clicks from another tab. File format 9.

| Acceptance | Result |
| --- | --- |
| Data tables calculate, place on the page, undo, save | pass (`ledger-app/tests/data_view.rs`) |
| The view adds and places a table | pass |
| Screenshot: `docs/screenshots/p11-s10-data-view.png` | attached |

Findings: clicking cells on another tab while typing a formula is not covered by a test.

## 2026-12-27 · P11-S9 Non-printing tables

Result: done. Table Design > Show in print; off leaves the table out of the page, PDF, Word and text export, while formulas, fields and charts still use it. View > Non-printing tables switches it back. Excel export keeps every table. File format 8.

| Acceptance | Result |
| --- | --- |
| Hidden table is not printed, values still reach a formula, saved | pass (`ledger-app/tests/print.rs`) |

Findings: the page view shows what prints, so the hatched mark is in the classic view only.

## 2026-12-27 · P11-S8 Sheet view

Result: done. Table Design > Sheet view: full-window table with frozen header rows and columns, zoom, column widths, sort and filter from the column head, filtered or full printing. File format 7.

| Acceptance | Result |
| --- | --- |
| Filters hide rows, SUBTOTAL and print follow, undo works | pass (`ledger-app/tests/sheet_view.rs`) |
| The view opens, shows cells and closes | pass |

Findings: IronCalc leaves hidden rows out only for SUBTOTAL 101-111, so 1-11 are rewritten. Not tried by hand on a real window.

## 2026-12-27 · P11-S7 Conditional formatting

Result: done. Table Design > Conditional format: negative, above, below, between; limits are numbers or cells; text or fill colour on screen, PDF, .docx and .xlsx (native rules). File format 6.

| Acceptance | Result |
| --- | --- |
| Rules follow values, limit cells and inserted rows | pass (`ledger-app/tests/rules.rs`) |
| Saved and exported | pass |

Findings: P11-S6 did not write named ranges to the file; fixed here with a save and reopen test.

## 2026-12-27 · P11-S6 Spreadsheet editing

Result: done. Fill down and right (Ctrl+D, Ctrl+R), cell copy and paste with moving formulas, sort rows, named ranges (References > Names), whole columns, `$`. File format 5.

| Acceptance | Result |
| --- | --- |
| Fill, copy and sort are one undo step each | pass (`ledger-app/tests/sheet_edit.rs`) |
| Names and whole columns calculate and follow new rows | pass |

Findings: a whole column means body rows only; `$` was dropped before this session and is kept from now on.

## 2026-12-27 · P11-S5 Errors and Trace Calculation

Result: each error note says what happened, where it started and how to fix it. Review > Problems lists every error; Trace calculation shows what a cell uses or what uses it, across tables.

| Item | Result |
| --- | --- |
| Plain note per error kind; circular loop shown as a path | pass (`ledger-app/tests/problems.rs`) |
| Problems panel, errors that start in the cell first | pass |
| Trace tree with values, error source marked, go to cell | pass |

Findings: cells reached only through OFFSET or INDIRECT are not in the trace or the loop path.

## 2026-12-27 · P11-S4 Spills, `A1#`, OFFSET and INDIRECT

Result: a formula with several results fills the blank cells beside it, on screen, page, charts, Word, Excel and copied text. The rules are decision D8 in `docs/SPEC.md`.

| Item | Result |
| --- | --- |
| Spill, `#SPILL!` with what is in the way, total row, table edge, `A1#` by id | pass (`ledger-calc/tests/spill.rs`) |
| OFFSET, INDIRECT by table name, past the edge is `#REF!` | pass |
| TODAY and NOW: report date, else this computer's date and time zone (was UTC) | pass |
| Excel's saved spilled results, cell by cell | pass but for named formulas (S6) and references past the table's edge (D8) |
| Page, chart, Word, Excel, New period | pass (`ledger-app/tests/spill.rs`) |

Findings: fixed-decimal cells did not round array results; they do now. FORMULATEXT shows what was typed, but FORMULATEXT(OFFSET(...)) still shows the engine's text. An error inside an array makes the whole result that error (engine). IronCalc's sheets now carry the table names, so `Rates!A:A` works too, but as text: a rename breaks it until S6.

## 2026-12-27 · P11-S3 AGGREGATE and the Celsius fix

Result: AGGREGATE works (rewritten to SUM, SUBTOTAL, LARGE and so on). Converting into Celsius is right again: IronCalc subtracted 273.5, so every conversion to "C" was 0.35 low (68 F gave 19.65). Date, time and financial results were already compared with Excel's in S2.

| Item | Result |
| --- | --- |
| Microsoft's AGGREGATE examples, CONVERT into Celsius | pass |
| Date, time and financial families against Excel | pass (S2's workbooks) |

Findings: dates typed as text (DAYS, NETWORKDAYS.INTL holidays, DATEVALUE without a year) are still not read; the engine does that, not the adapter. AGGREGATE needs its function number and option typed as numbers. A unit for CONVERT given by a cell still hits the engine's Celsius bug.

## 2026-12-27 · P11-S2 Results checked against Excel

Result: 71,000 formula results saved by Excel (IronCalc's test workbooks, now in `ledger-calc/tests/excel/`) are compared in CI; all but 80 match. Fixed: FORMULATEXT showed internal sheet names; `A1:CHOOSE(...)` in the own table is now read.

| Item | Result |
| --- | --- |
| Math, statistical, logical, information, lookup, text, and the other families | compared |
| Adapter differences fixed | pass |

Findings: what differs is names and whole columns (S6), `A1#` and INDIRECT to another sheet (S4), and float noise near zero. Array formulas are not compared (S4). No real engine bug new to report beyond S1's list. No workbook of our own saved by Excel: the public ones cover the same ground.

## 2026-12-27 · P11-S1 Function coverage suite

Result: every Excel function is listed with its status in `docs/FUNCTIONS.md` (525: 497 work, 3 not supported yet, 25 out of scope). A missing one shows `#N/IMPL!` "not supported yet: NAME" instead of `#NAME?`. IronCalc 0.9.1 is the newest release, so there is nothing to upgrade.

| Item | Result |
| --- | --- |
| Every supported function has a case (11 volatile or unfit ones excepted), about 1,000 cases, run in CI | pass |
| Most cases are Microsoft's own examples; where a page has none to take over, made-up ones (`basics.txt`) | pass |
| Missing function named, also in cells that use it | pass |

Findings: 52 cases differ in Ledger (21 functions), listed in `differences.tsv` and FUNCTIONS.md; the worst is CONVERT from Fahrenheit (68 F gives 19.65 C). Another 22 are slips on Microsoft's pages or in taking them over.

## 2026-12-02 · P9-S12 Cell formatting buttons

Result: Table Design tab, for the selected cells: Number group (Currency in Taka, Percent, Comma style, Increase and Decrease decimals, Lakh and crore grouping, Zero as dash; each works from the format the cell shows now), Borders group (bottom, top, left, right, outside, inside, all, none, drawn with the pen chosen in Borders…: solid, dashed, dotted or double, ½ to 2¼ pt, any colour), Fill colour… (theme and recent colours, any hex) and No fill, Copy and Paste cell format. Stored on the cell (`fill`, `borders`) over the table's shading and borders; each button is one undo step.

| Item | Result |
| --- | --- |
| Number steps, fill, single, dashed and double lines in Typst, PDF, Word (`w:shd`, `w:val="double"`), Excel (`styles.xml`), saved and reopened; painter and undo (`tests/cell_format.rs`) | pass |
| Decimal, lakh and dash steps keep literals and sections (`cell_format.rs` unit test) | pass |
| Buttons and Fill colour dialog drive the grid selection | pass |
| Screenshot: `docs/screenshots/p9-s12-cell-format.png` (Taka currency, fills, total lines, link, callout) | attached |

Findings: Home has no room left for KeyTips, so the buttons are on Table Design only (deviation logged). Typst has no double stroke: a double top or bottom edge is the edge plus a line 2 pt inside; double left or right prints single. Recent fill colours last for the session.

## 2026-12-02 · P9-S11 Hyperlinks, symbols and shapes

Result: Insert > Link… (Ctrl+K) links text to a web or mail address, a file or a heading in the document (blue and underlined, live in the PDF and in Word, kept through copy and paste between documents), Remove link, Open link. Insert > Symbol…: currency (৳ ₹ € £ …), arrows, maths and other signs, search by name, recent symbols. Insert > Shapes: rectangle, rounded box, line, arrow, callout with fill, outline, text and position, drawn by Typst; Word gets them as pictures; Shape properties edits one.

| Item | Result |
| --- | --- |
| Web, file and heading links in Typst, PDF (`/URI`), Word (`w:hyperlink`, anchor to the heading's bookmark), saved and reopened; copy to another document keeps targets (`tests/insert.rs`) | pass |
| Every offered symbol has a glyph in a bundled font; ৳ prints with its own font | pass |
| Five shapes compile, export to Word as pictures, round-trip, need a format 4 reader | pass |
| Link, Symbol and Shape dialogs on the page | pass |

Findings: ৳ is in neither Source Sans 3 nor Typst's fonts: a one-glyph subset of Noto Sans Bengali (OFL) is bundled for Typst, charts and egui; Source Sans 3 is now egui's fallback for the other symbols. Links are numbers into `Document::links` so `TextStyle` stays `Copy`. Recent symbols last for the session only. The page view does not follow a link on click: use Open link. `tab_in_a_list_item_changes_its_level` waited one frame too few under load; fixed.

## 2026-12-02 · P9-S10 Direct text formatting

Result: Home > Font: Font… dialog (family from the document's font list, size, colour, highlight, strikethrough, super- and subscript), Grow and Shrink font in Word's size steps, Strikethrough, Superscript, Subscript, Highlight, UPPER, lower and Title Case, Clear formatting; Copy format and Paste format (the format painter, as two commands). Layout > Paragraph: Paragraph… dialog (line spacing, space before and after, left and first-line indent, shading, border), line spacing 1.0 to 2.0, indent, border. Stored on runs (`TextStyle`) and `Paragraph::format` on top of the style; Clear formatting returns both to the style in one undo step.

| Item | Result |
| --- | --- |
| Typst output for every property, PDF compiles; Word gets font, size, colour, strike, superscript, line and space (`tests/direct.rs`) | pass |
| Clear formatting over two paragraphs is one undo step; change case keeps the length | pass |
| Grow twice and the format painter on the page (`tests/direct.rs`) | pass |

Findings: `#set` rules in markup need a `;` before the next `#`. Word gets no paragraph shading or border yet (docx-rs has none for paragraphs); highlight goes to Word as run shading (any colour). The classic block column does not show the new looks. KeyTips now also use punctuation keys and spare letters; the Blocks group moved to Layout so Home fits.

## 2026-12-02 · P9-S9 Templates and find/replace

Result: File > New from template offers the built-in "Monthly board memo" (memo header block To/From/Date/Subject, purpose, a live position table with a check row and inputs to clear on roll forward, a sentence quoting the total, recommendation; made-up figures) or a `.ldgt` file; File > Save as template writes one (same format as `.ldg`). Template paragraphs carry a prompt, shown greyed while empty and listed before an export. Home > Find and replace searches paragraph, heading, caption and footnote text and typed text cells, never values, numbers or formulas; Replace all is one undo step.

| Item | Result |
| --- | --- |
| Board memo compiles to PDF, its check row is green, the field shows the total in million, 3 prompts listed until written (`tests/templates.rs`) | pass |
| Template file round trip: new document is unsaved and keeps prompts | pass |
| Find/replace: title, typed cell, text and footnote found; values and formulas not; match case; one undo step | pass |
| New from template and Find and replace through the ribbon (`tests/ribbon.rs`) | pass |

Findings: a match must lie inside one run of text (not across bold and plain). `FilePicker` moved from `app.rs` to `picker.rs`. Word gets an empty paragraph for an unfilled prompt.

## 2026-12-02 · P9-S8 Finance checks and display units

Result: a cell marked "Check cell (must be zero)" shows green at zero and red otherwise, on screen and on the page. Table style gets a footing check: the totals row must equal the sum of the rounded numbers shown above it. Every export (PDF, Excel, Word, text) first lists failing checks, totals that do not foot, error values and blank roll-forward inputs, with Go to and Export anyway. Display unit per table (Table style) and per document (Layout > Units): absolute, thousand, million, lakh, crore; only shown numbers change, and a table with no caption of its own gets "figures in million" and the like.

| Item | Result |
| --- | --- |
| Check cell green at zero, red when typed over, warning text, undo; PDF compiles with the green flag (`tests/checks.rs`) | pass |
| Footing: 1.004 + 2.004 shows 1.00, 2.00, total 3.01, flagged and listed; off when the option is off | pass |
| Units: million and lakh scale numbers and formula results, not percentages or headers; cells keep values; caption follows; table unit beats document unit | pass |
| Marks, footing and document unit survive save and open; export shows warnings first (`tests/ribbon.rs`) | pass |

Findings: the document unit lives in `Calc` (`doc_unit`), so `show::shown` needs no document; a change bumps every table's revision so cached page files rebuild. Fields in sentences show the cell as scaled. The Excel export keeps full values and formats (no unit scaling there yet).

## 2026-12-02 · P9-S7 Roll forward to next month

Result: File > New period from this file makes the next month's document: the report date moves a month on (a month end stays a month end), cells marked "Clear on roll forward" (Table Design tab, blue corner in the grid) are emptied but keep their format and mark, formulas, text, styles and charts stay; optionally each column with marked cells gets a "Previous" column of last month's values. TODAY() and NOW() give the report date, so a re-exported PDF never changes by itself. A checklist follows (blank inputs, error cells, Go to); Review > Compare with last month lists changed values and paragraphs, matched by id.

| Item | Result |
| --- | --- |
| Roll forward, fill inputs: totals, the sentence's field and the chart follow; TODAY() moves with the date (`tests/roll.rs`) | pass |
| Previous column holds values (formula results as numbers); marking is one undo step; the mark survives save and open | pass |
| Compare lists changed cells, not unchanged text; New period dialog and checklist through the ribbon (`tests/ribbon.rs`) | pass |

Findings: New period refuses an unsaved file, so last month's file keeps its figures; the new document has no file name until saved. TODAY()/NOW() are replaced by the date's serial number before IronCalc sees the formula (not inside strings); the Excel export keeps TODAY(). The roll mark shows in the classic grid only, not on the page.

## 2026-12-02 · P9-S6 Sections and page layout

Result: headers and footers have a left, centre and right part with the fields `{title}`, `{date}` (the new report date, "31 December 2026"), `{page}` and `{pages}`, a logo at the header's left, and page numbers in 1, i or I. A watermark (DRAFT, Confidential) per document or section. Insert > Section break starts pages with their own orientation, margins, header, footer, watermark and page number restart; Page setup on a selected section break edits it. Word gets real sections (size, orientation, margins, restart) and header parts with PAGE/NUMPAGES fields.

| Item | Result |
| --- | --- |
| Header parts with fields, watermark, landscape section numbered from 1, `{pages}` = all pages (`ledger-layout/tests/sections.rs`) | pass |
| Window compile inside a later section equals the full layout (page text and size) | pass |
| Page change with report date and logo is one undo step, bad date refused, section starts with the setup above (`tests/sections.rs`) | pass |
| Word: section ends, landscape last section, page number restart, header fields (`tests/sections.rs`) | pass |

Findings: section rules go in `main.typ` after the break's block (set rules inside a block file end with that file); a section switches off the header, footer and watermark it does not set. In Word, sections take the document's header and footer, the logo and watermark are not exported, and `{pages}` is NUMPAGES. The page setup form moved from `dialogs.rs` to `page_setup_ui.rs`.

## 2026-12-02 · P9-S5 Footnotes, table of contents, lists of tables and figures

Result: References > Footnote… inserts a footnote at the caret (or edits the one beside it); Typst numbers it and sets it at the page foot, Word gets real footnotes. References > Table of contents, List of tables, List of figures insert a contents block: one line per heading (levels 1-3) or caption, dot leaders and the page; a click on a line on the page goes there, and the PDF links each line. Word gets TOC fields (`\o "1-3"`, `\c "Table"`, `\c "Figure"`) with the lines filled in.

| Item | Result |
| --- | --- |
| Contents lines with pages, click leads to the heading, PDF links, notes at the foot (`ledger-layout/tests/notes.rs`) | pass |
| Window compile counts footnotes on and keeps earlier notes on its first page; pages equal the full layout | pass |
| Footnote insert, edit, undo; contents first; Word TOC and footnotes (`tests/notes.rs`) | pass |
| Speed check (P8-S1 report + contents, list of tables, captions, a footnote per section, "+st"): 187 pages, keystroke to screen 36 ms mean, 44 ms worst (plain report 27 ms), window pages equal the full layout | pass |

Findings: a footnote whose words Typst moves to the next page would break the window compile; footnote bodies carry a label so the layout knows each one's page, and the window sets those that land on its first page. Contents page numbers are filled by Typst (`context`), so in a window compile a contents block's pages update with the full layout that follows. The classic block column shows a footnote as `*` and no contents block.

## 2026-12-02 · P9-S4 Captions and cross-references

Result: captions on tables (above) and charts, pictures and two-column rows (below): References > Insert caption adds a Caption-style paragraph that shows "Table n: " or "Figure n: ", counted in document order. References > Cross-reference puts a reference at the caret to any heading or caption, showing its label, the heading text, or its page; a deleted target shows "[reference missing]". Word: `SEQ` fields inside `_Ref<id>` bookmarks (headings bookmarked too) and `REF`/`PAGEREF` fields with Ledger's value as the result.

| Item | Result |
| --- | --- |
| Labels count per kind, renumber after an insert, refs follow (`ledger-layout/tests/captions.rs`) | pass |
| Page reference shows the real page (Typst `query` on the block label) | pass |
| Caption placement, insert/undo of a reference, missing target (`tests/captions.rs`) | pass |
| Word bookmarks, `SEQ`, `REF`, `PAGEREF` (`tests/captions.rs`) | pass |
| Round trip and format 4 reader for refs (`ledger-io/tests/media.rs`) | pass |

Findings: a page reference is laid out by Typst (`context`), so during a window compile a target outside the window shows "?" until the full layout follows. Plain-text export shows "#" for page references. Captions are paragraphs, not Typst `figure`s, so they can be edited like any text and move with copy and paste.

## 2026-12-02 · P9-S3 Pictures

Result: PNG, JPEG and SVG pictures as blocks, or beside a chart or another picture in two columns. Insert > Pictures: Insert Picture (file), Paste Picture (clipboard), Picture Properties (width 5-100 %, alignment, description), Side by side. The Picture Format tab shows when a picture is selected; its width handles on the page work like a chart's. Pictures go to the PDF and Word at the same width. Format version 4: files stored once by content hash in `media/`; the minimum reader version rises only when a picture is shown.

| Item | Result |
| --- | --- |
| Insert, one file for equal bytes, properties, undo removes the file too (`tests/pictures.rs`) | pass |
| Word `w:drawing` with the file in `word/media`, PDF image (`tests/pictures.rs`) | pass |
| Save and open, unused pictures dropped, chart side still a bare id (`ledger-io/tests/media.rs`) | pass |
| Fixture `v4` opens (`ledger-io/tests/fixtures.rs`) | pass |

Findings: a missing picture file shows a grey "Picture missing" box instead of failing the page. Pasting needs a picture on the clipboard (`arboard`); pasted pictures arrive as PNG. The classic block column shows no pictures.

## 2026-12-02 · P9-S2 Lists

Result: paragraphs can be bulleted or numbered, four levels (1. a) i. 1)), with restart at 1 and continue-after-a-gap. Home > Lists: Bullets, Numbering, Increase/Decrease list level, Restart numbering, Continue numbering, on every paragraph the page selection touches. On the page Tab and Shift+Tab change the level, Enter continues the list and ends it on an empty item, Backspace at the start removes the marker. Numbers are computed once (`lists::markers`) for the page and Word; Word gets real numbering (bullets, and one numbering instance per restarted sequence).

| Item | Result |
| --- | --- |
| Markers, levels, restart/continue rules (`lists.rs` unit tests) | pass |
| Page: numbers shown, 7 mm per level, an inserted item renumbers the rest (`ledger-layout/tests/lists.rs`) | pass |
| Toggle on a selection, levels, undo; Enter and Backspace end the list (`tests/lists.rs`) | pass |
| Tab/Shift+Tab on the page change the level, no tab typed (`tests/page_typing.rs`) | pass |
| Word numbering with a restart after a gap (`tests/lists.rs`) | pass |

Findings: a block file now depends on document context (its list number), so `SourceCache` keys include it (`Ctx`); captions and footnote numbers (S4, S5) go the same way. The classic block column shows no markers. Tab outside a list still moves keyboard focus, as before.

## 2026-12-02 · P9-S1 Named styles and fonts

Result: a style sheet per document (Normal, Title, Subtitle, Heading 1-3, Caption, Note, Quote; Strong and Emphasis) with font (Libertinus Serif or the newly bundled Source Sans 3), size, colour, bold, italic, space before/after, indents, keep with next, alignment. Home > Styles applies a style; Format > Styles ("Styles…") changes one and every use follows (one undo step). The rules live in `main.typ` only, so a style change rebuilds no block file (it forces a full layout). Word gets real paragraph and character styles. Shift+Enter is a soft line break, Ctrl+Shift+Space a non-breaking space. Charts now use Source Sans 3.

| Item | Result |
| --- | --- |
| Title larger, Quote indented, a changed Title grows with no block file rebuilt; sans font in the PDF (`ledger-layout/tests/styles.rs`) | pass |
| Style set, changed to a heading, undone; sheet change undone (`tests/named_styles.rs`) | pass |
| Word: `pStyle Title`, `rStyle Strong`, styles in `styles.xml` (`tests/named_styles.rs`) | pass |
| Shift+Enter and Ctrl+Shift+Space on the page (`tests/page_typing.rs`) | pass |
| Snapshots updated (style rules, chart font) | pass |

Findings: Typst show-set rules on a label style the labelled block itself, so `#block[...] <s-title>` takes spacing, indent and keep-with-next. Normal has no left indent (Typst paragraphs have none; first-line indent works). Styled fonts do not show in the classic block column. `egui_kittest` panics on a missing glyph (U+2028 shows as a new line there now).

## 2026-12-01 · P8-S10 Contextual tabs, command search, KeyTips

Result: Table Design and Table Layout tabs appear (in the link colour) while a table is the selection, Chart Design and Chart Format while a chart or a two-chart row is; they leave with it. The table commands moved from Layout into them (rows and columns, move, merge, alignment and width; number format, style, properties); chart properties and "side by side"/"split" went to the chart tabs. A "Search commands" box in the tab row ranks the registry by letters in order, shows the hits in place of the body, and Enter runs the first enabled one. Alt (pressed and released alone) shows KeyTips on the tabs, then a letter shows the tab's button tips (first free letter of each name); Esc goes back one level. Every registry command is reachable by Alt, tab, button.

| Item | Result |
| --- | --- |
| Chart and table tabs appear and go with the selection, their buttons are there (`tests/ribbon.rs`) | pass |
| Search then Enter runs Undo; Alt, H, Undo tip runs it; Esc backs out (`tests/ribbon.rs`) | pass |
| Fuzzy ranking, unique tips per tab, tab set per selection (`commands.rs` unit tests) | pass |
| Screenshot of the ribbon at 1000 px (icon mode): `docs/screenshots/p8-s10-ribbon.png` | attached |
| Real Alt key on Windows (Alt can focus the system menu), look of the contextual tabs | not run; owner |

Findings: egui has no Alt key event, so KeyTips follow the Alt modifier going down and up with no other key between; while tips are on, keys and text are taken before the page sees them. Bold/italic/underline do not show their on-state in the ribbon yet.

## 2026-12-01 · P8-S9 Ribbon shell and command registry

Result: in page mode the menu bar and toolbar give way to a ribbon: Quick Access Toolbar (Save, Undo, Redo), tabs File (backstage: new, open, sample, recent, save, exports, import, quit), Home, Insert, Layout, References, Review, View, and a minimise button (a clicked tab peeks open until something runs). `commands.rs` registers every command once (action, name, icon, tab, group) with one `State::enabled` check; the ribbon reads it. Groups collapse to icon buttons below 1000 px and keep their accessible names. The classic block column keeps the old menus.

| Item | Result |
| --- | --- |
| Tabs show their groups; backstage lists file and export commands; minimise and expand; narrow window keeps names; Undo follows history (`tests/ribbon.rs`) | pass |
| Registry: each action and name once; disabled without a position (`commands.rs` unit tests) | pass |
| Windows look, real narrow-window collapse by eye | not run; owner |

Findings: the font set has no symbol glyphs and egui panics on a missing glyph, so icons are short Latin text. The classic menus still carry their own enabled checks (they go with the classic column); bold/italic buttons do not show their on-state yet.

## 2026-12-01 · P8-S8 Objects on the page; the page becomes the editor

Result: the app starts in page mode: the pages fill the window, the Outline (headings, click to go, drag one onto another to move its section) sits on the left, and the block column is gone (View > Classic block column brings it back). Commands (insert table, chart, page break, styles, undo) act at the page caret. Charts: click selects (shaded), the side handles change the width (one undo step), a drag moves the chart; tables are shaded when selected whole; page breaks show as a dotted "Page break" line. Zoom: Fit width, Two pages (pages side by side), 100%. Leftovers done: Up/Down from text into a table's cells, the page scrolls to the caret or cell the keys moved to, a press-and-drag right after a click selects by words, Ctrl+Up/Down by paragraph, Page Up/Down.

| Item | Result |
| --- | --- |
| Outline click, section drag and one undo; typing, page break, undo, heading style at the page caret (`tests/page_mode.rs`) | pass |
| Chart click, width handle, drag to move, one undo each; zoom fit and two pages with clicks on the right page; paragraph and Page keys; Up into a table; word drag; scroll to a cell 70 rows down | pass |
| Chart boxes and page-break marks in the layout (`tests/block_marks.rs`); `Layout::vertical` across block gaps (`tests/selection.rs`); `move_section`, `move_block_onto`, `set_chart_width` unit tests | pass |
| Screen reader, Windows scaling, the first start in page mode on the owner's machine | not run; owner |

Findings: `Layout::vertical` probed 1.5 pt beyond the line, so Up and Down could not cross the space between blocks; it now picks the nearest line, table or chart. The pane's page widget must cover every page rect (two-page view): a union of first and last page missed the right column. The block-column tests were not moved to the page: they run through the classic view (spec deviation). No section breaks yet (only page breaks).

## 2026-12-01 · P8-S7 Word-level keys and clipboard on the page

Result: the page now has the keys and mouse of a word processor. Ctrl+Left/Right move by word, Ctrl+Backspace/Delete remove one, Home/End go to the line's start or end (a wrapped line's end stays before its space), Ctrl+Home/End to the document's, all with Shift to select; Ctrl+A selects everything. Double click selects a word, triple click the paragraph. Dragging past the top or bottom edge scrolls. Selected text can be dragged to move it (Ctrl copies), one undo step. Right click: Cut, Copy, Paste, Select all. New: `page_words.rs` (word logic), `page_drop.rs` (move and copy), `Layout::line_edge`.

| Item | Result |
| --- | --- |
| Word, line and document keys, word delete, Select All (`tests/page_keys.rs`, `page_select` unit tests, `page_words` tests) | pass |
| Double and triple click; drag to move text with one undo; right-click menu (Cut, Select all); drag past the edge scrolls (`tests/page_keys.rs`) | pass |
| `Layout::line_edge` on a wrapped paragraph (`ledger-layout/tests/selection.rs`) | pass |
| Paste from the menu (needs the system clipboard), Ctrl+arrows on a Mac (Alt also jumps), dragging text between windows | not run; owner |

Findings: double click takes the word without its trailing space; dragging after a double click does not extend by whole words; Up/Down by paragraph and Page Up/Down are not done. Moving text inside a table cell and between a cell and the text is not part of this session.

## 2026-12-01 · P8-S6 Tables on the page

Result: table cells are edited on the page. A click selects a cell, a drag or Shift+click a range, arrows and Tab move, typing replaces, double-click or F2 edits in place (the block column's cell editor, drawn over the page cell), a click while a formula is typed points at the cell, column borders drag to new widths. Repeated header rows on later pages work like the first. Cells are found through invisible row marks the table helper places in each row (`hit.rs` `TableBox`). The block column and the page share one grid selection.

| Item | Result |
| --- | --- |
| Cell boxes on every page, repeated headers, empty cells (`tests/table_cells.rs`) | pass |
| Click and arrows, type and Enter (one undo), double-click and Escape, pointing `=B2`, text click leaves cells, header on page 2, border drag (one undo), Down out of the table and Escape (`tests/page_tables.rs`, 8) | pass |
| Speed: keystroke 28 (47) ms at 181 pages; full layout after 189 ms (`docs/PERF.md`) | within budget |

Findings: Up/Down from text skip over a table (the caret does not enter it); keys that move the cell off screen do not scroll the page yet. The cell editor's font matches the page only roughly for content-fitted tables that shrink. Double-click in debug UI tests needs a longer delay (slow frames).

## 2026-12-01 · P10-S1 Table text in extracted PDF

Result: `pdftotext -layout` now reads each table row on one line, cells apart (two spaces or more), numbers whole. Fixes in `prelude.typ`: gap between columns 1.5 em (was 0.8), no ligatures or hyphenation in tables, right-aligned (number) cells never wrap, cells align to the top so a row with a wrapped cell keeps its other cells on its first line. Every table is attached to the PDF as CSV (`pdf.attach`, shown values, one file per table). File > Export text writes the document as plain text: headings, paragraphs (fields as values), tables aligned with a rule under the header, charts as `[Chart: title]`. New `ledger-layout/src/extract.rs`.

| Item | Result |
| --- | --- |
| Sample and a stress table (nine 15-digit columns, negatives, dates, ligature words, wrapped text) read row by row; goldens `tests/pdftext/*.txt` (cells joined by ` \| `, so poppler's spacing does not matter) | pass |
| Attachments listed by `pdfdetach -list`; CSV content with commas quoted; plain-text export golden and field values; `export_text` writes a file | pass |
| CI installs poppler-utils; the golden tests skip without it locally, fail without it in CI | done |
| Copy from Edge, Acrobat Reader and SumatraPDF | not run; owner |

Findings: tables are wider on the page (gap 1.5 em), so content-fitted ones shrink their font a little sooner. A wrapped text cell still breaks across lines (the CSV and Export text are the guaranteed path). `pdfdetach -save` is switched off in this sandbox, so the CSV content is tested through `table_csv`, not read back from the PDF.

## 2026-12-01 · P8-S5 Styling, fields and IME on the page

Result: Ctrl+B/I/U and alignment (Ctrl+L/E/R, Justify) act on the page selection, across blocks, one undo step each (P8-S3 range commands); at a caret the style waits and applies to the next text typed there. Insert > Field puts a field at the page caret (replacing a selection); a field is one character, so the page selects, moves over and deletes it as a unit and shows its value, never `#`. Input methods: composing text is drawn at the caret with an underline and stays out of the document until committed (typed like text, one undo step); the caret rectangle goes to the OS so its candidate window sits beside it. Menus, shortcuts and the toolbar act on the page while it was the last thing clicked (`page_actions.rs`), else on the block column.

| Item | Result |
| --- | --- |
| Bold across blocks toggles and undoes; style at a caret; alignment over a selection; field insert, delete as one char, replace selection (`page_format.rs` tests) | pass |
| In the window: Ctrl+B on a selection and Ctrl+Z, Ctrl+B then typing, Ctrl+E over two paragraphs, preedit then commit with the caret rectangle reported (`tests/page_format.rs`) | pass |
| IME with a real input method, Windows | not run; owner |

Findings: the `#` of P3-S4 stays only in the block column's text box (it needs one character per field) and goes with that column in S8. egui draws text the loaded fonts lack as boxes: CJK composing text needs a system font (the app loads none; Typst's page has none either), so test with a CJK input method before relying on it.

## 2026-12-01 · P8-S4 Typing on the page

Result: the page view has a selection (`DocRange`, P8-S3) instead of a lone caret. Shift+arrows, Shift+click and dragging select within a page and across pages; Up and Down move by line through the layout, keeping the column and crossing page breaks; typing, Enter, Backspace and Delete replace or remove a selection; Ctrl+X/C/V cut, copy and paste (Ledger's own copy while the system clipboard still holds its text). One widget over all pages holds the keyboard, so focus survives pages coming and going. Each paragraph on a visible page is an accessible text node.

| Item | Result |
| --- | --- |
| Glyph and line boxes, selection boxes across blocks, Up/Down by line and across a page break (`ledger-layout/tests/selection.rs`) | pass |
| Shift+arrows across blocks, typing replaces, Backspace below a table selects it, Up/Down at the edges (`page_select.rs` tests) | pass |
| In the window: screen-reader text, Shift+arrows then typing, cut and paste with undo, a burst of keys with no drops, Shift+Down over a page break then Delete, drag to select (`tests/page_typing.rs`) | pass |
| Typing undo one step per word (unchanged); a replaced selection is two steps (delete, then typing) | as designed |
| IME, Windows screen reader, real clipboard | not run; owner (IME is S5) |

Findings: a click on the page's right edge can land on the pane's scroll bar, so tests click near the left of a line. Selected tables and charts are not shaded yet (S6, S8); dragging does not scroll the view (S7).

## 2026-12-01 · P8-S3 Document-wide positions and selection

Result: `DocPos { block, offset }` and `DocRange { anchor, focus }` in `ledger-model` (`range.rs`), with commands built on them: delete, bold/italic/underline toggle and alignment across blocks, each one undo step; copy and paste through `Fragment` (`fragment.rs`, JSON is Ledger's own clipboard format; pasted tables get new ids, a free name and formulas that follow). `Session::{delete_range, cut_range, copy_range, paste, paste_text, style_range, align_range}`; `clipboard.rs` makes plain text (tab-separated tables) and HTML and decides own format vs plain text on paste.

| Item | Result |
| --- | --- |
| Delete in one block, across blocks (ends join, first block keeps its kind), across a table, a lone table, everything (`ledger-model/tests/ranges.rs`) | pass |
| Style toggle across blocks skips fields; alignment; copy and paste of a table with new ids and own-table formulas | pass |
| Property tests, 2,000 cases each: delete, style, align undo exactly; cut then paste back restores kinds, text and styles | pass |
| Session and clipboard formats: values not formulas, HTML, own-format paste vs plain text (`ledger-app/tests/ranges.rs`) | pass |
| Keys, mouse and system clipboard wiring on the page | not here: S4 (typing and selection) and S7 (keys, clipboard) |

Findings: positions count a field as one character, a table or chart has places 0 (before) and 1 (after). Selecting from inside a table is not possible yet (S6). Charts pasted with their table follow the table's new ids; a chart pasted alone keeps pointing at the old table.

## 2026-12-01 · P8-S2 Page editing foundation

Result: a keystroke on a 190-page report reaches the screen in about 31 ms (worst 45; budget 50), down from about 400. The document is one Typst file per block with a source cache; `Calc::sync` skips unchanged tables; after an edit only the pages around it are laid out (window compile, 3 to 8 ms at any length), shown at once, and the full layout replaces them on another thread. Pages are rasterised on demand, only when their look changed, 12 kept. Clicking text on a page puts a caret there (source map from glyph spans to block and character) and typing, Enter, Backspace, Delete and arrows edit through `Session`. Numbers in `docs/PERF.md`, design in the spec's D5.

| Item | Result |
| --- | --- |
| Source map: every caret place in a paragraph with quotes, backslash, bold underline, field and line break round-trips click to offset; headings; tables and charts give their block (`ledger-layout/tests/page_edit.rs`) | pass |
| Window pages equal the full layout's, plain and with "page x of y"; only the edited block rebuilt; a table edit rebuilds the table and its field sentence | pass |
| Type and Backspace on the page through the window; page view catches up (`tests/preview.rs`); caret keys, Enter split, Backspace join, undo per word (`page_edit.rs`) | pass |
| One edit under 50 ms at 10, 50, 100, 200 pages (`examples/page_edit`) | pass |
| On Windows (GPU upload, feel of typing) | not run; owner |

Findings: text passed as an argument (`text(weight: "bold", "x")`) loses its span; only `[#"x"]` keeps it, so styled runs are written that way (snapshots updated). Typst's page hash includes element locations and spans, so pages are compared by a hash of what they draw. Table cell text from the prelude has no span: S6 needs its own cell mapping. Evicting Typst's cache every layout doubled the full layout. The first keystroke in a cold place is 100 to 300 ms; a click warms it.

## 2026-12-01 · P8-S1 Report generator and speed baseline

Result: `ledger_layout::bench` builds the 200-page report (100 tables, 50,000 cells, 40 charts, 30 pictures) at any size, as a model document and as Typst source with contents list, cross-references, "page x of y" and pictures. `cargo run -p ledger-app --release --example page_baseline` measures it at 10, 50, 100 and 200 pages. Numbers, findings and budgets are in `docs/PERF.md`.

| Item | Result |
| --- | --- |
| Generator at roadmap sizes, plain and structured; both compile (`ledger-layout/tests/bench.rs`) | pass |
| Full compile, one-edit recompile, rasterise, texture conversion at 10/50/100/200 pages | measured |
| Budgets recorded for P15-S1 | done |
| GPU texture upload | not measured here (headless); on Windows by the owner |

Findings: one edit changes one page; the recompile still grows with document size (140 ms at 190 pages, over 50 ms from about 100); source rebuild plus `Calc::sync` cost as much as the compile; "page x of y" triples the edit cost; all pages as pixels is 1.5 GB, so S2 must render on demand. `Compiler` gained `render_with`, `pdf_with`, `timed` and `Assets` (files a source can name).

## 2026-12-01 · P7-S4 Save edge cases

Result: a save that fails now says why and does the sensible thing. Read-only folder: the message says so and Save As opens. Full disk: the message says so, the old file is untouched, nothing is left behind. A file held by OneDrive or another program: three tries (0.25 s and 0.75 s apart), then the work is saved as `name (Ledger copy).ldg` beside it and the message says where; the window stays "unsaved". Network drive that goes away: retried, then a copy in `<profile>/saved-copies`. A second Ledger opening a file that is open shows "File is already open" (Open read-only, Open anyway, Cancel); a lock file `.name.ldg.lock` beside the document holds an operating system lock, so a crash never leaves a false warning.

| Item | Result |
| --- | --- |
| Read-only folder, full disk (at write, backup, replace), held file (retry then copy), vanishing network drive (retry, local copy), unknown error: old file intact, no stray files (`ledger-io/tests/save_failures.rs`, errors injected per step) | pass |
| Same through the app: read-only goes to Save As, full disk message, copy notice, second window dialog with all three buttons (`ledger-app/tests/save_edge.rs`) | pass |
| Real read-only folder (`chmod`) | not run here (tests run as root, skipped); runs for a normal user |
| Real OneDrive, SMB and Windows error codes | not run; owner to check on Windows. The code numbers are mapped in `resilient.rs` (`classify`) |

Findings: Windows reports a held file as "access denied" or "sharing violation"; creating the temp file first tells a closed folder (cannot create) from a busy file (can create, cannot replace). Moved the file operations of `Session` to `session/files.rs` (session.rs is back under 600 lines). Phase 7 is complete.

## 2026-12-01 · P7-S3 File format stability

Result: `docs/FORMAT.md` lists every field and the version it came in. A fixture file for every format version (`ledger-io/tests/fixtures/v1..v3`) is opened in the tests, resaved and read back. A file from a newer minor version opens editable and keeps its unknown fields (top level, inside blocks, columns, cells, merges, manifest) and unknown zip entries on save. A damaged file with a good `.bak` now shows an "Open backup" dialog (was: opened the backup silently). A `cargo fuzz` target exists (`ledger-io/fuzz`, nightly, not run here).

| Item | Result |
| --- | --- |
| v1, v2, v3 fixtures open to the documented content; resave reads back equal (`tests/fixtures.rs`) | pass |
| Newer minor file: edit, save, extras still there and follow moved blocks; plain save over it refused (`tests/newer.rs`) | pass |
| About 4,000 mutated files (zip bytes, and JSON inside a good zip) never panic (`tests/damaged.rs`) | pass |
| Open backup dialog; no dialog when there is no backup (`tests/recovery.rs`, `tests/session.rs`) | pass |
| `cargo fuzz run open` | not run (needs nightly); the target compiles |

Findings: the zip checksums stop most byte flips early, so the damaged-file test also mutates the JSON inside a good zip. Behaviour change: a newer-format file is no longer read-only, see the spec's deviations log. The v1 and v2 fixtures are made by rewriting the sample (A1 formulas, old chart shape), not by an old build of the app.

## 2026-12-01 · P7-S2 Undo robustness

Result: random command sequences cannot break undo. `proptest` applies up to 40 random commands (text, headings, blocks, tables added and removed, rows, columns, moves, merges, formulas, charts, batches, refused commands) to the sample document, then walks undo one step at a time (each step must equal the state before it), then redo the same way. History is now capped by memory (`HISTORY_BYTES`, 64 MB estimated, oldest steps dropped, newest always kept).

| Item | Result |
| --- | --- |
| 10,000 random sequences through `History` (`ledger-model/tests/undo_proptest.rs`, about 30 s) | pass |
| 400 random sequences through `Session` (cell edits, rows, columns, moves, tables, charts, undo, redo): values equal a fresh `Calc::new` after every step, after undo all and after redo all (`ledger-app/tests/undo_values.rs`) | pass |
| Generators reach every command kind (guard tests) | pass |
| History cap keeps size bounded, undo and redo still work, one huge step is kept | pass |

Findings: the Session test uses 400 cases, not 10,000, because each step recalculates in IronCalc (about 35 s). `PROPTEST_CASES` does not override the counts set in the files.

## 2026-12-01 · P7-S1 Autosave and crash recovery

Result: a recovery copy of unsaved work is written on a worker thread after 30 s idle or every 2 minutes, to the user's profile folder (`%LOCALAPPDATA%\Ledger\recovery`, never beside the document), and removed on save, New/Open and clean close. At start, copies left by an instance that is gone are offered with their time: Restore (back into the original file path), Keep both (new unsaved document, file untouched), Discard, Decide later. File > Recent files lists the last 10.

| Item | Result |
| --- | --- |
| Kill the process after a write, restart: recovery found and loads the edit (`tests/recovery.rs`, real child process) | pass |
| Restore, Keep both, Discard through the dialog (UI test) | pass |
| Running instance's file not offered; clean exit leaves nothing | pass |
| Schedule: 30 s idle, 2 min busy, delete when saved (unit tests) | pass |
| Windows (`%LOCALAPPDATA%`, file locks) | not run here; owner to check |

Findings: a live instance is told from a dead one by a locked `.lock` file (`File::try_lock`), so no process ids are checked. The dialog shows UTC and "x minutes ago" because chrono has no local time zone here.

## 2026-11-30 · Fix: Word headers and page numbers, digits wrapping in Word, half-read formulas

Result: .docx export writes the running header, footer and "Page x of y" (Word PAGE/NUMPAGES fields), with no header on the first page when set. Word column widths follow content like the editor, and no column is narrower than its longest number or word (others give up room; the font shrinks only if even that does not fit). A formula IronCalc would read only in part (`=1,21,654*2` read as `=1`) is now `#ERROR!` with the note "only the first part of this formula can be read…", and cells using it show the error from it.

| Item | Result |
| --- | --- |
| Header, footer, page fields, first page different (`tests/docx.rs`; LibreOffice PDF: no header on page 1, "Page 2 of 3" right aligned) | pass |
| Nine-column table of 8-digit amounts: no number split over two lines (LibreOffice; unit tests in `docx_export.rs`) | pass |
| `=1,21,654*2`, `=2*3)` are errors with origin; `=sum(A2:A3` still reads whole (`tests/calc.rs`) | pass |
| Opens in real Word | not verified (no Word here) |

Findings: widths are estimated (0.6 em per digit), not measured, because Word draws a fallback font where Libertinus Serif is not installed. The xlsx export (#28) writes such formulas as their text.

## 2026-11-30 · Fix: Excel removed formulas ("Removed Records: Formula")

Result: the user's file had `=sum(B2:B3` (no closing parenthesis) in Table3 and Table4. IronCalc reads it as `SUM(B2:B3)`, so Ledger showed the right total, but the export wrote `<f>SUM(B2:B3</f>` and Excel threw the formula away and asked to repair the workbook. New `ledger-calc/src/excel.rs`: every exported formula goes through IronCalc's parser and its Excel stringifier (quoted sheet names, upper-case functions, `_xlfn.` prefixes); missing `)` at the end are added, as Excel does when typing; a formula Excel could not read (syntax error, unknown function or name, text IronCalc silently drops such as `=1,21,654*2` read as `=1`) is written as its text.

| Item | Result |
| --- | --- |
| User's .ldg: sheets 3 and 6 had `SUM(B2:B3` before, `SUM(B2:B3)` now | pass |
| User's export passes the ECMA-376 schemas (`scripts/ooxml_validate.py`) | pass |
| Opens in real Excel without the repair prompt | not verified (no Excel here) |

Findings: IronCalc ignores anything after the first complete expression (`=B2)`, `=1 2`, `=1,000`), so Ledger can show a value for a mistyped formula; the editor does not flag it yet.

## 2026-11-30 · Fix: Excel "problem with some content", Word "Untitled" title

Result: .xlsx export writes only formulas Excel can parse. An unfinished formula (`=B2+`, IronCalc `#ERROR!`) or an empty one goes out as its text; function names are upper case; a text result that looks like a number or boolean (`"1e5"`, `"TRUE"`) is not cached with the wrong type; sheet names that read as R1C1 references (`R2C3`, `C5`) are quoted in formulas. .docx export no longer writes the document name as a Title paragraph (the PDF never did).
New `scripts/ooxml_validate.py`: checks an .xlsx against the ECMA-376 transitional schemas (lxml).

| Item | Result |
| --- | --- |
| Sample + stress workbook (all chart kinds, 7 charts on one sheet, error formulas) pass the schemas | pass |
| Unreadable formulas written as text (`tests/xlsx_export.rs`) | pass |
| No title paragraph in .docx (`tests/docx.rs`) | pass |
| Opens in real Excel without the repair prompt | not verified (no Excel here) |

Findings: the user's own file was not available, so the formula fix is the likely cause, not a proven one; schema validation found nothing else. docx-rs output fails the strict WML schema (element order) but Word opens it.

## 2026-11-30 · Fix: editor and window issues from the Windows trial

Result: justified paragraphs justify in the editor too (egui `LayoutJob::justify`; PDF already did). Canvas around the page (editor and preview) is light sky blue (`doc_view::CANVAS`). Dialogs go through `modal.rs`: at least 380 px wide, Kind radios never wrap, and dragging the title moves the dialog (all dialogs, Page setup and Chart included). Cell editor moved to `cell_editor.rs`: Left/Right store and move when the edit started by typing (not for a formula); after F2, Enter, double-click or a click in the text they move the caret and leave only at the text edge; the shared text box starts with the caret at the end. Dragging across cells selects them (column borders are hit-tested above the cells).

| Item | Result |
| --- | --- |
| Left/Right leave a typed cell; F2 keeps them for the caret | pass (`tables.rs`) |
| Drag A2 to B3 selects the range | pass (`tables.rs`) |
| Page setup moves by its title; Insert table radios on one line | pass (`ui.rs`) |
| Justified paragraph and sky canvas | checked by screenshot |

## 2026-11-30 · Fix: table overlap, totals row/column, chart rows left out

Result: three user-reported issues. (9) Typing in a cell moved the editor column's cursor up (`ui.put` in `cell_editor`), so the next block was drawn over the rest of the table; the editor is now a child Ui that allocates nothing. (6) `TableStyle.total_row` / `total_col` (Table > Style dialog, "Totals"): last row / column shaded darker than the header, bold, heavy line before it; in the editor, Typst/PDF, .docx and .xlsx. (7) `ChartSpec.skip_rows` / `skip_cols`: ids inside the range that the chart leaves out; dialog has "Rows to include" / "Series columns to include" ticks. Corners still follow deletes and moves; a deleted skipped id just stops matching.

| Item | Result |
| --- | --- |
| Blocks below a table do not move while a cell is edited | pass (`tables.rs`) |
| Skipped rows/columns left out of chart data, all skipped = empty | pass (`chart.rs`) |
| Totals in Typst source and compile | pass (`compile.rs`); snapshots regenerated (prelude only) |
| Old files without the new fields load | pass (serde defaults) |

Findings: totals shading is not visually checked in Word/Excel (code only). Skipped rows are chosen in the chart dialog; there is no Ctrl+click multi-select in the grid yet.

## 2026-11-30 · Fix: Windows exe closed at once

Result: portable `ledger.exe` died at start with 0xC0000005 (access violation) and no text; with `WGPU_BACKEND=dx12` it opened. Cause: wgpu's default adapter search also starts Vulkan, and the Intel Vulkan driver on the user's machine (Windows 11 26300) crashes. Fix: wgpu on Windows uses DX12 only (`WGPU_BACKEND` still overrides); OpenGL (eframe `glow`) is the fallback.
New `crash.rs` / `crash_win.rs`: `ledger-start.log` (steps of each start), `ledger-crash.log` (panics with backtrace, native crashes with code and DLL), message box; a native crash while wgpu opens the window restarts the app with OpenGL and remembers it in `ledger-renderer.txt`; a crash seen in the previous start log does the same. Release Windows build has no console (`windows_subsystem`). 8 MB main stack on Windows (`build.rs`), 16 MB preview thread.

| Item | Result |
| --- | --- |
| wgpu and glow open, paint, close (`--smoke-test`, Linux xvfb) | pass |
| Previous crash in log -> glow, remembered | pass (Linux) |
| Windows build + smoke test | new CI job `windows-smoke` |
| On the user's Windows machine | not yet run |

## 2026-11-30 · P6-S3 Export to .docx

Result: File > Export Word writes the document as .docx (`ledger-app/src/docx_export.rs`, `docx-rs`; no egui).
Paragraphs and headings keep bold/italic/underline, alignment and live fields; tables are native Word tables with shown values (`show::shown`), column widths from weights (fit-to-content columns get the average weight), merged headers (grid span), borders and shading presets, unit caption, error cells in red; charts are PNG pictures (SVG through resvg, 200 dpi, width from `width_pct`); two-column rows are a borderless two-cell table; page breaks kept.

| Item | Result |
| --- | --- |
| Native tables, shown values | pass (`tests/docx.rs`) |
| Headings use Word styles | pass |
| Chart as PNG in `word/media` | pass |
| Opens and renders in LibreOffice | pass (screenshot `p6-s3-docx-export.png`) |
| Unwritable path gives one-line error | pass |

Findings: not opened in real Word (LibreOffice only). Header/footer text and page numbers are not exported yet; formulas are not (Word has none). Column widths are fixed from weights, so a narrow numeric column can wrap digits (seen in the sample's annex table). Phase 6 is done.

## 2026-11-30 · P6-S2 Export to .xlsx

Result: File > Export Excel writes one sheet per table (`ledger-io/src/xlsx_export.rs`, `rust_xlsxwriter`).
Formulas are A1 text via `formula::to_a1` with calculated results cached; number format codes pass through; header bold/shading, borders, alignment, merged headers and frozen header rows carry over; column/cell formats and dates kept. Charts become native Excel charts on their table's sheet (column, bar, line, pie, combo with second axis, stacked, dashed, labels, titles, legend).

| Item | Result |
| --- | --- |
| Sheet per table, names kept | pass (`tests/xlsx_export.rs`) |
| Formulas in A1, no id references | pass |
| Native chart per spec | pass |
| App export round trip | pass (`tests/import.rs`) |

Findings: not opened in real Excel (no Excel here); only re-read with calamine. Limits: limit lines and lakh/crore codes are not mapped; table names invalid as sheet names (over 31 chars, `[]:*?/\`) fail with a message. Column widths use autofit, not weights.

## 2026-11-30 · P6-S1 Paste from Excel and import .xlsx

**Result: Ctrl+V of Excel text into a selected cell fills the grid from there, numbers and dates stay numbers and dates, and the table grows to fit (one undo step). File > Import Excel sheets reads an .xlsx/.xls/.ods with `calamine` and adds each sheet as a computational table, named from the sheet (made unique).**

| Item | Result |
| --- | --- |
| Paste TSV (quotes, CRLF, `1,234.50`, `=` formulas, ISO dates) | Pass: `parse_tsv`, `Session::paste_tsv`; presentation tables keep text |
| Paste larger than 500 x 30 | Cut off with a notice |
| Import xlsx, two sheets, name clash | Pass: `Loans` -> `Loans_2`; one undo removes both |
| Corrupt file | Error notice, document unchanged |
| `cargo test`, clippy | Pass (`ledger-app/tests/import.rs`, 6 tests) |

Findings: all sheets are imported (no chooser dialog yet); values only, so formulas arrive as their last calculated value; the first row becomes the header when it has text and no numbers. Excel date serials come in as dates only when the cell has a date format. The Ctrl+V path is not covered by a UI test (kittest has no clipboard); it is a thin call into `paste_tsv`.

## 2026-11-30 · P5-S3 Live binding (end of Phase 5)

**Result: a chart's range follows row and column deletes and moves exactly like a formula range, in the same undo step. A deleted corner row or column moves the corner inward; the chart only shows "range no longer exists" when every line of its range is gone. Inserts inside the range already joined it (P5-S1). MVP complete.**

| Item | Result |
| --- | --- |
| Corner row or column deleted | Pass: corner moves to the nearest kept line; one undo restores |
| Rows moved inside the range | Pass: range keeps its block (same rule as formulas) |
| Edit a cell, chart and PDF source change | Pass: no other step |
| `cargo test`, clippy | Pass (`ledger-app/tests/chart_follow.rs`, 4 tests) |

Finding: the change is in `restructure.rs` (`rewrite` also emits `SetChart` for charts on the table), so `delete_*` and `move_*` needed no edits.

## 2026-11-30 · P5-S2 Chart editor and two-column row

**Result: charts are drawn in the editor (SVG rasterised with `resvg`, Libertinus loaded), a Chart menu inserts a chart from the selected cells and edits it in a dialog with a live preview, and two charts can sit side by side in a new two-column row block (Typst `grid`). Chart width is a percentage of the text width.**

| Item | Result |
| --- | --- |
| Insert chart from selected range | Pass: Chart > Chart from selected cells (one cell = whole table); one undo step |
| Series and category picker, size | Pass: table, first and last row, categories column, last series column, width % |
| Preview in the editor | Pass: `chart_view` texture cache keyed by SVG; dialog shows the same picture |
| Two-column row | Pass for charts: join with the chart below, split back; vector in the PDF |
| `cargo test`, clippy | Pass (`ledger-app/tests/charts.rs`, 8 tests) |

Findings: undo does not rewind the id counter, so tests compare blocks, charts and tables, not the whole document. `BlockKind::Columns { left, right }` holds charts only; text beside a chart (signature block) and sans-serif font are still open. The `ledger-chart` prelude call gained `pct:`; snapshots changed only in the prelude.

## 2026-11-30 · P5-S1 Chart spec and SVG

**Result: new crate `ledger-chart` reads a `ChartSpec` against its table and draws SVG: column, bar, line, pie and line-plus-column combo, with stacked bars, a second value axis, dashed lines and a limit line. `ChartSpec` now holds a range by corner ids (`ChartRange`), a kind enum, axis titles, legend and data labels; `Command::SetChart` makes chart edits undoable. Charts print as vector SVG through `#ledger-chart(svg, alt)`. File format 3 (format 2 charts still load). 11 tests in `ledger-chart/tests/chart.rs`, 2 unit tests, 1 in `ledger-layout/tests/compile.rs`.**

| Item | Result |
| --- | --- |
| Column, bar, line, pie, combo | Pass: all five parse as SVG and compile in Typst; legend bottom, right or none |
| Series from a table range | Pass: first column = categories, other columns = series named by the last header row; rows inserted inside the range join; a deleted corner shows a message |
| Title, axis titles, legend | Pass; text is XML-escaped |
| Data labels in the cell number format | Pass: labels are what the cell shows (`1,23,45,678.90`, Sylhet's own `0.000`) |
| Limit line, second axis (spec "Reference report layout") | Pass; stacked column/bar and dashed lines too |

Findings: blank cells are gaps (broken line, no bar, no slice). Text widths are estimated (half an em per character). The editor still shows the placeholder box until P5-S2 (`resvg`). Chart text uses Libertinus Serif; the bundled sans-serif is still open.

## 2026-11-30 · P4-S3 Print features (last session of Phase 4)

**Result: File > Export PDF… compiles the document in-process and writes the PDF (temp file, then rename). Page setup gains header text, footer text, "Page x of y" and "No header on first page" (`PageSetup.running`, undoable, saved in `document.json`, old files load). `PageSetup` is no longer `Copy`. `ledger-app/src/export.rs`, 3 tests in `ledger-app/tests/export.rs`.**

| Item | Result |
| --- | --- |
| Header, footer, page number and total | Pass: footer text left, "Page x of y" right, header left; none of it is emitted when empty, so old snapshots are unchanged |
| First page different | Partly: first page has no header; the footer stays (no separate first-page footer) |
| Keep heading with next block | Typst headings are sticky by default; no setting added |
| Start block on new page | Not done as a block flag: the existing page break block does it |
| 6 tables, 10+ pages export to PDF | Pass (6 tables of 90 rows give 10+ A4 pages, valid `%PDF`); header rows repeat via the prelude (P4-S1), not re-checked in the PDF text |

Findings: export compiles on the UI thread (about a second for the sample). Screenshot: `docurevised/p4-s3-export-page1.png` (page 1 of the sample, rendered by Typst).

## 2026-11-30 · P4-S2 Preview pane

**Result: View > Page preview opens a right-hand pane with the document as Typst lays it out. `ledger_layout::Compiler` compiles in-process (embedded fonts) to RGBA pages plus each block's start position (`<b{id}>` labels) and to PDF bytes. `ledger-app/src/preview.rs` runs a worker thread, waits for 300 ms of quiet, compiles only the newest source, shows page textures with zoom, and a click on a page puts the caret in (or selects) the block under it and scrolls the editor there. 2 tests in `ledger-layout/tests/compile.rs`, 2 in `ledger-app/tests/preview.rs`, 1 unit test.**

| Item | Result |
| --- | --- |
| Worker thread compile, debounce | Pass: first compile at once, later ones after 300 ms of unchanged source; stale pages stay until the new ones arrive |
| Page images and zoom (30% to 300%) | Pass; rendered at 2 px/pt, zoom scales the texture |
| Click page element jumps to block | Pass (block granularity: the last block starting above the click) |
| Compile errors | Pass: last good pages stay, message shown in the pane |
| Thumbnails, render only visible pages | Not done: all pages are rendered and uploaded |

Findings: the source is rebuilt and hashed every frame while the pane is open (cheap for the sample; revisit with a revision counter if large documents lag). Page break blocks carry no label, so a click below one goes to the block before it. The pane does not follow the editor scroll yet. No screenshot (not the last session of the phase).

## 2026-11-30 · P4-S1 Typst writer

**Result: new crate `ledger-layout`: `typst_source(&doc, &calc)` writes every block as Typst (page setup, headings and paragraphs with bold, italic, underline and live fields, tables, chart placeholders, page breaks) on top of a prelude with a `ledger-table` helper. What a cell or field shows moved from the app into `ledger_calc::show`, used by both the grid and the writer. 5 snapshot tests in `ledger-layout/tests/source.rs`.**

| Item | Result |
| --- | --- |
| Every block type to Typst, values formatted as on screen | Pass: sample and a hand-built document cover all blocks, merges, borders, shading, unit caption, errors, missing cells (`#REF!`) |
| Escaping | Pass: user text goes in as string literals; `* # $ _ < @ \ "` and `//` stay text |
| Snapshots compile with real Typst 0.15.1 | Pass via `typst-spike <file.typ>`: sample 2 pages in 14 ms; a 120-row table repeats its header with the heavy line |

Findings: column widths in the PDF use the same rule as the editor (`col_width::column_widths`, re-written in the prelude) with Typst measuring text; the page break block is a hard break. Each block is labelled `<b{id}>` for P4-S2 click-to-block. The two-column row block and the bundled sans-serif are not in this session (deviations log).

## 2026-11-30 · P3-S4 Inline fields

**Result: Insert > "Field from selected cell" puts a live value into the paragraph where the caret last was. A field shows the cell's value under its format and follows recalculation; a missing cell shows `#REF!`. New `ledger-app/src/field.rs` (`field_text`, `Session::insert_field`, one undo step), 4 tests in `tests/fields.rs`. Phase 3 is complete.**

| Item | Result |
| --- | --- |
| Rate cell change updates dependent tables and a sentence, 5,000 cells, 100 ms target | Pass: 39 ms (3 tables of 1,650 formulas, set cell + field text, release not needed) |
| Field shows format (lakh grouping, decimals), follows edit and undo | Pass |
| Presentation tables cannot be a field source | Pass |
| SUMPRODUCT on function checklist | Covered by IronCalc; not re-tested here |

Findings: while the caret is inside a paragraph its fields show as `#` (one character) so cursor positions match the edited text; they show values again when the caret leaves. Clicking into a paragraph with fields may place the caret a few characters off on the first click. Fields use the cell's number format only (no per-field format). Spec deviation logged.

## 2026-11-30 · P3-S3 Structural edits

**Result: `Command::MoveRow` / `MoveColumn` and Table menu items Move rows up/down, Move columns left/right (selection follows). New `ledger-model/src/restructure.rs` rewrites range corners on delete and move, in the same undo step. 6 tests in `ledger-app/tests/structure.rs` (5 session, 1 kittest).**

| Item | Result |
| --- | --- |
| Finish-line test 3: insert above or inside a referenced range | Pass. Same-table and cross-table references keep their data; `SUM(B2:B5)` → `SUM(B3:B7)`, a value typed in the new row counts |
| Delete | Pass. Corner row deleted → range shrinks (`SUM(B2:B4)`); lost single cell or whole range → `#REF!` |
| Move rows and columns | Pass. Reorder inside a range keeps it; a row moved out past the end leaves it; a whole range moved follows |
| Rename updates shown references; undo of each step | Pass |

**Findings**: id corners alone would let a moved corner drag a range over the total row (a cycle), hence the rewrite on move. Ranges whose corners swap sides now show and calculate top-left to bottom-right (`formula::range_at`).

## 2026-11-30 · P3-S2 Formula editing

**Result: formula bar (cell name + text, edit there or in the cell); clicking a cell or Shift+clicking a range, in this or another table, inserts its reference while a formula expects one; errors drawn red with a hover naming the origin cell and reason; View > Show formulas. 5 tests in `ledger-app/tests/formulas.rs` (2 session, 3 kittest), 2 unit tests in `formula_edit.rs`.**

| Item | Result |
| --- | --- |
| Formula bar, `=` entry | Pass. Bar shows the cursor cell's text (`=SUM(B2:B5)`) and `Rates!B6`; Enter stores and moves down, Tab right, Escape cancels |
| Click a cell or range, also in another table | Pass. `=SUM(` + click Deposits B2 → `=SUM(Deposits!B2`; next click replaces, Shift+click → `B2:B3`; works into tables drawn before and after the edited one |
| Errors `#DIV/0!`, `#REF!`, `#CYCLE!`, `#NAME?` with origin and reason | Pass. e.g. `#DIV/0! from Rates!F6: …`; red ink in the grid |
| Show formulas toggle | Pass. Formula cells show A1 text, left-aligned; numbers keep their format |

**Findings**: egui gives up a text box's focus on any click elsewhere, so pointing keeps it when the click lands on a table grid (rects noted per frame). Toolbar moved out of `app.rs` into `toolbar.rs` (app.rs 646 → 578 lines).

## 2026-11-30 · P3-S1 Engine adapter

**Result: new crate `ledger-calc` (IronCalc 0.9.1, one sheet per computational table); formulas stored by id and shown as A1 text; grid shows values under the cell's format. Tests: 5 in `ledger-calc/tests/calc.rs`, 6 in `ledger-model/tests/formula.rs`, 2 in `ledger-app/tests/values.rs`, 1 migration test, 1 golden.**

| Item | Result |
| --- | --- |
| Totals in the sample's Rates and Maturity tables calculate | Pass (and Deposits). Rates total shows `10,97,141.55` |
| Blank vs zero in COUNT and AVERAGE | Pass: COUNT 2, AVERAGE 15 over 10, blank, 20; a typed 0 counts |
| P0-S2 rounding cases | Pass, through cell formats: 0.1+0.2, 2.675 → 2.68, 1.005 → 1.01, -2.5 → -3, `-0` → 0, rounded value used downstream |
| Formulas by id, A1 converted on load | Pass. File format 2 (minimum reader 2); format 1 files convert on open |
| Table add, rename, delete, kind change; row insert/delete; undo | Pass. Rename needs no engine work (sheets named by id); deleted row gives `#REF!`, undo restores |

**Findings**: 5,000 cells (2,500 formulas): one edit recalculates in 14 ms, a layout change reloads in 63 ms (release). A fixed-decimal formula is sent as `IF(ISNUMBER(x),ROUND(x,p),x)` so text results survive. IronCalc keeps error origin and message (`#CYCLE!` mapped from `#CIRC!`).

## 2026-11-30 · P2-S3 Width and style (Phase 2 done)

**Result: every table fills the text width on its own, fitted to content by default; borders drag to resize; table style dialog; unit caption; merged header cells. 6 new tests in `ledger-app/tests/style.rs` (3 session, 3 kittest), 5 unit tests in `col_width.rs`.**

| Item | Result |
| --- | --- |
| Finish-line test 1: a 6- and a 9-column table on one page fill the width, no manual work | Pass (kittest on the sample: every table's cells span exactly the text width) |
| Fit to content default; font shrinks to 7 pt when content cannot fit | Pass. Widest cell per column (header included) as weights; merged cells left out |
| Drag a border to resize, total stays at text width; one undo step | Pass. A drag stores every column as thousandths of the width; Table > Fit column widths to content resets |
| Per-table font size, borders (grid, rows, outline, none), shading (header, banded, none) | Pass. Table > Table style… ; borders a preset leaves out show as faint non-printing guides |
| Numbers right-aligned by default; column alignment | Pass. Auto: numbers right (also number-like text in presentation tables), text left, header rows centred |
| Unit caption above the right edge; merged header cells | Pass. Merges only in header rows; covered cells keep their content hidden; delete/undo of a column clips and restores a merge |

**Findings**: cell accessible names ("Cell B1") repeat across tables, so UI tests pick by order. `app.rs` shrank (Table menu items moved to `table_style.rs`).

## 2026-11-30 · P2-S2 Number formats

**Result: cells display under a column format with per-cell override; format picker in Table > Number format…. New crate `ledger-numfmt`; golden table of 233 value/format pairs passes; 4 session + 1 kittest tests in `ledger-app/tests/formats.rs`.**

| Item | Result |
| --- | --- |
| General, fixed decimals, thousands, lakh/crore (12,34,56,789), percent, brackets, date | Pass. Excel-style codes, up to 4 sections; `#,##,##0` groups lakh/crore |
| Zero shown as "-" | Pass via the section code `...;"-"` (presets "Zero as dash", "Brackets and dash") |
| Per-column default, per-cell override | Pass. Dialog scope: selected columns or selected cells; one undo step |
| Blank distinct from zero | Pass. Blank shows empty under every format; clearing a cell keeps its own format |
| Golden table matches Excel | Expected texts written from Excel's documented rules (rounding half away from zero on the 15-digit value); not generated by Excel, so check any doubtful row against real Excel |

**Findings**: no scientific (`0.00E+00`), time, fraction or `[>100]` condition codes yet; a bad code is refused in the dialog and shows as General if it is ever stored. Dates display with the format only when it is a date code, else `dd-mmm-yyyy`. Number cells under a date code are read as Excel serials (1900-03-01 onward).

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
