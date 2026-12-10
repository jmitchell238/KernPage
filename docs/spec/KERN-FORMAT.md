# The KernPage file format (.kern)

`.kern` is KernPage's own document format. It is open: anyone may read or write it. This page
describes version 1.15 (1.0 plus the master page fields, the text style fields, the data fields the repeating table fields the poster text fields and the capitals and 270 degree text fields and the merged cell field and the vertical alignment field and the drop cap field and the character spacing fields and the page background fields and the page-number section formats and the ruler guide fields and the sheet layout field and the document properties field below). The reference implementation is `crates/kernpage-core/src/native.rs`.

## What a .kern file is

A `.kern` file is a ZIP file. It holds a few small files:

| Entry | Contents |
|---|---|
| `mimetype` | The text `application/vnd.kernpage.document+zip` (ASCII, no line ending). It is the first entry and is stored without compression, so a program can recognise a KernPage file by reading its first bytes (the ZIP signature, then the name `mimetype`, then this text). |
| `manifest.json` | Says what the file is, which version of the format it uses, and what a reader needs. Deflated. |
| `document.json` | The whole publication as one JSON file: pages, shapes, text, tables, linked text, master pages and page-number sections. Deflated. It is never split into several files. |
| `assets/images/<sha256>.<ext>` | One file per distinct picture, named by the SHA-256 hash of its bytes (lower-case hex) and an extension (`png`, `jpg`, or `bin` for anything else). A picture used several times is stored once. Stored without compression, because pictures are already compressed. |
| `previews/thumbnail.png` | Optional preview of page 1. It is a convenience for file browsers, never authoritative, and readers may ignore it. KernPage does not write one yet. |

Other entries may appear in later versions. A reader ignores entries it does not know.

## manifest.json

```json
{
  "format": "KERN",
  "format_version": "1.0",
  "minimum_reader_version": "1.0",
  "document_id": "00112233445566778899aabbccddeeff",
  "generator": { "application": "KernPage", "version": "0.1.2" },
  "document": "document.json",
  "preview": "previews/thumbnail.png",
  "required_features": [],
  "optional_features": []
}
```

- `format` is always `KERN`.
- `format_version` is `major.minor`. This page describes `1.6`. A file with no master pages, no text styles and no data is written as `1.0`; a file with master pages is written as `1.1` and lists the optional feature `master-pages`; a file with text styles is written as `1.2` and lists the optional feature `styles` (as well as `master-pages` when it has masters); a file with a data source or data fields is written as `1.3` and lists the optional feature `data-fields` (as well as the others it needs). a file with a table that repeats a row, or a table cell that spans rows, is written as `1.4` and lists the optional feature `data-tables` (as well as the others it needs). A file with a tab stop, a rotated text box or table cell, or a rounded rectangle is written as `1.5` and lists the optional feature `poster-text` (as well as the others it needs). A file with a run in All Caps or Small Caps is written as `1.6` and lists the optional feature `caps`; a file with text turned 270 degrees lists `rotate-270` (also `1.6`). Their `minimum_reader_version` stays `1.0`.
- `minimum_reader_version` is the oldest reader version that may open the file.
- `document_id` is a random 128-bit value (32 hex digits, or a UUID) made when a document is first
  saved. It stays the same across later saves of the same document.
- `generator` says which program wrote the file. It is information only; readers must not change
  how they read because of it.
- `document` names the document entry (`document.json`).
- `preview` names the thumbnail. Leave it out when there is none.
- `required_features` lists features a reader must understand to open the file correctly.
  `optional_features` lists features a reader may safely ignore.

Reader rules:

- Refuse a file whose `format_version` has a different major number, or whose
  `minimum_reader_version` is newer than the reader, with a clear message ("made by a newer
  KernPage").
- Refuse a file whose `required_features` names anything the reader does not know, and say which.
- Ignore unknown `optional_features`, unknown manifest fields, and unknown entries.
- A new minor version only adds things a reader can ignore. Anything else needs a new major number.

## document.json

The document is one JSON object. The top-level fields are:

- `name`: the title shown in the window.
- `pages`: the list of pages, each with its size, margins, shapes (drawn in order, the last one on
  top), the index of its master page, and whether it ignores the master.
- `default_line`: the default line colour, as `[red, green, blue]`.
- `stories`: linked text box chains.
- `masters`: master pages (shapes drawn behind the pages that use them). Each has `id` (one character: `A`, `B`, ...; a file without it gets letters in order), `name` (e.g. `Master Page A`), `description` (at most 40 characters), `two_page` (true: `left_shapes` is the left half and `shapes` the right half; the right half is drawn on pages 1, 3, ... and the left half on pages 2, 4, ...), `margins_emu` (left, right, top, bottom) and `shapes`. A page's `master` is the index into this list and `ignore_master` hides it on that page. These fields are new in 1.1 and a missing one takes a default.
- `sections`: page-number sections, each with `start_page` (1-based; the first is 1), `first_number` (the number its first page shows, or null to continue from the previous section; for the first section null means 1), `format` and `hide_first_page_hf`. `format` is `"Arabic"` (the default), `"UpperRoman"`, `"LowerRoman"`, `"UpperLetter"`, `"LowerLetter"`, `"Ordinal"` (1st, 2nd), `"CardinalText"` (One, Two), `"OrdinalText"` (First, Second) or `{"Other": n}` (a number kept from a `.pub` file that has no name here; shown as Arabic). A document with no sections list has one Arabic section from page 1. The last three named formats and `Other` are new in 1.12 (optional feature `page-sections`); a file that does not use them is not written as 1.12.
- `styles`: the named text styles (new in 1.2; written only when the list differs from the 36 built-in styles every publication starts with; a file without it has the built-in styles. A file is 1.2 with the feature `styles` when this list is written or some paragraph is in a style other than Normal). Each style has `id` (a number, stable while the document is open; 0 is Normal, which always exists and cannot be deleted), `name` (1 to 31 characters, no `;`, unique when compared without regard to case), `base` (the id of the style it follows, or null), `next` (the id of the style of the paragraph typed after it), `builtin` (true for the 36 built-in styles; their names are kept), and the properties the style sets itself, each null (or missing) meaning "follow the base": `font`, `size_pt`, `bold`, `italic`, `underline`, `color`, `align`, `before_pt`, `after_pt`, `line` (the same form as a paragraph's `spacing.line`), `left_pt`, `first_line_pt`, `right_pt`, and `list` (bullets or numbering, as in a paragraph). A style based on nothing sets every property. Resolving the chain from the style up through its bases, the nearest style that sets a property wins; a style that sets nothing at all has a 12 pt Calibri black, left aligned, 1.19 lines, no spacing or indents.
- Every paragraph (in text boxes, table cells, stories and masters) may have `style`: the id of its style (missing = 0, Normal; an id the file does not have is read as Normal). The runs and paragraph fields keep the concrete values the paragraph shows, so a reader that knows nothing of styles still draws the text right; a reader that knows styles lets a property that equals the style's value follow the style when the style changes, and keeps a property that differs as direct formatting.
- `data_source`: the data the data fields read (new in 1.3; missing = none). An object with `path` (the full path of the data file), `format` (`"csv"` comma-separated, RFC 4180, or `"tab"` tab-separated text), `columns` (the column names, in file order), `excluded` (the 0-based row numbers left out of copies, a sorted list), `embed_rows` (true: the rows are written into the file; default false) and `rows` (a list of rows, each a list of strings, one per column; written only when `embed_rows` is true). With `embed_rows` false the rows are not in the file: a reader reads them from `path` again, and when the file is not there the source stays with its columns and no rows, and each data field shows its code. `missing` (a boolean a reader recomputes) may be present and is ignored.
- A **data field** is a run whose text is the code `«name»` (U+00AB, the column name, U+00BB) with the extra key `data_field` set to the column name (new in 1.3). The run's `field` is not set. A reader that does not know data fields ignores the key and shows the code as ordinary text, which is why the feature is optional. A data field takes the value of the column `name` in the row being shown: with preview on or in a copy made from the data, the run shows the value, in the run's own formatting. A run whose text is not exactly its code is ordinary text, whatever `data_field` says.
- `table_repeats`: tables that repeat a row for each data row (new in 1.4; missing = none). Each entry has `shape` (the id of the table shape), `repeat_row` (the 0-based row that is repeated for each included data row, in file order; rows above it are headers and rows below it are footers and stay as they are; null = the table does not repeat), `group_by` (a column name or null: consecutive rows with the same value in that column form a group), `group_rule` (true: a rule in the table's line colour between groups) and `group_fills` (a list of `[red, green, blue]` colours used in turn for the groups). When the repeat row's cell in the first column holds a data field of the `group_by` column, the first column of a group is one cell spanning the group's rows. A reader that does not know the key shows the table as drawn, with the repeat row once. Expansion (one row per data row, merged first cells, fills, rules, and continuation on copies of the page when the table passes the bottom margin) is defined by `Document::filled_copy` in `crates/kernpage-core/src/repeat.rs`: the repeat row is cloned per row with the values as plain text; fields outside repeat rows take the values of the first included row; a group that fits on a page is not split between pages; a continuation page copies the page's master and holds only the header rows and the rest of the table, at the same position.
- Poster text fields (new in 1.5; all optional, a reader that does not know them shows the text horizontally, with default tab stops and square corners):
  - A paragraph (in a text box or a table cell) may have `tabs`: a list of stops, each `{pos_pt, align, leader}`. `pos_pt` is the distance from the left edge of the text area in points. `align` is `Left`, `Center`, `Right` or `Decimal`. `leader` is `None`, `Dots`, `Dashes`, `Line` or `Bullets` (or `{"Other": code}`). The leader fills the space from the end of the text before the tab to the stop, in the font and colour of the run.
  - A shape may have `text_direction` and a table cell may have `text_direction`: `Horizontal` (default), `Rotate90` (all text turned a quarter turn clockwise) or, new in 1.6 (optional feature `rotate-270`), `Rotate270` (a quarter turn the other way: lines run bottom to top, the first line at the left). A reader that does not know a value reads it as `Horizontal`. A `.pub` file cannot hold `Rotate270`.
- Capitals (new in 1.6; optional feature `caps`): a run may have `caps`: `All` (the text is shown in capitals) or `Small` (shown in capitals, the letters that were lower case at 0.8 of the size); missing = `None`. The stored text keeps its case. A reader that does not know it shows the text as stored. A data field in such a run shows its value in capitals too.
  - A rectangle shape may have `corner`: a number from 0 to 0.5, the corner radius as a fraction of the shorter side; missing = square corners. A new rounded rectangle starts at one sixth (`1/6`).
- A table cell may have `row_span` (new in 1.4; missing = 1): the number of rows the cell covers going down; 0 = the cell is covered by another cell (above it or to its left) and shows nothing. A table with such cells also has `merged` set on them.
- Merged cells (new in 1.7, optional feature `merged-cells`): a table cell may have `col_span` (missing = 1): the number of columns the cell covers going right; it counts only while `row_span` is not 0. A merged cell is the top left cell of a rectangle: it has `row_span` and `col_span` for the rectangle, holds the joined text, and every other cell of the rectangle has `row_span` 0 (and an empty paragraph); all of them have `merged` set. The rectangles of a table never overlap. A reader that does not know `col_span` draws the merged cell one column wide and hides the cells it covers.
- Vertical alignment (new in 1.8, optional feature `vertical-align`): a text box shape may have `vertical_align`: `Top` (default; missing = `Top`), `Center` or `Bottom`: where the block of text sits between the top and bottom text margins. A reader that does not know it, or a value it does not know, shows the text at the top.
- Drop caps (new in 1.9, optional feature `drop-cap`): a paragraph of a text box may have `drop_cap`, an object: `lines` (height of the cap in lines, 1 to 10), `raised` (lines the cap rises above the first line, 0 = dropped into the text; missing = 0), `letters` (how many characters make the cap, 1 to 15), `font` (a font name; missing or null = the paragraph's font), `bold` and `italic` (missing = false) and `color` (`{"Rgb":[r,g,b]}` or `{"Scheme":index}`; missing or null = the text colour). Missing `drop_cap` = no drop cap. A reader that does not know it shows the paragraph without one.
- Character spacing (new in 1.10, optional feature `char-spacing`): a run may have `spacing`, an object: `tracking_pct` (tracking in percent, 0.1 to 600; missing = 100), `scaling_pct` (horizontal scaling of the letters in percent, 1 to 600; missing = 100), `kerning_pt` (extra space after every character in points, -600 to 600; missing = 0) and `pair_kern_pt` (font pair kerning applies to text of at least this size in points; missing = 14). Tracking adds `(tracking_pct / 100 - 1)` times the font's average character width times the size to the advance of every character; kerning adds `kerning_pt` to it; scaling multiplies the width of each letter. A run with only default values has no `spacing` key, and a file with no such run is not written as 1.10. A reader that does not know it shows the text with normal spacing.
- Page backgrounds (new in 1.11, optional feature `page-background`): a page and a master page may have `background`, an object with a `type`: `solid` (`color`, and `transparency` from 0 to 1 when not 0), `gradient` (`fore`, `back` and `angle_deg`, missing = 0), `picture` (stretched over the page: `data`, the entry name of the picture, and `format`), `tiled` (the picture repeated at its natural size: `data`, `format`) or `pattern` (`fore`, `back` and `data`, the entry name of a one-bit bitmap whose 0 bits take `fore` and 1 bits take `back`). A colour is an object `{"rgb": [r, g, b], "scheme": n}`; `scheme` (0 to 7, missing = not taken from a colour scheme) names the colour-scheme slot the colour came from. A gradient with angle 0 runs from `fore` at the top to `back` at the bottom, and -90 runs from `fore` at the left to `back` at the right. A page's background replaces the one of its master; a page with none shows its master's. It is drawn under every shape, the master's shapes included, and the colour is blended with white paper when `transparency` is set. A reader that does not know it shows the page without a background; a file with no background is not written as 1.11.
- Page-number section formats (new in 1.12, optional feature `page-sections`): see `sections` above. Version 1.12 is written only when a section's `format` is `Ordinal`, `CardinalText`, `OrdinalText` or `Other`; an older reader cannot read such a section list, so it should refuse to show page numbers rather than guess. Sections themselves (Arabic and the four Roman and letter formats) have been in the file since 1.1.
- Ruler guides (new in 1.13, optional feature `ruler-guides`): a page and a master page may have `ruler_guides`, a list (missing = none) of `{"axis": "vertical" | "horizontal", "position_emu": n}`. A vertical guide is a line at `position_emu` from the left edge of the page, a horizontal one at `position_emu` from the top edge; positions run from 0 to the page width (vertical) or height (horizontal). The list is sorted: vertical guides first, each axis by position. Guides do not print. A reader that does not know the feature shows no guides. A two-page master has one list for both halves.
- Sheet layout (new in 1.14, optional feature `sheet-layout`): the document member `sheet_layout` holds `{fold, fit, margin_left, margin_top, gap_x, gap_y, columns, rows}` (lengths in EMU; `fold` is `null`, `"Side"`, `"Quarter"` or `{"Other": n}`; `fit` is `"Same"`, `"Larger"`, `"Smaller"` or `{"Other": n}`; `columns` x `rows` above 1 means several pages per sheet). It is written only when it differs from one page per sheet; version 1.14 is written exactly then. An older reader prints one page per sheet.
- Document properties (new in 1.15, optional feature `properties`): the document may have `properties`, an object (missing = none) of text fields `title`, `subject`, `author`, `manager`, `company`, `category`, `keywords` and `comments`; an empty or missing field is empty. Written as version 1.15 when any field is set. An older reader ignores the object. (1.14 belongs to another feature.)
- `next_id`: the next unused shape number.

Conventions used throughout:

- **Units.** Every length and position is in EMU: 914,400 to the inch, 12,700 to the point.
  Font sizes are in points. Rotation is in degrees, clockwise.
- **Origin and axes.** Positions are measured from the top-left corner of the page, x to the right
  and y downward.
- **Text.** Text is a list of paragraphs; a paragraph is a list of runs, each with its own font,
  size, style and colour. A run's text has no paragraph ending; a `\n` inside a run is a line break
  inside the paragraph. A position in a text is a pair (paragraph index, character offset in that
  paragraph), both counted from 0, counting characters (Unicode scalar values), not bytes. A
  page-number field is a one-character run of `#` marked with a `field`; a data field is a run of `«name»` marked with `data_field`.
- **Pictures.** A picture shape does not contain its bytes. Its `data` field is the entry name, for
  example `"assets/images/9f86d0...0a08.png"`, and the bytes are in that entry.

The field names follow the document model in `crates/kernpage-core/src/model.rs`, which is written
with serde. A field missing from the file gets a sensible default where one exists (an empty name,
black default line, no stories, no masters), and a field a reader does not know is ignored.

### Changing the model

Because the file is the serde form of the model, a careless change to the model changes the format.
Two tests guard this: one loads a committed version 1 file
(`crates/kernpage-core/tests/fixtures/v1-sample.kern`), and one fails if `document.json` for a fixed
sample document differs by a single byte (`v1-sample.document.json`). Any change to a field's name,
meaning or units, or removing a field, requires a new `format_version` (and this page updated);
the golden files are regenerated on purpose, never to quiet a failing test.

## Reading safely

A `.kern` file can come from anyone, so a reader must treat it as untrusted:

- Never extract entries to disk. Read what you need into memory.
- Refuse entry names that are empty, absolute, contain `..` or `.` parts, a backslash, a colon or a
  NUL, or are very long.
- Refuse two entries with the same name once case and slashes are normalised.
- Refuse encrypted entries and compression methods other than stored and deflate.
- Limit the number of entries (KernPage allows 4,096) and the total unpacked size (512 MiB, the same
  as the largest `.pub` file KernPage opens). Count the bytes actually unpacked; do not trust the
  sizes the ZIP headers declare.
- Every picture the JSON refers to must exist, and its SHA-256 must match its file name.
- Report damaged input as an error. Never crash.

## Writing

KernPage builds the whole file in memory and writes it to a temporary file in the destination's
folder. It reads that file back and checks it with the same reader, and only then renames it over
the destination, so a failed save leaves the old file untouched. The first save over an existing
file also keeps a `.bak` copy, as it does for `.pub` files. Files are written without timestamps,
so the same document and `document_id` always produce the same bytes.

## Compatibility promise

Every file written as version 1 will keep opening in future versions of KernPage.
