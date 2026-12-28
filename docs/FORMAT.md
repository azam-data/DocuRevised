# The `.ldg` file format

Current format version: **11** (`ledger_io::FORMAT_VERSION`). Written by `crates/ledger-io`, types in `crates/ledger-model`. The code is the truth; when this file and the code differ, fix this file. A test (`tests/fixtures.rs`) opens a file of every format version, so an old file never stops opening unnoticed.

## Container

A `.ldg` is a zip (deflate) of JSON files, all UTF-8:

| Entry | Holds | Since |
| --- | --- | --- |
| `manifest.json` | versions and the writing app | 1 |
| `document.json` | title, page setup, blocks, id generator | 1 |
| `tables/<id>.json` | one table each (`<id>` is the number inside `TableId`) | 1 |
| `charts/<id>.json` | one chart each | 2 |
| `media/<name>` | a picture file (PNG, JPEG or SVG) as is; `<name>` is a hash of its bytes plus its extension, so equal pictures are stored once. Only pictures a block shows are saved | 4 |

Other entries are kept byte for byte on save (see "Newer minor versions"). Ids are plain numbers in the JSON (`"id": 12`), unique within one document, never reused.

Saving writes a temporary file next to the target, keeps the previous file as `<name>.ldg.bak`, then renames the new file into place. A save killed at any point leaves an openable file.

## Versions

- `format_version`: the version of the layout this file was written in.
- `minimum_reader_version`: the oldest app version that can read it. An app whose own version is lower **refuses** the file ("needs a newer version"); it never opens it read-only.
- Version 4 (P9-S3, S4): `minimum_reader_version` is 4 only when the document shows a picture or has a `ref` or `note` run, a `contents`, `section_break` or `shape` block; a file without pictures stays readable by version 3 apps.
- Version 12 (P18-S2): `review` in `document.json`, there only while changes are tracked or wait for an answer: `on`, and what is needed to get the text and figures from before the changes back (`head`, `blocks`, `tables`, `cells`, `rest`). Blocks and tables always hold the current state; `media/` and `links` also keep what only the earlier state shows. `minimum_reader_version` is 12 when `review` is there.
- Version 11 (P18-S1): `comments` in `document.json` (number to `{author, created, text, replies, resolved, cell}`) and `comment` on a text run's style. `minimum_reader_version` is 11 only when the document has a comment.
- Version 10 (P12-S3): `sources` in `document.json` (table id to `{path, sheet, range, key, follow_rows, on_open, refreshed}`: the file its numbers are refreshed from; `key` is the label column). Older apps open the file and keep the links without showing them.
- Version 9 (P11-S10): a table may have no block (a data table); `tab_order` and `tab_colors` in `document.json` order and colour the data view's tabs.
- Version 8 (P11-S9): `unprinted` in `document.json` (ids of tables left out of the page and print). Older apps print them.
- Version 7 (P11-S8): `filters` in `document.json` (table id to column conditions and `print_all`). Older apps show and print every row.
- Version 6 (P11-S7): `rules` in `document.json` (conditional formatting: a stored range, a test, text and fill colour). Older apps open the file and keep the rules without showing them.
- Version 5 (P11-S6): named ranges (`names` in `document.json`: name to stored reference), `$` marks (`[$r12$c4]`) and whole columns (row id 0, `[t3!r0c4:r0c5]`). `minimum_reader_version` is 5 only when the document has a name or such a reference.
- `app`: `ledger <version>`, for support only.

| Version | Change | Opening an older file |
| --- | --- | --- |
| 1 | First format. Formulas stored as A1 text. | Formulas are converted to id references on open (`formula::convert_document_a1`). |
| 2 | Formulas store references by id: `[t3!r12c4:r15c4]`. Charts: `table`, `rows`, `cols`, free-text `kind`. | None needed. |
| 3 | Charts read a range by corner ids (`range`), typed `kind`, titles, legend. | Format 2 charts load through the `Legacy` shape in `chart.rs`. |

Optional fields with a default (listed below) were added without a version bump: an older file simply lacks them and a newer reader uses the default. A field may be added this way only if the default means "as before". Anything else (a new required field, a changed meaning, a new block type) needs a new `format_version`, a migration step in `MIGRATIONS` (`ledger-io/src/lib.rs`) if old files need rewriting, a raised `minimum_reader_version` if older apps would misread it, and a new fixture `tests/fixtures/v<N>/` (`cargo test -p ledger-io --test fixtures regenerate -- --ignored`).

### Newer minor versions

A file with `format_version` above this build's but `minimum_reader_version` not above it is readable. It opens editable. Everything this build does not know is kept and written back on save: extra JSON fields (at the top of a file, and inside blocks, columns, cells and merges, found by their `id` or `row` and `col`), extra manifest fields, and extra files in the zip. The file keeps its higher `format_version`. A save without the kept extras over such a file is refused (`WouldOverwriteNewer`). Fields inside other array elements (for example a rows list) are not kept.

## `manifest.json`

| Field | Type | Since |
| --- | --- | --- |
| `format_version` | number | 1 |
| `minimum_reader_version` | number | 1 |
| `app` | string | 1 |

## `document.json`

| Field | Type | Notes | Since |
| --- | --- | --- | --- |
| `meta.title` | string | document title | 1 |
| `meta.report_date` | `YYYY-MM-DD` | the report's as-at date, the `{date}` field (P9-S6, optional) | 3 |
| `meta.display_unit` | string | display unit of tables without their own (P9-S8, optional) | 3 |
| `page.paper` | `"a4"` or `"letter"` | | 1 |
| `page.landscape` | bool | | 1 |
| `page.margins` | `{top_mm, right_mm, bottom_mm, left_mm}` numbers | | 1 |
| `page.running` | `{header, footer, page_numbers, first_page_different}` | all optional, default empty or false; header and footer are text | 1, added P4-S3 (optional) |
| `page.running` (P9-S6) | `header_center`, `header_right`, `footer_center`, `footer_right` (text with the fields `{title}`, `{date}`, `{page}`, `{pages}`, which also work in `header` and `footer`), `logo` (a picture name in `media/`), `numbers` (`"arabic"`, `"lower_roman"`, `"upper_roman"`) | optional | 3 |
| `page.watermark` | string | text across every page, such as DRAFT (P9-S6, optional) | 3 |
| `blocks` | array of block | in document order | 1 |
| `ids.next` | number | the next unused id | 1 |
| `styles` | `{paragraph, character}` | named styles; omitted while they are the built-in ones (P9-S1, optional) | 3 |
| `links` | object: number (as a string) -> `{"web": "https://…"}`, `{"file": "C:\\path"}` or `{"heading": block id}` | hyperlink targets named by text runs; only used ones are written (P9-S11, optional) | 3 |

`language` (P16-S2, optional, no version bump): the spell check language, `"en-US"` or `"none"`; absent means `"en-GB"`.

### Block

Common: `id` (number). The rest depends on `type`:

| `type` | Fields | Since |
| --- | --- | --- |
| `paragraph` | `para` | 1 |
| `heading` | `level` (1 to 3), `para` | 1 |
| `table` | `table` (table id; the table is in `tables/`) | 1 |
| `chart` | `chart` (chart id) | 2 |
| `columns` | `left`, `right`: chart id, picture (an `image` object, below) or `null`, side by side | 3 (P5-S2); pictures 4 |
| `image` | `image`: `{media, width_pct, align, alt}`: `media` names the file in `media/`, `width_pct` 5 to 100 (default 100) of the text width, `align` as for paragraphs (default `"center"`), `alt` description for screen readers | 4 (P9-S3) |
| `page_break` | none | 1 |
| `section_break` | `page` (a page setup as `page` above, for the pages after it), optional `restart_at` (page number) | 4 (P9-S6) |
| `contents` | `contents`: `"headings"` (table of contents, headings 1-3), `"tables"` or `"figures"` (lists of captions); the lines and pages are worked out when laid out | 4 (P9-S5) |
| `shape` | `shape`: `{kind, width_pct, height_mm, fill, outline, text, align}`: `kind` `"rectangle"`, `"rounded"`, `"line"`, `"arrow"` or `"callout"`; `width_pct` 5 to 100 (default 100); `height_mm` of a box (default 20); `fill`, `outline` hex, omitted for none; `text` optional; `align` as for paragraphs (default `"center"`) | 4 (P9-S11) |

`para`: `{runs, align, style, list, caption, placeholder}`. `placeholder` (P9-S9, optional): a template prompt, shown greyed while the paragraph has no text. `format` (P9-S10, optional): `{line_pct, before_pt, after_pt, indent_mm, first_mm, shading, border}`, each optional. A text run's `style` may also hold `font` (`"serif"`, `"sans"`), `half_pt`, `color`, `highlight` (hex), `strike`, `script` (`"super"`, `"sub"`) (P9-S10), and `link` (P9-S11): a key of `links`. `caption` (P9-S4, optional): `"table"` or `"figure"`; the paragraph shows "Table n: " or "Figure n: " before its text, numbered in document order (numbers are not stored). `style` (P9-S1, optional): a paragraph style name such as `"Title"`; omitted for Normal; headings ignore it. `list` (P9-S2, optional): `{kind: "bullet" | "number", level: 0-3, start: "restart" | "continue"}` (`start` omitted for automatic: count on from the item right above, else from 1). Numbers are not stored; they are worked out from the order of the items. `align`: `"left"` (default), `"center"`, `"right"`, `"justify"`. A run has `type`:

| `type` | Fields |
| --- | --- |
| `text` | `text`; optional `bold`, `italic`, `underline` (bool, omitted when false); optional `char_style`: `"Strong"` or `"Emphasis"` (P9-S1). U+2028 in `text` is a soft line break (Shift+Enter) |
| `field` | `table`, `row`, `col`: a live value from a cell (added P3-S4) |
| `note` | `text`: a footnote; its number shows in the text, its words at the page foot. Format 4 (P9-S5) |
| `ref` | `block`: a heading or caption paragraph; optional `page` (true: the page it is on, else its label such as "Table 2" or the heading's text). A deleted target shows "[reference missing]". Format 4 (P9-S4) |

### `styles`

`paragraph`: style name -> `{font, size_pt, color, bold, italic, space_before_pt, space_after_pt, indent_mm, first_line_mm, keep_with_next, align}`; `font` is `"serif"` (Libertinus Serif) or `"sans"` (Source Sans 3), `color` six hex digits, `align` optional. `character`: `"Strong"` or `"Emphasis"` -> `{bold, italic, color}` (`color` optional).

## `tables/<id>.json`

| Field | Type | Notes | Since |
| --- | --- | --- | --- |
| `id`, `name` | number, string | name unique in the document, letters, digits, `_`, starts with a letter | 1 |
| `kind` | `"presentation"` or `"computational"` | | 1 |
| `rows` | array of row ids | display order | 1 |
| `columns` | array of column | display order | 1 |
| `header_rows` | number | repeated on every page | 1 |
| `style` | table style | optional | 1, added P2-S3 |
| `merges` | array of `{row, col, span}` | merged header cells; omitted when empty | 1, added P2-S3 |
| `cells` | array of cell | only non-blank cells | 1 |

Column: `id`; optional `weight` (relative width, number; absent = fit to content), `format` (number format code), `align` (`"left"`, `"center"`, `"right"`; absent = automatic).

Table style (all optional): `font_pt`, `borders` (`"grid"` default, `"rows"`, `"outline"`, `"none"`), `shading` (`"header"` default, `"none"`, `"banded"`), `unit` (caption text), `total_row`, `total_col`, `footing` (bool, P9-S8), `display_unit` (`"thousand"`, `"million"`, `"lakh"`, `"crore"`, `"absolute"`; absent = the document's, P9-S8). Added P2-S3; totals added after P5-S2.

Cell: `row`, `col` (ids), `input`, optional `format`, optional `roll_clear` (`true`: an input emptied by File > New period, P9-S7; absent = false), optional `check` (`true`: a check cell that must be zero, P9-S8), optional `fill` (hex) and `borders` (`{top, bottom, left, right}`, each optional `{style, eighths, color}`: `style` `"solid"` (default), `"dashed"`, `"dotted"`, `"double"`; `eighths` the width in eighths of a point; `color` hex) over the table's shading and borders (P9-S12). `input` is `{"type": ..., "value": ...}` with type `blank`, `number` (f64), `text`, `bool`, `date` (`YYYY-MM-DD`) or `formula` (text starting with `=`, references by id, format 2 on). Calculated values are never stored.

## `charts/<id>.json`

| Field | Type | Notes | Since |
| --- | --- | --- | --- |
| `id`, `title` | | | 2 |
| `kind` | `"column"`, `"bar"`, `"line"`, `"pie"`, `"combo"` | | 2 (typed from 3) |
| `range` | `{table, top, bottom, left, right}` | corner ids | 3 |
| `skip_rows`, `skip_cols` | arrays of ids | left out of the range | 3, optional |
| `x_title`, `y_title` | string | | 3, optional |
| `legend` | `"bottom"` (default), `"right"`, `"none"` | | 3, optional |
| `data_labels` | bool | | 3, optional |
| `line_series`, `dashed_series` | arrays of column ids | combo charts | 3, optional |
| `axis_format` | string | value axis number format | 3, optional |
| `stacked`, `secondary_axis` | bool | | 3, optional |
| `limit` | `{value, label}` | reference line | 3, optional |
| `width_pct` | number 20 to 100 | default 100 | 3, optional |

Format 2 charts were `{id, title, kind, table, rows, cols}`; they still load.
