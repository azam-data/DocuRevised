# CLAUDE.md

Ledger (repo DocuRevised): a Rust desktop writer whose tables are live spreadsheets. Read this file first; it is meant to replace reading the whole spec and dev log.

## Start of a session ("Do P2-S1")

1. Read the brief for the phase: `docs/briefs/P<n>.md`. Phases up to 9 have a brief; phases 10 and later are planned in `docs/ROADMAP.md`: write the phase brief from it when the phase starts.
2. Only if the brief is not enough, read the spec section by heading, not the whole file: `grep -n '^#' docs/SPEC.md`, then `sed -n 'A,Bp' docs/SPEC.md`.
3. Do not read `DEVLOG.md` in full. Its newest entry is at the top: `sed -n '1,40p' DEVLOG.md` if you need the last result.
4. Find code with `grep -n 'pub fn\|pub struct\|pub enum' <file>` before reading a big file; read only the ranges you need.

## Commands

Keep output short: `-q`, and pipe through `tail`.

```
cargo build -q                                   # crates only (spikes are not default members)
cargo test -q 2>&1 | grep -E '^test result|FAILED|panicked|error' | head -40
cargo test -q -p ledger-app --test writing <name>   # re-run one failing test
cargo clippy -q --all-targets -- -D warnings 2>&1 | head -60
cargo run -p ledger-app --release -- --sample
```

- `cargo test` with no `--workspace` runs the app crates only (`ledger-calc` brings in IronCalc, about 20 s on a cold build). The spikes (`spikes/`) pull in Typst and take minutes to build; build them only when you touch them (`-p typst-spike`, `-p calc-spike`).
- Do not run `cargo fmt` on files you did not change: the repo is not rustfmt-formatted and it reflows everything.
- The cloud environment's setup script installs the screenshot libraries (`libxkbcommon-x11-0 libegl1 mesa-vulkan-drivers xvfb`) and pre-builds the crates; if they are missing, install them with `apt-get install -y`.
- Screenshots: only in the last session of a phase (or when that session's acceptance item asks for one), with `xvfb-run`, at scale 1. Attach it to the PR; do not read it back more than once.

## Architecture map

| Crate | Owns | Key files |
| --- | --- | --- |
| `ledger-model` | Document, blocks, tables with stable ids (`RowId`, `ColId`, `TableId`), `Command` + `History` (undo = apply inverse; `Command::Batch` for multi-step) | `document.rs`, `table.rs`, `command.rs`, `ids.rs`, `sample.rs` (dummy data), `formula.rs` (A1 text <-> id references `[t3!r12c4:r15c4]`), `restructure.rs` (range corners through delete and move), `range.rs` (`DocPos`, `DocRange`, delete/style/align across blocks), `fragment.rs` (copy and paste), `styles.rs` (named paragraph and character styles, font list, P9-S1), `lists.rs` (list markers, P9-S2), `media.rs` (pictures, P9-S3), `captions.rs` (caption numbers, references, P9-S4), `contents.rs` (contents lines, P9-S5), `templates.rs` (built-in templates, P9-S9), `units.rs` (display units, P9-S8), `direct.rs` (direct formatting over a range, P9-S10), `links.rs` (hyperlink targets), `comments.rs` (review comments, P18-S1), `review/` (Track Changes records, accept and reject, P18-S2; read the notes at the top of `mod.rs`), `shapes.rs` (shape blocks, P9-S11) |
| `ledger-calc` | IronCalc 0.9.1 adapter (only crate that knows IronCalc): sheet `t_<id>` per computational table, `Calc::sync(&doc)` diffs and recalculates, values cached by `CellAt`, D3 rounding, errors with origin; `show` = what a cell or field shows (screen and PDF); `excel` = formula text Excel can read (xlsx export); `catalog` = every Excel function and its status (P11-S1); `spill` = where results may fill cells, `rewrite` = calls changed before the engine sees them (P11-S4, D8) | `lib.rs` (API), `engine.rs`, `show.rs`, `excel.rs`, `catalog.rs`, tests in `tests/calc.rs`, `tests/functions.rs`, `tests/excel_files.rs`, `tests/spill.rs` |
| `ledger-io` | `.ldg` zip (`manifest.json`, `document.json`, `tables/<id>.json`, `charts/<id>.json`, `media/<name>`), atomic save + `.bak`, version checks | `lib.rs`, `extras.rs` (fields of newer versions kept), `resilient.rs` (failing disks: retry, copy), `lock.rs` (second window), `docx_import/` (Word import, P12-S1; charts P12-S4), `html_paste.rs` (clipboard HTML, P12-S4), `html_import/` (HTML templates: CSS cascade, styles, page, P12-S5; tables, placeholders, P12-S6; browser comparison `ledger-app/tests/html_import/compare.js`), `xlsx_export.rs` with `xlsx_rules.rs` and `xlsx_format.rs` (Excel codes for lakh and display units, P14-S2), `xlsx_import.rs` + `xlsx_formulas.rs` (workbook read and formula rewrite, P12-S2); format in `docs/FORMAT.md`; tests in `tests/` (`fixtures/v<N>` kept forever) |
| `ledger-app` | eframe/egui 0.37 shell; the only crate that knows egui | `app.rs` window, menus; `dialogs.rs` modal dialogs; `doc_view.rs` editor column; `session.rs` open document, undo, dirty state, `calc()` values synced after every change (no egui, unit-testable); `grid.rs` table grid editor (selection, keys, cell editor, border drag); `table_layout.rs` cell positions and painting; `col_width.rs` column widths (no egui); `table_edit.rs`, `table_style.rs`, `number_format.rs` table operations on `Session` (no egui); `formula_edit.rs` reference pointing, Show formulas, error notes (no egui); `formula_bar.rs` formula bar and click-to-reference; `toolbar.rs`; `preview.rs` page view (pages on demand, caret, click to block and offset), `page_worker.rs` its window, full and raster threads (first pages first, P15-S2), `page_edit.rs` caret keys on `Session` (P8-S2), `page_select.rs` selection keys, `page_input.rs` page keyboard, clipboard, accessible text and IME (P8-S4, S5), `page_format.rs` style, align and fields on the page selection, `page_actions.rs` menu and shortcuts to the page (P8-S5), `page_table.rs` table cells on the page and `preview/pointer.rs` page mouse, keys, drag and drop and context menu (P8-S6, S7), `page_words.rs` word and paragraph units, `page_drop.rs` move and copy a selection (P8-S7), `workspace.rs` page mode or classic layout, `outline.rs` Outline panel, `sections.rs` move a heading's section, `page_objects.rs` selected block, move, chart width, `preview/mode.rs` page mode glue, `preview/blocks.rs` chart handles and page-break marks, `preview/zoom.rs` fit width and two pages (P8-S8); `commands.rs` command registry (every command once: name, icon, tab, group, enabled check) and `ribbon.rs` ribbon, Quick Access Toolbar, backstage (P8-S9), contextual tabs, command search and KeyTips (P8-S10); `chart_view.rs` charts in the editor (resvg), `chart_dialog.rs` Chart menu + dialog, `chart_edit.rs` chart operations on `Session`; `recovery.rs`, `autosave.rs`, `recent.rs` autosave, crash recovery, recent files (profile folder); `session/files.rs` open and save; `rich.rs` styled text <-> runs; `clipboard.rs` plain text, HTML and own format for copy and paste, `session/ranges.rs` range edits (P8-S3); `fonts.rs` Libertinus Serif; `more_actions.rs` commands from Phase 9 on (`Action::More`); `session/styles.rs`, `styles_ui.rs` (Format > Styles), `docx_styles.rs` named styles (P9-S1); `session/lists.rs`, `docx_lists.rs` lists (P9-S2); `session/images.rs`, `images_ui.rs`, `docx_images.rs` pictures (P9-S3); `session/captions.rs`, `captions_ui.rs`, `docx_captions.rs` captions and cross-references (P9-S4); `session/notes.rs` footnotes and contents blocks (P9-S5); `session/page_layout.rs`, `page_setup_ui.rs`, `docx_running.rs` sections, header and footer parts, watermark, report date (P9-S6), `docx_watermark.rs` the watermark in Word (P14-S3); `session/roll.rs`, `roll_ui.rs` New period, roll-forward checklist, compare with last month (P9-S7); `session/checks.rs`, `checks_ui.rs` check cells, display units, export warnings (P9-S8); `session/problems.rs`, `problems_ui.rs` error notes, Problems panel, Trace (P11-S5); `session/sheet_ops.rs`, `names_ui.rs` fill, cell copy, sort, named ranges (P11-S6); `session/rules.rs`, `rules_ui.rs` conditional formatting (P11-S7); `session/filters.rs`, `sheet_view.rs` row filters and the full-window sheet view (P11-S8); `print_ui.rs` non-printing tables (P11-S9); `refresh.rs`, `refresh_ui.rs` linked files and Refresh data (P12-S3); `session/data_tables.rs`, `data_view.rs` data tables and sheet tabs (P11-S10); `session/find.rs`, `find_ui.rs` find and replace, templates (P9-S9); `picker.rs` file dialogs; `session/direct.rs`, `format_ui.rs`, `docx_format.rs` direct formatting (P9-S10); `session/comments.rs`, `comments_ui.rs`, `docx_comments.rs` review comments (P18-S1); `session/review.rs` Track Changes: every edit goes through `Session::run` (P18-S2); `review_ui.rs`, `docx_changes.rs` its Review tab, pane and Word revisions (P18-S3); `office_corpus.rs` the files `scripts/office_check.ps1` opens in real Excel and Word (P14-S1); `session/links.rs`, `shapes.rs`, `symbols.rs`, `insert_ui.rs` links, symbols, shapes (P9-S11); `cell_format.rs`, `cells_ui.rs`, `docx_cells.rs` cell number buttons, fill, edge lines, cell painter (P9-S12) |
| `ledger-latex` | LaTeX export (P13): document to `report.tex` + fonts and pictures for XeLaTeX | `lib.rs`, `preamble.rs`, `pages.rs`, `text.rs`, `blocks.rs`, `tables.rs`, `figures.rs`, tests in `tests/latex.rs` (compiled with XeLaTeX by CI job `latex`; locally `LEDGER_XELATEX=1`) |
| `ledger-numfmt` | Excel-style number format codes, lakh/crore, zero as dash | `lib.rs`, golden tests |
| `ledger-layout` | Document as Typst source (P4-S1); `compile.rs` `Compiler` renders pages, block positions and PDF (P4-S2); `source.rs` one file per block + cache, `window.rs` pages around an edit, `hit.rs` click and caret through the source map (P8-S2), glyph, line and selection boxes (P8-S4), `TableBox` cell boxes from row marks in `prelude.typ` (P8-S6), chart boxes and page-break marks (`Layout::block_boxes`, `page_breaks`, P8-S8), `extract.rs` table CSV for the PDF and plain-text export (P10-S1), `pdf.rs` PDF/A, PDF/UA and page range (P10-S2), `markdown.rs` Markdown export (goldens `tests/markdown/`; its PDF text layer P10-S3 is `ledger-md-*` in `prelude.typ`), `styles.rs` style rules in `main.typ`, `running.rs` headers, footers, watermark and section rules (P9-S6), `fonts.rs` bundled Source Sans 3 (P9-S1) and the Taka sign (P9-S11), PDF text goldens in `tests/pdftext/` | `lib.rs` (`typst_source`), `compile.rs`, `prelude.typ` (`ledger-table` helper), `text.rs` (escaping, runs), `table.rs`, snapshots in `tests/snapshots/` |
| `ledger-chart` | `ChartSpec` + table range -> `ChartData` (categories, series, labels in cell formats) -> SVG: column, bar, line, pie, combo, stacked, second axis, limit line | `data.rs`, `scale.rs` (round ticks), `svg.rs`, tests in `tests/chart.rs` |

Rules that hold everywhere:

- Every edit is a `Command` through `Session::apply` / `History`, so it can be undone. Cells store what the user typed, never calculated values.
- References use stable ids, never positions. Blank is not zero.
- Numbers: IronCalc `f64`, results rounded (fixed-decimal cells to their places, others 15 significant digits, half away from zero).
- UI tests use `egui_kittest` and find widgets by accessible name (`tests/ui.rs`, `tests/writing.rs`). Logic goes in `session.rs` so most tests need no window.
- The code is the truth where it differs from `docs/SPEC.md`; record the difference in the spec's deviations log.

## Keeping files small

- New features go in new modules, not into the big ones. `app.rs` (window) and `doc_view.rs` (editor column) only call into them. For example the P2 grid editor lives in `ledger-app/src/grid.rs`, its session operations in `table_edit.rs`.
- Files over about 600 lines (`app.rs` is one) do not grow further: move the part you change into its own module first.

## Model per session

Each brief marks sessions as **routine** (follows a clear spec: Sonnet is enough) or **design** (new architecture or tricky UI: use Opus). Start routine sessions on Sonnet.

## End of a session

- `cargo test -q` and clippy pass.
- Add a DEVLOG entry at the top, at most 15 lines: result, acceptance table, findings. No narrative of the work.
- PR body: summary bullets and tests, about 25 lines.
- Never commit real bank data, names or figures; fixtures use made-up numbers.
