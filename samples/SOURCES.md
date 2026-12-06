# Sample files

This repository keeps a small core of Publisher `.pub` samples, enough for every reading and saving
code path to have a public test. The remaining samples (the other generated variants, such as the wider
Page Setup, table, list, master page, picture and script sets, and most of the local third-party
cache in `samples/external/`) are kept outside the repository. Tests that need one of
them print `skipped: <file> (set KERNPAGE_EXTRA_SAMPLES)` and pass when the files are absent.
Set the environment variable `KERNPAGE_EXTRA_SAMPLES` to a folder that mirrors `samples/` (for
example `gen/list-none.pub` inside it) and those tests run too; the full set is run before each
release (see `docs/RELEASING.md`). `samples/gen/manifest.json` still lists every generated sample,
including the ones that are not in this repository.

| File | Source | License |
|---|---|---|
| `tika-testPUBLISHER.pub` | Apache Tika test documents (`tika-parser-microsoft-module/src/test/resources/test-documents/testPUBLISHER.pub`) | Apache-2.0 |
| `lo-fdo59355-1.pub` | LibreOffice core (`writerperfect/qa/unit/data/draw/libmspub/pass/fdo59355-1.pub`), bug fdo#59355 | MPL-2.0 |

Licence texts for the two third-party files are in `samples/LICENSES/Apache-2.0.txt` and `samples/LICENSES/MPL-2.0.txt`.
Apache Tika is Copyright The Apache Software Foundation (Apache-2.0). 
The LibreOffice file is MPL-2.0 licensed test data from The Document Foundation; its source is the path above.
Samples made with Publisher contain only content created by the project; Microsoft's container structure is the file format.

Deliberately NOT included: LibreOffice `EDB-*.pub` files (Exploit-DB malicious samples).

## Controlled samples (made by the project owner in Publisher 2010, 2026-11-04)
| File | Content |
|---|---|
| `blank.pub` | empty Letter page |
| `hello.pub` | one text box at top-left: `Hello` |
| `two-boxes.pub` | two text boxes, each: `Hello` / **`HELLO BOLD`** |

## Generated samples (`samples/gen/`)
Made by `tools/make_samples.ps1`, which automates a locally installed Publisher 2010 (COM).
`manifest.json` records exactly what the script set (positions in points, fonts, sizes,
styles, alignment): it is the test oracle. The picture is `tools/assets/test-picture.png`,
an original image drawn by `tools/make_test_picture.py`. Bulletin text is original placeholder
content (hymn titles and scripture references only). Embedded file paths/usernames are
scrubbed after generation (see "Path scrub" below).

| File | Content |
|---|---|
| `apple-banana.pub` | "Apple" box created first (lower), "Banana" second (upper) |
| `formatting.pub` | fonts, sizes, bold/italic/underline, red text, centre/right/justify |
| `picture.pub` | one PNG picture |
| `bulletin.pub` | two-page church bulletin: title, picture, order of service, announcements, prayer list |
| `colors.pub` | text in black, red, green, blue, orange, gray |
| `shapes.pub` | filled+bordered rectangle, oval without line, 3 pt red line, outline-only rectangle |
| `table.pub` | 2 × 2 table with cells A1, B1, A2, B2 |
| `linked.pub` | one 30-paragraph story flowing through three linked text boxes (two on page 1, one on page 2) plus a standalone box |
| `group.pub` | a text box and a rectangle grouped together, plus an ungrouped text box |
| `wrap.pub` | a 20-paragraph story with a square-wrapped rectangle, a tight-wrapped oval and a no-wrap rectangle over it |

## Page Setup samples (`samples/gen/page-*.pub`, Publisher 2021, 2026-11-14)
Made by driving a real Publisher 2021 (COM, and for the "preset", "dialog" and Custom Margins cases the ribbon through keyboard automation): a copy of `samples/blank.pub` was opened, edited and `Save()`d (never `SaveAs`). Every file is a copy of one of the three bases; the save path in Contents header item 9 was replaced by a same-length `C:\sample\...` path and every file was byte-searched (ASCII and UTF-16) for the user name, the Windows profile folder and the application-data folder. `manifest.json` holds the page size, margins and object positions that Publisher 2021 itself reports when the shipped file is reopened (ground truth). Spec: section 4Q; UI: `docs/ui/PAGE-SETUP.md`.

| File | Content |
|---|---|
| `page-base.pub` | Letter portrait; Rect A (72,72,144x72), Text A (72,200,216x72), Rect Far (400,700,150x60); base of the page-setup cases |
| `page-base-2pages.pub` | page-base plus page 2 with Rect P2 (100,100,200x100) and Text P2 (100,300,300x60) |
| `page-a4-landscape-margins-2pages.pub` | 2-page base, A4 landscape (841.9x595.3 pt) and margins 54/36/72/90 pt |

## Table samples (`samples/gen/table-*.pub`, Publisher 2021, 2026-11-15)
Made by driving a real Publisher 2021 through COM (`Shapes.AddTable`, `Table.Rows/Columns.Add`, `.Delete`, `Shape.Delete`, `Cell.TextRange.Text`): a copy of `samples/blank.pub` (or of the previous case) was opened, edited and `Save()`d (never `SaveAs`). The save path in Contents header item 9 was replaced by a same-length `C:\sample\...` path and every file was byte-searched (ASCII and UTF-16, whole file and each stream) for the user name, the Windows profile folder and the application-data folder, with zero hits. Spec: section 4E.1; UI: `docs/ui/TABLES.md`. Sizes in points; "T" = table.

| File | Content |
|---|---|
| `table-3x3-text.pub` | T 3x3 at 72,72, 360 x 120 pt, cells A1..C3 |
| `table-empty.pub` | blank page re-saved by Publisher 2021 (the base of all table cases) |

## List samples (`samples/gen/list-*.pub`, Publisher 2021, 2026-11-21)
Made by driving a real Publisher 2021 through COM only (`TextRange.Paragraphs(i,1).ParagraphFormat.SetListType / ListNumberSeparator / ListNumberStart / ListIndent / ListBulletFontName / ListBulletFontSize / LeftIndent / FirstLineIndent / RightIndent`): `list-empty.pub` is `samples/blank.pub` opened and saved by Publisher 2021; every other file is a copy of it with one text box at 72,72 (300 x 300 pt) holding paragraphs "One", "Two", "Three" (more where noted), formatted and `Save()`d (never `SaveAs`). The save path in Contents header item 9 was replaced by a same-length `C:\sample\...` path and every file was byte-searched (ASCII and UTF-16LE, whole file and each stream, case-insensitive) for the user name, the Windows profile folder, the application-data folder and the temp folder, with zero hits. Spec: section 4R; UI: `docs/ui/BULLETS.md`. "p2" = second paragraph. Default bullet = Symbol U+00B7 at 10 pt; default separator `.`.

| File | Content |
|---|---|
| `list-bullet-default.pub` | default bullet on p2 only |
| `list-num-1dot.pub` | type 0 `1.` on the whole range |
| `list-num-types.pub` | 9 paragraphs, types 0,1,2,3,4,5,6,7,22 (default separator) |

## Page-number section samples (`samples/gen/sect-*.pub`, Publisher 2021, 2026-12-06)
Made by `tools/make_section_samples.ps1` (COM only): a copy of `blank.pub` with four pages and a page-number box on its master page, then `Document.Sections` (`Add`, `Delete`), `Section.PageNumberStart`, `ContinueNumbersFromPreviousSection` and `PageNumberFormat` set, `Save()`, reopened, read back (`Page.PageNumber`, `Field.Result`) and saved again for the reset and delete files (see spec section 4T.4). Used by the section reader and writer tests.

| File | What it holds |
|---|---|
| `sect-none.pub` | no section object (the base of the writer tests) |
| `sect-add3.pub` | a second section at page 3 |
| `sect-add3-start1.pub` | the same, section 2 starts at 1 |
| `sect-add3-roman.pub` | the same, section 2 in lower-case roman |
| `sect-start5.pub` | one section starting at 5 |
| `sect-fmt-ordinal.pub`, `-cardtext`, `-ordtext` | formats 5, 6 and 7 |
| `sect-start5-reset.pub` | start 5 saved, then set to 1 and saved again |
| `sect-roman-reset.pub` | format 2 saved, then set back to 0 and saved again |
| `sect-add3-deleted.pub` | the section at page 3 added, saved, deleted, saved |
| `sect-two-deleted-one.pub` | sections at pages 2 and 4 (format 4), the one at page 2 deleted |

## Path scrub
Publisher stores the path a file was saved to, which shows the Windows user name and folder names. `tools/scrub_paths.py` overwrites every path under a user folder (`<drive>:\Users\<name>\...`) in place with `C:\sample\` padded with underscores, keeping the file name, so file sizes and offsets do not change. Run `python tools/scrub_paths.py` after adding a sample saved on a real machine (with no arguments it checks every `.pub` under `samples/`; it never touches `tika-testPUBLISHER.pub` or `lo-fdo59355-1.pub`). A second run finds nothing.

## Master page samples (`samples/gen/master-*.pub`, Publisher 2021, 2026-11-25)
Made by driving a real Publisher 2021 through COM only (master text boxes, `Page.IgnoreMaster`, `TextRange.InsertPageNumber`, `Sections(1).PageNumberStart / PageNumberFormat`, `Sections.Add`), one change against `samples/blank.pub` or its 2-page version, then `Save()` (never `SaveAs`). The save path in Contents header item 9 was replaced by a same-length `C:\sample\...` path and every file was byte-searched (ASCII and UTF-16LE, case-insensitive) for the user name, the profile folder and the application-data folder, with zero hits. Spec: section 4T. Used by `crates/pub-format/tests/it/masters.rs`, `crates/pub2pdf/tests/it/pdf.rs`, `crates/kernpage-core/tests/it/save.rs` and the `masters` UI tests.

| File | Content |
|---|---|
| `master-pn-2p.pub` | master text box holding only a page-number field, 2 pages |
| `master-pn-section2-fmt.pub` | second section from page 2, start 1, lower Roman |

## Script samples (`samples/gen/script-*.pub`, Publisher 2021, 2026-11-22)
Made by driving a real Publisher 2021 through COM only: a copy of an empty publication got a text box holding `H2O x2 One`, individual characters were formatted through `TextRange.Characters(i, 1).Font` (`Superscript`, `Subscript`, `Size`), and the file was `Save()`d (see spec section 4S). No script in `tools/` generates them and they are not listed in `manifest.json`; the tests in `crates/pub-format/tests/it/script.rs`, `crates/pub-write/tests/it/script.rs` and `crates/kernpage-core/tests/it/script.rs` describe what each contains.

| File | Content |
|---|---|
| `script-plain.pub` | the text `H2O x2 One` with no superscript or subscript |
| `script-super.pub` | the same text with the `2` of `x2` set to superscript |

## Text inset samples (`samples/gen/tb-margins-*.pub`, `shape-margins-all.pub`, `table-margins-*.pub`, Publisher 2021, 2026-12-04)
Made by `tools/make_margin_samples.ps1` (COM only): a copy of `blank.pub` got one text box, rectangle or 1 x 1 table holding `Word`, margins set through `TextFrame.MarginLeft/Top/Right/Bottom` (table: `Cell.Margin*`), then `Save()`; each was reopened and the margins read back (see spec section 4U). Not listed in `manifest.json`.

| File | Content |
|---|---|
| `tb-margins-default.pub` | text box, untouched margins (0.04 in all round) |
| `tb-margins-all.pub` | L 0.1, T 0.2, R 0.3, B 0.4 in |
| `tb-margins-left.pub` | only the left margin changed to 0.1 in |
| `tb-margins-zero.pub` | all four margins 0 |
| `tb-margins-escher-defaults.pub` | L 0.1, T 0.05, R 0.1, B 0.05 in (equal to the Escher defaults) |
| `shape-margins-all.pub` | rectangle with text, same margins as `-all` |
| `table-margins-default.pub` | 1 x 1 table, untouched cell margins |
| `table-margins-all.pub` | 1 x 1 table, cell margins L 0.1, T 0.2, R 0.3, B 0.4 in |

## Vertical text alignment samples (`samples/gen/*-valign-*.pub`, Publisher 2021, 2026-12-04)
Made by `tools/make_valign_samples.ps1` (COM only): a copy of `blank.pub` got one 3 x 2 in text box, rectangle or 1 x 1 table holding `Word`, `TextFrame.VerticalTextAlignment` set (0 top, 1 center, 2 bottom), then `Save()`; each was reopened and the value read back (see spec section 4V). Not listed in `manifest.json`.

| File | Content |
|---|---|
| `tb-valign-default.pub` | text box, untouched (top) |
| `tb-valign-top.pub` | text box, top set explicitly |
| `tb-valign-back-to-top.pub` | text box set to bottom, saved, then set back to top, saved (the Contents item is removed again) |
| `tb-valign-center.pub` | text box, center |
| `tb-valign-bottom.pub` | text box, bottom |
| `shape-valign-default.pub` | rectangle with text, untouched |
| `shape-valign-bottom.pub` | rectangle with text, bottom |
| `table-valign-default.pub` | 1 x 1 table, untouched cell |
| `table-valign-bottom.pub` | 1 x 1 table, cell set to bottom (table cells are not read or written yet) |

## Drop cap samples (`samples/gen/dropcap-*.pub`, Publisher 2021, 2026-12-04)
Made by `tools/make_dropcap_samples.ps1` (COM only): a copy of `blank.pub` got one 4 x 2 in text box holding one paragraph of about 290 characters, `Paragraphs(1).DropCap` properties `Size`, `Span`, `LinesUp`, `FontName`, `FontBold`, `FontItalic`, `FontColor.RGB` (or `Clear()`) set, then `Save()`; each was reopened and the values read back (see spec section 4W). Not listed in `manifest.json`.

| File | Content |
|---|---|
| `dropcap-none.pub` | the paragraph, no drop cap |
| `dropcap-3lines.pub` | Size 3 |
| `dropcap-5lines.pub` | Size 5 |
| `dropcap-span3.pub` | Size 3, Span 3 (three letters) |
| `dropcap-raised.pub` | Size 3, LinesUp 2 |
| `dropcap-font.pub` | Size 3, Georgia, bold, italic |
| `dropcap-color.pub` | Size 3, colour RGB(192, 0, 0) |
| `dropcap-cleared.pub` | Size 3, then `Clear()` (leaves the font and colour items behind; no drop cap) |

## Character spacing samples (`samples/gen/spacing-*.pub`, Publisher 2021, 2026-12-04)
Made by `tools/make_spacing_samples.ps1` (COM only): a copy of `blank.pub` got one text box holding "Character spacing sample text", `TextRange.Font` properties `Tracking`, `TrackingPreset`, `Scaling`, `Kerning`, `AutomaticPairKerningThreshold` set on all of the text (or on "spacing" only), then `Save()`; each was reopened and the values read back (see spec section 4X). Not listed in `manifest.json`.

| File | Content |
|---|---|
| `spacing-none.pub` | the text, untouched |
| `spacing-very-tight.pub`, `-tight`, `-loose`, `-very-loose` | TrackingPreset 4, 3, 1, 0 (75 %, 87.5 %, 112.5 %, 125 %) |
| `spacing-track-130.pub`, `-track-80` | Tracking 130, 80 |
| `spacing-scale-150.pub`, `-scale-50` | Scaling 150, 50 |
| `spacing-kern-plus2.pub`, `-kern-minus1` | Kerning 2 pt, -1 pt |
| `spacing-autokern-8.pub` | AutomaticPairKerningThreshold 8 pt |
| `spacing-part-track-150.pub` | Tracking 150 on "spacing" only |
| `spacing-all.pub` | Tracking 120, Scaling 90, Kerning 1.5 |

## Page background samples (`samples/gen/bg-*.pub`, Publisher 2021, 2026-12-05)
Made by `tools/make_background_samples.ps1` (COM only): a copy of `blank.pub` got a page or master page background through `Page.Background` / `MasterPages(1).Background` (`Create()`, `Delete()`, `Fill.ForeColor`, `Fill.BackColor`, `Fill.Transparency`, `Fill.TwoColorGradient`, `Fill.Patterned`, `Fill.UserPicture`, `Fill.UserTextured`, and for the `bg-dup-*` files `Pages(1).Duplicate()`), then `Save()`; each was reopened and the fill read back (see spec section 4Y). The picture and texture are an original 4 x 4 pixel PNG drawn by the script (red, green, blue and white quarters). Paths are scrubbed. Not listed in `manifest.json`.

| File | What it holds |
|---|---|
| `bg-none.pub` | no background (the base of the writer tests) |
| `bg-solid-red.pub`, `bg-solid-blue.pub` | solid, RGB(255, 0, 0) and RGB(32, 112, 192) |
| `bg-solid-scheme.pub` | solid, `SchemeColor` 2 (accent 1) |
| `bg-solid-transp.pub` | solid green, `Transparency` 0.5 |
| `bg-gradient-horiz.pub` | two-colour gradient, style 1 (horizontal), variant 1, red to blue |
| `bg-gradient-vert.pub` | two-colour gradient, style 2 (vertical), variant 1, yellow to magenta |
| `bg-pattern.pub` | pattern 1 (5 %), black on white |
| `bg-picture.pub`, `bg-texture.pub` | the PNG, stretched and tiled |
| `bg-dup-solid.pub`, `bg-dup-picture.pub` | page 1 with a solid red background, or with the stretched picture, saved, then `Pages(1).Duplicate()` and saved again (the copy has its own background object and shape; spec 4Y.4) |
| `bg-master-solid.pub` | master page background (light yellow), page 1 has none |
| `bg-two-pages.pub` | page 1 red, page 2 blue |
| `bg-master-and-page.pub` | master light yellow, page 1 red, page 2 none |
| `bg-removed.pub` | red, then `Delete()`, then saved |
| `bg-control-rect.pub` | not a background: an ordinary page-sized red rectangle, for comparison |

## KernPage fixtures (`samples/kern/`)
Only the tests of the `.pub` reader and writer open `.pub` files. Every other test (UI, export,
rendering) uses these `.kern` documents, converted from the samples above with the same code the
app runs when it opens a `.pub`. Regenerate with
`cargo test -p kernpage-core --test it -- --ignored kern_fixtures::regenerate_kern_fixtures`
(sources missing from the repo are skipped).

`showcase-newsletter.kern` is an original, made-up newsletter used for the README pictures, built by KernPage itself (`cargo run -p kernpage-core --example make_showcase -- out.pub`, then Save As .kern). All names, places and dates are invented. Project-owned, same licence as the code.

The five Schedules templates in `templates/schedules/` (see its README; MIT-0) are the built-in File > New > Schedules templates, written by `cargo run -p kernpage-core --example make_schedule_templates -- samples/templates/schedules`. `samples/data/schedule-generic-sample.csv` is their data file: 13 Sundays (Dec 6 to Feb 28) with made-up first names and lesson titles, in the generic column layout Ministrative writes. Both are our own and invented; no picture is used; text uses the bundled open fonts Lilita One, Fredoka and Caprasimo (assets/fonts) and Arial. `samples/data/teacher-schedule-sample.csv` is the older class-slug layout.

The research samples this project was developed against are kept in a private archive; only the files that tests need are in this repository.

## Printer name scrub
The project-made `.pub` samples (`blank.pub`, `hello.pub`, `two-boxes.pub`, `gen/*.pub`) carried the name of the printer they were saved on, stored as UTF-16LE. `tools/scrub_printer_name.py` overwrites it in place with the neutral name `Sample Printer`, padded with spaces to the same length, so file sizes do not change. Run it again after adding a sample saved on a real machine, giving the printer name to remove as the first argument (`python tools/scrub_printer_name.py "<printer name>"`); it never touches `tika-testPUBLISHER.pub` or `lo-fdo59355-1.pub`.

## Path scrub
Publisher stores the path a file was saved to, which shows the Windows user name and folder names. `tools/scrub_paths.py` overwrites every path under a user folder (`<drive>:\Users\<name>\...`) in place with `C:\sample\` padded with underscores, keeping the file name, so file sizes and offsets do not change. Run `python tools/scrub_paths.py` after adding a sample saved on a real machine (with no arguments it checks every `.pub` under `samples/`; it never touches `tika-testPUBLISHER.pub` or `lo-fdo59355-1.pub`). A second run finds nothing.

## Master page samples (made by the project owner with Publisher 2021, 2026-11-28)
`masters/*.pub` are Publisher 2021's own output for one master page operation each (research `masters-2026-11-28`): `base-1p`, `base-3p` (the starting files), `m-add` (a second master), `m-add-box` (a text box on it), `m-apply` (page 2 uses it), `m-ignore-b` (page 2 ignores its master), `m-rename`, `m-del-used` and `m-del-a-used` (a master deleted), `m-rect-M` (a rectangle on a master). The master page tests in `pub-write` and `kernpage-core` compare the writer's output with them.
