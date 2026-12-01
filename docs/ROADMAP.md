# Ledger roadmap: from MVP to a real document processor

As of 2026-11-30. Phases 0 to 6 are done (see `DEVLOG.md`). This file replaces the open-ended "Phase 7: Polish" in `docs/SPEC.md` with numbered phases and sessions. Start a session the usual way ("Do P7-S1"): read `CLAUDE.md`, then this file's section for the phase; write `docs/briefs/P<n>.md` at the start of each phase from the session list here. Phases are numbered by topic; the order to do them in is the "Order of priority" table.

## Target and principles

**Who it is for.** People who write recurring finance and banking reports (monthly board memos, treasury and liquidity reports, ALM annexes) where numbers, tables and charts must stay correct and update together. Each month starts from last month's report. Readers mostly receive a **PDF**; Word files are rarely edited by others.

**What "real document processor" means here.** The owner writes the whole report in Ledger, editing directly on the pages, starts next month from this month's file, refreshes the numbers from the month's workbooks, and sends a PDF that looks right, prints right and keeps its tables readable when its text is copied out. Word, Excel and LaTeX exports exist for the cases that need them. The app uses a Word-style ribbon. Out of scope: real-time collaboration, mail merge, macros and scripting, pivot tables, free drawing.

**Principles that order the work.**

1. Trust before features: never lose work, never show a wrong number, never break a file.
2. One source for every number: screen, PDF, .docx, .xlsx and .tex all format from the same value.
3. One layout engine: Typst decides pages for both screen and paper, so the page you edit is the page that prints (D5).
4. **LaTeX-compatible model (D6).** Every formatting feature must have a clean LaTeX equivalent before it enters the model (rules below). Typst stays the layout engine; LaTeX is an export.
5. PDF is the main deliverable: its fidelity, text extraction and accessibility come before Word fidelity.
6. Each feature lands in the model, the Typst output, the exports and the tests in the same session, so exports never lag behind.

## Decisions taken with the owner (2026-11-30)

- **D5 Editing on the page.** The owner edits directly on the rendered pages, as in Word. The block column goes. The speed measurements in P8-S1 and P8-S2 are a risk check, not a decision gate: if typing is too slow they choose the fix (see Risks), they do not reopen the choice.
- **D6 LaTeX export, LaTeX-compatible formatting.** A `.tex` export that compiles with XeLaTeX (LuaLaTeX also works) and gives the same document. Model constraints are below.
- **D7 PDF text keeps table layout.** Text extracted from an exported PDF keeps each table row on one line with columns aligned. `pdftotext -layout` works from glyph positions only (it ignores PDF tags), so this is met three ways: a table layout that extracts cleanly, the PDF's table tags for readers that use them, and the table data attached inside the PDF (Phase 10).
- **D8 HTML templates import directly.** A template designed in HTML and CSS imports into Ledger looking as it does in a browser, within the D6 rules. Ledger reads the CSS itself (a real cascade), unlike Word, which drops most CSS on import; that is why such templates look poor in Word.
- **D9 Markdown out.** File > Export Markdown writes a readable `.md`. As an option, the PDF also carries the document as Markdown, so a plain-text view of the PDF reads as a Markdown document (Phase 10).
- **Priorities from the owner's answers.** Colleagues rarely edit Word files (Word export fidelity is low priority, PDF is high). Each month starts from last month's file (roll-forward, data refresh and the one-time Word import matter). Workbooks vary widely, so formula work covers the whole common Excel library, checked by a coverage suite.

### LaTeX compatibility rules (D6)

A feature enters the model only if it maps to standard LaTeX packages without hand-tuned output.

| Area | Allowed | Not allowed (or export as a picture) | LaTeX mapping |
| --- | --- | --- | --- |
| Text | Named paragraph and character styles; direct formatting from the ribbon: font family (from the document's font list), size, colour, highlight, bold, italic, underline, strikethrough, superscript, subscript; alignment, line spacing, indents; soft break; non-breaking space; hyperlinks; any Unicode symbol | Character spacing, text effects (shadow, glow, outline), fonts outside the document's font list | Style = a macro or environment in the preamble; `\textbf`, `\emph`, `\underline`, `\sout`, `\textsuperscript`, `\fontsize`, `\textcolor`, `\hl` (`soul`), `setspace`, `hyperref` |
| Fonts | Libertinus Serif, and one sans font that is open and in TeX Live (Source Sans 3 or Fira Sans; nothing is bundled yet, charts fall back today) | Arbitrary system fonts in templates | `fontspec`, `\setmainfont{Libertinus Serif}` |
| Structure | Headings 1 to 3 (4 max), lists to 4 levels, footnotes, captions, cross-references, TOC, lists of tables and figures | Text boxes, absolutely positioned objects, text wrapping around images | `\section`, `enumitem`, `\footnote`, `\caption`, `\label`/`\ref`/`\pageref`, `\tableofcontents` |
| Shapes | Simple shapes as block objects: rectangle, rounded box, line, arrow, callout, with fill, outline and text | Floating shapes over text, freeform drawing | TikZ, or a one-page PDF compiled by Typst |
| Pages | Sections with own orientation, margins, header, footer, page number style and restart; a text watermark | Different paper size mid-document | `geometry` + `\newgeometry`, `pdflscape`, `fancyhdr`, `draftwatermark` |
| Tables | Column widths as weights or fit to content, header rows repeated, merged cells in header rows, cell fill in any colour, borders per cell edge (style, width, colour) and presets, totals row/column, alignment, unit caption, notes under the table | Diagonal borders, rotated text, merged cells in the body, nested tables | `longtblr` from `tabularray` (per-cell borders and fill without hacks) with `p{..}` columns at the widths Typst measured (fit to content) or `X` columns at weight ratios, `\multicolumn`, `booktabs`-style rules |
| Numbers | Shown values as literal text (format and display unit already applied) | | Escaped text; right alignment per column |
| Fields | Live values exported as their current text | | Literal text, optionally a `\newcommand` per field |
| Charts and images | Block images, two side by side, width as % of text width | Floating anchored objects | `\includegraphics` of a one-page PDF that Typst compiles from the chart (same fonts, no new dependency); `minipage` for two columns |

## Where the MVP stands

| Area | Today |
| --- | --- |
| Editing | Block editor in a page-width column, live page preview beside it. Each paragraph is its own text box: no selection across paragraphs, no soft line break, a live field shows as `#` while editing |
| Text | Paragraphs, headings 1 to 3, bold/italic/underline, alignment, page breaks, inline live fields. No styles, lists, images, footnotes, TOC, captions, cross-references |
| Pages | A4/Letter, margins, landscape for the whole document, one header and footer text, page numbers, first page different. No sections |
| Tables | Presentation and computational tables, formulas, cross-table references by stable id, merged header cells, totals, borders and shading presets, unit caption, fit-to-content widths, lakh/crore and dash for zero |
| Calculation | IronCalc 0.9.1 (about 490 functions, including XLOOKUP, LET, LAMBDA, FILTER/SORT/UNIQUE with spills, XIRR, bond functions; AGGREGATE missing), D3 rounding, errors with origin. Ledger has not verified which work through its adapter. No Trace Calculation, fill down, sort, named ranges, conditional formatting |
| Charts | Column, bar, line, pie, combo, stacked, second axis, limit line, bound to table ranges, two side by side |
| Files | Versioned `.ldg` zip, atomic save with `.bak`, migrations, read-only for newer files. No autosave, crash recovery or recent files |
| Interop | Paste TSV, import .xlsx values only (one-time); export PDF, .docx, .xlsx. The PDF is already tagged (typst-pdf 0.15.1 default `tagged: true`, Table/TH from table headers). Nothing verified in real Word or Excel |
| Speed | 6-page sample: about 150 ms full compile, about 20 ms after a one-cell edit (P0-S1 spike, DEVLOG) |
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
| Header and footer with fields (title, as-at date, page x of y) and a logo | text only | Must | P9 |
| Start next month from this month (roll-forward), templates | none | Must | P9 |
| Find and replace | none | Must | P9 |
| DRAFT / Confidential watermark | none | Should | P9 |
| Captions with numbering, cross-references, footnotes, table of contents | none | Should | P9 |
| Spell check | none | Should | P16 |
| Open .docx (one-time move of the current Word report) | none | Must | P12 |
| Import an HTML/CSS template with browser-like fidelity | none | Should | P12 |
| Ribbon with tabs, contextual Table and Chart tabs, command search box | menus and a toolbar | Must | P8 |
| Font family, size, colour, highlight, strikethrough, super/subscript, format painter, line spacing | bold/italic/underline only | Must | P9 |
| Hyperlinks, symbols, simple shapes | none | Should | P9 |
| Comments | none | Should | P18 |
| Track Changes (record, show, accept/reject) | none | Should | P18 |
| Real-time collaboration | none | out of scope | |

### Against Excel, and finance report tools

| Feature | Ledger today | Priority | Phase |
| --- | --- | --- | --- |
| Whole common function library verified, with a coverage suite | engine has it, not verified | Must | P11 |
| Plain-language errors, circular reference shown as a path | code with origin | Must | P11 |
| Trace precedents and dependents | none | Must | P11 |
| Fill down/right, relative copy of formulas | none | Must | P11 |
| Refresh numbers from this month's workbook into existing tables (saved mapping) | one-time import only | Must | P12 |
| Check cells (must be zero), footing checks, export warns on errors, blank inputs or failed checks | none | Must | P9 |
| Display unit for a table or the document (absolute, thousand, million, lakh, crore), stored values stay absolute | per-format only | Should | P9 |
| Changes since last month (values and text) | none | Should | P9 |
| Sort, named ranges, whole-column references, conditional formatting | none | Should | P11 |
| Number-format buttons (currency, %, comma, more/fewer decimals), per-cell borders and fill | dialogs and presets | Must | P9 |
| Sheet view for a big table: freeze panes, filter, sort | none | Should | P11 |
| Data view: tables kept off the page (not printed) but used by formulas, fields and charts, in Excel-like sheet tabs, each linkable to an Excel or CSV file with Refresh | every table is on the page | Must | P11, P12 |
| Dynamic arrays inside Ledger tables (spill, `A1#`), OFFSET/INDIRECT with stable ids | engine has spills, Ledger tables do not | Should | P11 |
| Import .xlsx with formulas and formats | values only | Must | P12 |
| Pivot tables, macros | none | Later | |

### Outputs

| Output | Today | Need | Phase |
| --- | --- | --- | --- |
| PDF | looks right, tagged by default | Tables survive `pdftotext -layout`; table data attached; title, language, alt text; PDF/A and PDF/UA options; optional Markdown text layer and attached `.md`. Encryption: not in typst-pdf (see Risks) | P10 |
| LaTeX | none | `.tex` + chart PDFs that compile with XeLaTeX to the same document | P13 |
| Markdown | none | `.md` with GitHub-style tables and chart images; optional Markdown text inside the PDF | P13, P10 |
| Excel | native charts, formulas, schema-valid | opens in Excel without repair; recalculated values equal Ledger's | P14 |
| Word | readable, charts as pictures | styles, lists, sections, header/footer; enough for occasional editing | P14 |

### Quality

| Need | Today | Phase |
| --- | --- | --- |
| Undo never corrupts the document | per-command tests only | P7 |
| Files from every earlier version open forever | migrations, no fixture corpus or format spec | P7 |
| 200-page report stays responsive | 6 pages measured | P8-S1, P15 |
| Keyboard-only use, screen reader | accessible names exist for tests | P8 (page editor nodes), P16 |
| macOS and Linux first-class | builds exist, untested by a user | P16 |
| Installer, signed builds, update notice | manual portable builds | P17 |

## Phases and sessions

Model per session: **Sonnet** unless marked **Opus**. Every Opus session needs the owner's yes first (standing rule); the reason is given with it. 65 sessions in total, 6 of them Opus. A clickable UI prototype of the finished app is being made in a separate thread to show where these sessions lead.

### Phase 7: Never lose work (4 sessions)

- **P7-S1 Autosave and crash recovery.** Recovery file written on a worker thread after 30 s idle or every 2 minutes, deleted on clean save or close; on start, a found recovery file is offered with its time (Restore / Discard / Keep both). Recovery files hold confidential figures, so they live in the user's own profile folder (`%LOCALAPPDATA%\Ledger\recovery`), never beside a file on a shared drive. Recent files list. Acceptance: kill the process after an edit, restart, restore shows the edit.
- **P7-S2 Undo robustness.** `proptest` applies random command sequences (text, rows, columns, merges, formulas, charts, moves), undoes all and checks the document equals the original, redoes all and checks the end state; the same through `Session` so values match a fresh `Calc::new`. History capped by memory. Acceptance: 10,000 random sequences pass.
- **P7-S3 File format stability.** `docs/FORMAT.md` (every field, since which version). Fixture corpus `crates/ledger-io/tests/fixtures/v<N>/` opened in CI forever. Unknown fields from a newer minor version kept on save. `cargo fuzz` target for `open`: a damaged file never panics. "Open backup" when the file is damaged and a `.bak` exists.
- **P7-S4 Save edge cases.** Read-only folder, full disk, network drive, OneDrive holding the file (retry, then save a copy and say so); a second Ledger warns before opening the same file. Tests per failure path with simulated errors.

### Phase 8: Editing on the page and the ribbon (10 sessions)

Everything later builds its UI once, on the page. Phase 11 (calculation) can run in parallel threads because it touches other crates. P10-S1 (table layout for text extraction) runs before P8-S6, so the on-page table overlay is built on the final table layout.

- **P8-S1 Report generator and speed baseline.** Generator for a 200-page report (100 tables, 50,000 cells, 40 charts, 30 images), written directly as Typst source too, so a TOC, cross-references and "page x of y" can be measured before Ledger has them (they make Typst lay out the document several times). Measure full compile, one-edit recompile, page rasterising (`typst-render`) and texture upload at 10, 50, 100 and 200 pages. Budgets recorded; P15-S1 turns them into a CI check.
- **P8-S2 Page editing foundation. Opus.** Why Opus: it fixes the editor architecture for the rest of the project, needs Typst's frame and span internals, and the measurements must be judged. Source map from spans in the *generated* Typst source back to model positions (escaping in `text.rs` and fields shift offsets; `typst-ide`'s click-to-source is the starting point); map a click to block and offset for every block type; draw a caret; type, recompile, re-rasterise only pages whose frame hash changed. If one edit is over 50 ms on P8-S1's documents, choose the fix (recompile from the changed page, or show the edited paragraph from a quick single-paragraph compile until the full one lands). Result in DEVLOG and the spec's D5 section.
- **P8-S3 Document-wide positions and selection.** `DocPos { block, offset }` and `DocRange` in `ledger-model`; commands on ranges across blocks (delete, style, cut); copy and paste inside Ledger (own clipboard format), plain text and HTML out.
- **P8-S4 Typing on the page. Opus.** Why Opus: caret and selection over paginated output, recompiling on a worker without dropped keystrokes, and keeping screen, model and undo in step are new and easy to get subtly wrong. Typing, deleting and selecting within a page and across page boundaries; undo coalescing for typing (one step per word, as today); AccessKit nodes for the page's text so `egui_kittest` and screen readers can find it.
- **P8-S5 Styling, fields and IME on the page.** Bold/italic/underline and alignment on a selection; live fields as real inline objects (removes the `#` workaround, deviation P3-S4); IME input with the caret rectangle reported to the OS (Windows first).
- **P8-S6 Tables on the page. Opus.** Why Opus: hit-testing Typst table cells with merged header cells, repeated headers on later pages (which copy was clicked) and the cell editor overlay is the most intricate mapping in the editor. Cell selection and the cell editor positioned over Typst's cells (reuse `grid.rs` keys and `cell_editor.rs`); column border drag; formula pointing by clicking cells on the page.
- **P8-S7 Word-level keys and clipboard.** Ctrl+arrows, Home/End, Ctrl+Home/End, Shift and Ctrl+Shift selection, double and triple click, drag selection across pages, drag and drop; context menu.
- **P8-S8 Objects on the page; retire the block column.** Select, resize and move charts; insert at the caret; page and section breaks shown as marks; zoom (fit width, 100%, two pages). The block column becomes an Outline side panel (headings, drag to reorder); UI tests move to the page view.
- **P8-S9 Ribbon shell and command registry.** Every command (menu item, shortcut, button) registered once with its name, icon, shortcut, enabled-state check and accessible name, in a new `commands.rs`; menus, shortcuts and the ribbon all read the registry. Ribbon with File (backstage: new, open, recent, save, export, print), Home, Insert, Layout, References, Review, View tabs, groups that collapse to icons on narrow windows, Quick Access Toolbar (save, undo, redo), ribbon can be minimised. Existing commands move into it; later sessions add their buttons to the registry only. Design follows the UI prototype.
- **P8-S10 Contextual tabs and command search.** Table Design and Table Layout tabs appear when the caret is in a table, Chart Design and Format when a chart is selected; a "Search commands" box (fuzzy search over the registry, Enter runs the command); KeyTips (Alt shows letters for tabs and buttons), so every ribbon command works from the keyboard.

### Phase 9: Document structure and the monthly cycle (12 sessions)

Each feature lands in the model, Typst output, page editor and the .docx export together, and follows the D6 rules (the LaTeX side is written in P13 from the same mapping table).

- **P9-S1 Named styles and fonts.** Paragraph styles (Normal, Heading 1-3, Title, Subtitle, Caption, Note, Quote) and character styles (Strong, Emphasis); font, size, colour, spacing, indent, keep with next; Format > Styles; modify a style and every use updates. Soft line break (Shift+Enter), non-breaking space. Bundle the sans font (D6) for charts and styles.
- **P9-S2 Lists.** Bulleted and numbered, up to 4 levels, Tab/Shift+Tab, restart and continue, formats 1. a) i.
- **P9-S3 Images.** PNG, JPEG, SVG stored in the `.ldg` zip (`media/`, deduplicated); width as % of text width; alignment; in a two-column row (which now takes any block); paste from the clipboard.
- **P9-S4 Captions and cross-references.** Numbered captions on tables, charts and images; table notes under a table ("Source: ..."); cross-reference fields to headings and captions (number or page). Typst `figure`, `ref`.
- **P9-S5 Footnotes, table of contents and lists of tables and charts.** Footnotes; TOC block and lists of tables and charts, click to go there. Typst `footnote`, `outline`. Re-run the P8-S1 speed check with these in a real document.
- **P9-S6 Sections and page layout.** Section break: orientation, margins, header, footer, page number restart and format. Header and footer become rich text with fields (title, as-at date, page x of y) and a logo. DRAFT / Confidential text watermark per document.
- **P9-S7 Roll forward to next month.** File > New period from this file: copy the document, advance a document-level report date that date fields and formulas use (TODAY/NOW read it too, so a re-exported PDF never changes by itself), clear the cells marked "input, clear on roll-forward", keep formulas, styles, charts and text; optional "keep last month's values as a Previous column". A checklist after roll-forward lists blank inputs and errors. "Compare with last month": values and paragraphs that changed, side by side. Acceptance: roll the sample forward, fill inputs, all totals, charts and sentences update.
- **P9-S8 Finance checks and display units.** Check cells (a cell marked "check" must be zero, shown green or red); footing check option on totals (sum of rounded values against the rounded total); export warns, with a list and click-to-go, when any check fails, an error is shown or a roll-forward input is blank. Display unit per table and per document (absolute, thousand, million, lakh, crore) that scales shown values only and updates the unit caption.
- **P9-S9 Templates and find/replace.** `.ldgt` template (styles, page setup, sections, placeholder blocks); New from template; a "Monthly board memo" template from the reference layout with made-up content and a memo header block. Find and replace across text, captions and typed cell inputs (never calculated values).
- **P9-S10 Direct text formatting.** Home tab font group: font family (document font list), size, grow/shrink, colour, highlight, strikethrough, superscript, subscript, change case, clear formatting, format painter; paragraph group: line spacing, space before/after, indents, paragraph shading and border. Stored as runs and paragraph properties on top of the style, so "clear formatting" returns to the style. Typst, .docx and LaTeX mappings per the D6 table.
- **P9-S11 Hyperlinks, symbols and shapes.** Hyperlinks to web addresses, files and headings in the document (Ctrl+K), live in the PDF; Insert > Symbol (recent symbols, currency signs such as ৳ ₹ € £, arrows, maths, search by name); simple shapes as block objects (rectangle, rounded box, line, arrow, callout) with fill, outline and text, drawn by Typst.
- **P9-S12 Cell formatting buttons.** Number-format buttons on the Home and Table tabs (currency, percent, comma style, more and fewer decimals, lakh/crore, dash for zero); borders per cell edge with style, width and colour, plus the existing presets; fill colour picker with theme and recent colours; format painter for cells. In Typst, .docx, .xlsx and LaTeX (`tabularray`).

### Phase 10: PDF fidelity (3 sessions)

- **P10-S1 Table text in extracted PDF (D7).** Goal: `pdftotext -layout` prints each table row on one line, cells in column order, columns separated by at least two spaces and aligned across rows, numbers intact. Check what breaks today on the sample (wrapped cells, merged headers, tight columns, ligatures); fix in `prelude.typ` (minimum column gap, no hyphenation or ligatures in cells, no wrapping in numeric columns). Wrapped text cells will still break across lines, so as the guaranteed path: attach each table as CSV inside the PDF (Typst `pdf.attach`) and add File > Export text (the document as plain text with aligned tables). Golden tests: `pdftotext -layout` output of fixture reports under `crates/ledger-layout/tests/pdftext/`, compared in CI (poppler-utils). Copy from Edge, Acrobat Reader and SumatraPDF checked by hand once.
- **P10-S2 Tagged PDF and standards.** The PDF is already tagged; check and enrich it: document title and language, header rows as TH (check merged headers), alt text for charts and images from caption or title, bookmarks from headings. Export dialog options: PDF/A-2b (archiving; PDF/A-3 if tables are attached), PDF/UA-1 (accessibility), page range. Tests: structure tree golden (`pdfinfo -struct-text` or `pikepdf`) and veraPDF in CI if it installs cleanly.
- **P10-S3 Markdown inside the PDF (D9).** Export option "Markdown text layer", off by default, in two parts:
  - Always (when on): the Markdown export (P13-S4) attached to the PDF as `report.md` next to the table CSVs. Exact and safe, but plain text viewers do not show attachments (`pdfdetach` and most PDF readers do).
  - The text layer (first check that `pdftotext` and the target viewers extract Typst text with a transparent fill): invisible Markdown markers drawn at their place on the page in transparent text, so extraction reads `# Heading`, `- item`, `**bold**`, and tables as `| cell | cell |` with an invisible `|---|` row in the gap under the header. The markers are tagged as artifacts so screen readers and the PDF's structure tree skip them. This combines with D7: the pipes make `pdftotext -layout` columns clearer, not worse.
  - Rejected: `ActualText` replacement (screen readers would read the markers, which breaks PDF/UA) and a second invisible copy of the whole text (doubles everything on copy).
  - Trade-offs: copying text from a PDF reader also copies the markers; a page reflowed by a reader may show stray pipes. That is why it is an option.
  - Tests: `pdftotext` and `pdftotext -layout` goldens of the sample with the option on, checked to be valid Markdown (parsed with `pulldown-cmark` back to the same headings, lists and table cells); the structure tree golden is unchanged by the option; copy from Edge and Acrobat checked by hand once.

### Phase 11: Spreadsheet depth (10 sessions)

IronCalc 0.9.1 already implements most of the Excel library, so the work is verifying it through Ledger, filling small gaps, and the parts that clash with stable ids.

- **P11-S1 Function coverage suite.** Table of every Excel function (about 500) with family and status: works in Ledger, adapter fix needed, missing (AGGREGATE, others found), out of scope (cube, web). Generated `docs/FUNCTIONS.md`. One test per function from Microsoft's documented examples, run in CI; unsupported functions give "not supported yet: XYZ" instead of `#NAME?`. Check the newest IronCalc release and the cost of upgrading.
- **P11-S2 Verify against real Excel results.** A real Excel-saved .xlsx stores Excel's own cached result for every formula: import such workbooks (made-up numbers, many functions per family), recalculate in IronCalc, compare cell by cell. Families: math, statistical, logical, information, lookup, text. Fix adapter differences; report engine bugs upstream with a minimal case.
- **P11-S3 Verify date, time and financial families.** Same method: EOMONTH, EDATE, WORKDAY, NETWORKDAYS, YEARFRAC, DATEDIF, day-count conventions, NPV, IRR, XNPV, XIRR, PMT, RATE, PV, FV, NPER, bond functions; implement AGGREGATE and other gaps in the adapter.
- **P11-S4 Spills and position-based functions with stable ids. Opus.** Why Opus: it decides how Excel's position-based ideas fit a model built on stable ids, and a wrong rule silently points formulas at the wrong cells. A spilled array in a Ledger table (does it add rows with ids, how it meets a totals row, `A1#` references), OFFSET and INDIRECT (text addresses resolved to ids at calculation time, recalculated on structure change), volatile functions tied to the report date. Write the rules into the spec, then implement.
- **P11-S5 Errors and Trace Calculation.** Plain sentence per error kind with the cell that started it and how to fix it; circular reference shown as the path; Problems panel listing every error in the document. Trace view: tree of precedents and dependents across tables with values and the first error highlighted.
- **P11-S6 Spreadsheet editing.** Fill down/right, copy/paste of formulas with relative adjustment, sort rows (totals row stays), named ranges usable in formulas and fields, whole-column references. (Calc sync without a full workbook reload moves to P15-S2.)
- **P11-S7 Conditional formatting.** Rules per range (negative red or in brackets, above/below a number or a limit cell, between); check whether IronCalc's conditional-formatting module can evaluate them; shown on screen, PDF, LaTeX (cell colour), .docx (direct formatting) and .xlsx (native rules).
- **P11-S8 Sheet view.** Open a table full-window as a spreadsheet (for tables too large to edit comfortably on the page): freeze panes (rows and columns), filter (by value list, number and text conditions; a filtered table prints filtered or in full, chosen per table; SUBTOTAL ignores hidden rows), sort from the column header, column resize, zoom. Same `Session` commands as on the page, so undo and references work the same.
- **P11-S9 Non-printing tables.** A table can exist without being on the page: the model already keeps tables in their own map, so a "data table" is one with no block in the document flow. Per placed table, a "Show in print" switch (Table Layout tab): off keeps the table on screen with a non-printing marker (hatched edge, like Word's hidden text) but leaves it out of the PDF, Word, LaTeX and Markdown exports and the page count. Either way the table still calculates and can be used by formulas, fields and charts. The .xlsx export keeps every table (it is the data). File format: new field with a migration; tests that a hidden table changes no page and its values still reach a field and a chart.
- **P11-S10 Data view.** A second workspace beside the page view (View tab and Ctrl+Tab): the document's tables as sheet tabs along the bottom, as in Excel, using the P11-S8 sheet grid. Tables created here are data tables (not printed) by default; tabs can be added, renamed, reordered, coloured and deleted (deleting one that others use shows who uses it first). Each tab shows whether the table is on the page, hidden from print or data only. "Place on page" inserts a printed view of a data table at the caret; clicking a reference to a data table in the formula bar jumps to its tab. Formulas point into data tables by clicking cells in the Data view, as on the page.

### Phase 12: Import and data refresh (7 sessions)

- **P12-S1 .docx import (one-time move of the current report).** Paragraphs and runs, styles mapped to Ledger styles, lists, tables as presentation tables with numbers detected so "make computational" works, images, sections, headers and footers, footnotes; anything outside the D6 rules (text boxes, wrapped images) becomes the nearest allowed form and is listed in an import report.
- **P12-S2 .xlsx import, full.** Formulas (A1 to id references), cross-sheet references become cross-table references, number formats, merged header cells, column widths as weights, bold and shading; sheet chooser with a row range; import report of what was not brought in.
- **P12-S3 Refresh data from a workbook.** A table keeps a saved link: workbook path pattern (for example `TB_*.xlsx`), sheet, range or a header row to match, and row/column mapping by label (not position, because the source layout shifts). Data > Refresh pulls this month's values into the input cells as one undo step, shows what changed, and lists rows or columns it could not match. Works with CSV too.
- **P12-S7 Linked data tables.** In the Data view, "New table from file" or "Link to file" on a tab ties a whole data table to an Excel sheet (or a range or named table in it) or a CSV file, using the P12-S3 mapping: columns matched by header label, rows by a key column you choose (for example account code), so a reference to a row follows that row when the source reorders. Data > Refresh all (one undo step, with a summary of changed, added and missing rows; a reference to a row that disappeared becomes `#REF!` with the reason); optional refresh when the document opens; link status on the tab (source path, last refreshed, file missing); paths stored relative to the document so the report folder can move.
- **P12-S4 Charts from Word and rich paste.** Embedded Word/Excel charts (chart XML with cached data) become a computational table plus a bound chart. Paste HTML from Word, Excel and browsers: styled text, lists and tables.
- **P12-S5 HTML/CSS template import: styles and pages (D8).** File > Import HTML template reads an `.html` file with its CSS (linked, `<style>` and inline) using `html5ever`/`scraper` and `lightningcss`, computes the cascade per element, and turns it into a Ledger template: named styles from the computed styles of `h1`-`h4`, `p`, classes used on paragraphs; fonts (`@font-face` files shipped with the template are stored in it if their licence allows, otherwise the nearest bundled font), colours, sizes, spacing, alignment, borders; `@page` size and margins; `<header>`/`<footer>` as running header and footer; lists; images; a two-column `flex` or `grid` row becomes a two-column row block.
- **P12-S6 HTML templates: tables, placeholders and the import report.** Tables with `thead`, `colspan` in header rows, cell backgrounds, borders and column widths (to weights); placeholders that make the template live: `{{field}}` text for document fields (title, report date, any named cell), `data-ledger-table="Deposits"` on a table to bind it to a computational table, `data-ledger-chart` for charts. Anything outside D6 (absolute positioning, floats with wrap, gradients, shadows, more than two columns) becomes the nearest allowed form and is listed in the import report. Test: a set of sample templates rendered by the pre-installed Chromium and by Ledger to PNG; a pixel-difference score per page is tracked (not an exact match) and a side-by-side image attached to the PR.

### Phase 13: LaTeX and Markdown export (4 sessions)

- **P13-S1 Text, structure and pages.** `ledger-latex` crate (no egui); File > Export LaTeX writes a folder: `report.tex`, `figures/` and a README with the compile command (`xelatex report.tex`, run twice for references). Preamble from the document's styles (a macro per style), `fontspec` with the document fonts, `geometry` per section, `pdflscape`, `fancyhdr`, `enumitem`, footnotes, `\label`/`\ref`, TOC, lists of tables and figures, watermark, `hyperref`. Escaping of `\ & % $ # _ { } ~ ^`. Readable source with a comment marking each block.
- **P13-S2 Tables and charts.** `longtblr` from `tabularray` (per-cell borders and fill without hacks) with `p{..}` columns at the widths Typst measured or `X` columns at weight ratios, repeated header rows, `\multicolumn` for merged headers, cell fill and per-edge borders, totals row, unit caption and notes, numbers as shown values; charts and images as one-page PDFs compiled by Typst in `figures/`; two-column rows as `minipage`s.
- **P13-S3 Compile check in CI.** CI compiles the exported sample and a stress document with XeLaTeX (Tectonic, which runs XeTeX, with its package cache kept between runs; or TeX Live from apt if Tectonic's downloads are blocked). Fails on any LaTeX error or overfull table. Same page count as the Typst PDF is not required; same `pdftotext -layout` table rows are.
- **P13-S4 Markdown export (D9).** File > Export Markdown writes `report.md` and `report_files/` (GitHub-flavoured Markdown). Headings `#`, bold and italic, underline as `<u>` (option: drop), lists, footnotes `[^1]`, links and cross-references as anchor links ("Table 3"), TOC as a list of links, page breaks dropped. Tables as pipe tables with shown values (formats and display units applied, never formulas), numbers right-aligned (`---:`), columns padded so the raw file reads as aligned text, merged header cells flattened into the column header ("Outflow / Week 1"), totals row in bold, unit caption and notes as an italic line. Charts and images as PNG files with alt text; fields as their current text. Test: golden `.md` of the sample, parsed back with `pulldown-cmark` to the same structure.

### Phase 14: Excel and Word export completeness (3 sessions)

Lower priority than PDF: colleagues rarely edit Word files.

- **P14-S1 Real-Office check script.** `scripts/office_check.ps1` for the owner's Windows PC: opens every export of a fixed corpus in Excel and Word through COM, records repair prompts, lets Excel recalculate and compares each value with Ledger's, writes a pass/fail report to paste into the PR. LibreOffice headless conversion in CI as the earlier, cheaper check. Run it once after P9-S1 too.
- **P14-S2 .xlsx completeness.** Column widths from weights, lakh/crore codes, limit lines, named ranges, conditional formats, display units.
- **P14-S3 .docx completeness.** Styles as Word styles, lists as numbering, images, captions, cross-references, footnotes, TOC field, sections, rich headers and footers, watermark, minimum column widths so digits never wrap. Charts stay pictures (native Word charts: Later).

### Phase 15: Performance on big documents (3 sessions)

- **P15-S1 Budgets in CI.** The P8-S1 generator and budgets become `cargo bench` plus a CI check that fails at 2x: open under 2 s, keystroke under 50 ms, cell edit to every dependent updated under 100 ms, autosave never blocks typing.
- **P15-S2 Incremental pipeline. Opus.** Why Opus: caching across calc, chart rendering, Typst compile and the page editor on worker threads, where a stale cache shows a wrong number, the one failure this product cannot have. Calc sync without a full workbook reload (deviation P3-S1, using IronCalc's own row and column operations); memoised per-block Typst source and chart SVG keyed by inputs; visible pages first; a debug-build check that compares incremental output with a full rebuild.
- **P15-S3 Large tables and memory.** 5,000 x 100 cell tables scroll smoothly; undo and image memory bounded; startup time of the portable exe.

### Phase 16: Accessibility, language and platforms (4 sessions)

- **P16-S1 Accessibility.** Every control usable by keyboard (dialogs, grid, page editor); AccessKit names and roles complete across the app (the page editor's nodes come from P8-S4), checked with NVDA (Windows) and VoiceOver (macOS); UI scale and high-contrast theme.
- **P16-S2 Spell check and language.** Hunspell dictionaries (English first), per-document language; Bangla text and digits if needed (open question 1).
- **P16-S3 macOS.** Cmd shortcuts and native menu bar, `.app` bundle with `.ldg` association, Retina, CI tests on `macos-latest`; signing and notarisation if there is an Apple developer account.
- **P16-S4 Linux.** Wayland and X11, `.desktop` file and MIME type, AppImage or Flatpak; fonts and portal dialogs on GNOME and KDE.

### Phase 18: Review: comments and Track Changes (3 sessions)

- **P18-S1 Comments.** Comments anchored to a text range or a cell, with author and time, replies, resolve; side pane beside the page; Review tab buttons (new, next, previous, delete, resolve); saved in the `.ldg`; exported as Word comments and, optionally, as PDF annotations.
- **P18-S2 Track Changes model. Opus.** Why Opus: revisions sit on top of the command and undo model across text, table structure and cell inputs, and a mistake loses or misattributes an edit in a regulated report. When tracking is on, each command is recorded as a revision (author, time, before and after): text insertions and deletions, formatting changes, rows and columns added or removed, and cell input changes (old and new input with their shown values). Undo and redo stay consistent with revisions; the file format stores them (with a migration).
- **P18-S3 Track Changes on the page and in exports.** Markup on the page (insertions underlined in the author's colour, deletions struck through, changed cells marked with the old value), Review tab: track on/off, show markup / simple / original, accept or reject one or all, next and previous change. PDF export with or without markup; .docx with native `w:ins`/`w:del` revisions.

### Phase 17: Release and updates (2 sessions)

- **P17-S1 Release pipeline.** SemVer for the app (file format version separate), `CHANGELOG.md`, tag push builds all platforms and publishes a GitHub Release with SHA-256 sums; per-user Windows installer (`cargo-wix`, no admin) beside the portable zip, with `.ldg` association; code signing if a certificate is bought. Release checklist: full tests, finish-line tests, fixture corpus, PDF text goldens, LaTeX compile, Office check, budgets.
- **P17-S2 Update notice.** Opt-in check against GitHub Releases on start (at most daily, nothing sent but the request); "Version X is available" with notes; for the portable build, download, checksum check, replace on restart. Crash logs stay local; a "Copy crash report" button.

## Order of priority

| Order | Work | Why here |
| --- | --- | --- |
| 1 | P7 Never lose work | Cheapest and most important |
| 2 | P8-S1 to P8-S5 Editing on the page, then P8-S9, P8-S10 Ribbon | Owner's decision (D5); every later feature adds its buttons once, to the ribbon on the page |
| 2 (parallel) | P11 Spreadsheet depth | Other crates, so it runs alongside P8 |
| 3 | P10-S1 PDF table text, then P8-S6 to P8-S8 | The on-page table overlay is built on the final table layout |
| 4 | P9 Structure and monthly cycle | Styles, sections, roll-forward, checks: the monthly report needs them |
| 5 | P12-S1 Word import, P12-S3 data refresh, P12-S7 linked data tables | Move the current report in once; then each month's numbers come in without retyping |
| 6 | P10-S2, P10-S3 Tagged PDF, standards, Markdown layer | PDF is what readers get; the Markdown layer needs P13-S4 first |
| 7 | P13 LaTeX and Markdown export, P12-S5/S6 HTML templates | Need P9's structure (styles, sections, lists, images); D6 rules keep them cheap |
| 8 | P12-S2, P12-S4, P15 Performance | P15-S2 once features settle; P8-S1 already gives early numbers |
| 9 | P18 Comments and Track Changes, P14 Word/Excel completeness | Needed once others review drafts; Word export rarely edited |
| 10 | P16, P17 | Before others use it beyond the owner |

## Usage estimate

Baseline: the owner reports that everything so far used about 35% of one weekly usage limit. That covers about 28 build sessions (Phases 0 to 6 plus 5 fix sessions, several on Opus) and the planning and prototype threads, so about **1.2% per session** on average. Assumptions for the remaining work:

- A routine Sonnet session costs about 1.2% of a weekly limit; a heavy Sonnet session (big UI or many files) about 1.6%; an Opus session about 3.5% (Opus uses the limit roughly 2 to 3 times faster for the same work, and these sessions are also the hardest).
- Each phase adds about 20% for fixes found when the owner tries it (as Phases 5 and 6 did).
- The codebase grows, so later sessions read more; the lean workflow (CLAUDE.md, briefs, quiet commands) holds this down. Treat every figure as plus or minus 40%.

| Phase | Sessions (Opus) | Estimate, % of a weekly limit |
| --- | --- | --- |
| P7 Never lose work | 4 | 6 |
| P8 Editing on the page and ribbon | 10 (3) | 30 |
| P9 Structure and monthly cycle | 12 | 20 |
| P10 PDF fidelity | 3 | 5 |
| P11 Spreadsheet depth and Data view | 10 (1) | 18 |
| P12 Import and data refresh | 7 | 13 |
| P13 LaTeX and Markdown export | 4 | 6 |
| P14 Excel and Word completeness | 3 | 5 |
| P15 Performance | 3 (1) | 7 |
| P16 Accessibility, language, platforms | 4 | 6 |
| P17 Release and updates | 2 | 3 |
| P18 Comments and Track Changes | 3 (1) | 8 |
| **Total** | **65 (6)** | **about 127, so about 1.3 weekly limits** |

Opus effect: the 6 Opus sessions are about a fifth of the total (about 25 of 127). Running all 65 on Opus would roughly double the total; running the 6 design sessions on Sonnet would save about 14 but risks rework in exactly the sessions that are hardest to fix later.

Suggested pace, keeping about a third of each week's limit free for fixes, questions and other use:

| Week | Phases | Estimate |
| --- | --- | --- |
| 1 | P7, P8-S1 to P8-S5, P11-S1 to P11-S3 in parallel | about 30% |
| 2 | P10-S1, P8-S6 to P8-S10, rest of P11 including the Data view | about 28% |
| 3 | P9 | about 20% |
| 4 | P12 including linked data tables, P13, P10-S2/S3, P15 | about 29% |
| 5 | P18, P14, P16, P17 | about 22% |

The owner's review and trying each phase on Windows is likely to set the real pace more than the usage limit.

## Testing strategy

| Layer | What | Where |
| --- | --- | --- |
| Model | Unit tests per command; property tests: random sequences undo to the original, references survive any insert/delete/move | `ledger-model/tests` |
| Calculation | Function coverage suite (Microsoft's documented examples); Excel-saved workbooks whose cached results are compared with IronCalc's after import (made-up numbers) | `ledger-calc/tests` |
| Layout | Typst source snapshots; page count and block positions; a few pages compared to reference PNGs with a pixel tolerance | `ledger-layout/tests` |
| PDF text | `pdftotext -layout` goldens per fixture report (D7); attached CSVs equal the table values; structure tree goldens | `ledger-layout/tests/pdftext` |
| LaTeX | Exported sample and stress document compile with XeLaTeX in CI; same table text as the Typst PDF | `ledger-latex/tests` |
| Markdown | Golden `.md`; parsed back with `pulldown-cmark` to the same structure; same check on text extracted from a PDF with the Markdown layer | `ledger-markdown/tests`, `ledger-layout/tests/pdftext` |
| HTML templates | Sample templates rendered by Chromium and by Ledger; pixel-difference score tracked per page | `ledger-app/tests/html_import` |
| UI | `egui_kittest` by accessible name, including the page editor's AccessKit nodes; logic in `Session` so most tests need no window | `ledger-app/tests` |
| Files | Fixture corpus per format version; fuzzed loader never panics; save failure paths | `ledger-io/tests`, `fuzz/` |
| Interop | Round trips (ldg to xlsx to ldg, ldg to docx to ldg); OOXML schema check; LibreOffice headless; real-Office script on the owner's PC before each release | `ledger-app/tests`, `scripts/` |
| Performance | Budgets from P8-S1 in CI at 2x tolerance | `benches/` |

The 7 prototype finish-line tests from the spec stay in the suite and are the first thing every release checks.

## Risks

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Typst recompile too slow for typing on long documents, worse with TOC, references and page x of y (several layout passes) | Laggy editing on the page | P8-S1 measures with those in place; P8-S2 picks a fix (recompile from the changed page, quick single-paragraph compile, re-rasterise only changed pages); P15-S2 caching |
| Span mapping through generated source misses cases (escaping, fields, tables, footnotes) | Caret in the wrong place | P8-S2 builds an explicit source map and tests every block type; own hit boxes for objects |
| Typst upgrades change the span or frame API the editor depends on | Editor breaks on upgrade | Keep it behind `ledger-layout`; upgrade in a dedicated session with the editor tests |
| IME and caret rectangle on Windows with a custom-drawn page | Wrong candidate window, broken input for some languages | P8-S5 tests IME on Windows first |
| Screen readers cannot read a custom-drawn page | Accessibility lost | AccessKit nodes from P8-S4 onward |
| `pdftotext -layout` cannot keep wrapped cells on one line | D7 only partly met by layout | Attached CSV and Export text (P10-S1); tags for readers that use them |
| LaTeX output differs from the Typst PDF in line and page breaks | Two slightly different documents | D6 keeps features mappable; tests compare content and table text, not pages |
| IronCalc differs from Excel in edge cases | Wrong numbers | Compare against Excel's cached results (P11-S2, P11-S3); report upstream |
| Spills and INDIRECT clash with stable ids | Formulas point at wrong cells | Rules decided in P11-S4 before implementation |
| Recovery and backup files hold confidential figures | Data left on shared drives | Recovery in the user profile (P7-S1) |
| No PDF encryption or password in typst-pdf | Cannot password-protect a PDF from Ledger | State it in the export dialog; open question 4 |
| Cache bugs show stale numbers | Wrong figures in a board memo | Debug-build comparison against a full rebuild |
| .docx import long tail | Imported report looks off | One-time move only; import report lists everything changed |
| HTML templates use CSS that D6 does not allow (flex layouts, absolute positions, gradients) | Imported template looks different from the browser | Nearest allowed form plus an import report; open question 9 decides whether to widen D6 |
| Markdown text layer confuses copy-paste or reader reflow | Stray `#` and `|` when copying from a PDF reader | Off by default; markers tagged as artifacts; attached `.md` is the exact copy |
| Track Changes interacts with undo, recalculation and every command | Lost or misattributed edits | Separate Opus design session (P18-S2); property tests: accept all and reject all give the two expected documents |
| Scope creep toward a full Word clone | Never stable | Out-of-scope list; D6 rules; each phase has a finish line |

## Open questions for the owner

1. **Bangla:** is Bangla text or digits needed anywhere in reports? It affects fonts, the LaTeX engine and number formats.
2. **LaTeX use:** is the `.tex` for someone to edit by hand, for a journal or system that requires LaTeX (a specific class?), or for archiving? Which engine do its readers use (XeLaTeX is the plan)?
3. **PDF text:** which tool reads text out of the PDF (a text viewer after `pdftotext`, copy from Adobe Reader, a bank system that parses PDFs)? Should the Markdown text layer be on by default for you, given that copying from a PDF reader then also copies `#` and `|`?
4. **PDF standards and security:** do reports need PDF/A for archiving, or a password? Password protection would need a separate tool after export.
5. **Monthly data:** where do each month's numbers come from (trial balance export, a fixed workbook, a system CSV)? This shapes the refresh mapping in P12-S3.
6. **Roll-forward:** besides input cells, should commentary text or chart titles be flagged for review each month?
7. **Platforms and signing:** is Windows enough for now? Is a paid code-signing certificate acceptable, or do unsigned portable builds stay?
8. **Others using it:** will colleagues install Ledger (raises P16/P17 and IT approval questions), or is it for you alone for now?
9. **HTML templates:** where do they come from (bought or downloaded, made by a designer, made with an AI tool)? If one relies on layouts D6 does not allow (three columns, text wrapped round pictures), should D6 widen for templates, at the cost of a less clean LaTeX export?
