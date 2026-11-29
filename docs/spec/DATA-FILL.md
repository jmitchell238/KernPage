# Command-line fill (`kernpage fill`)

Beyond Publisher. Another program (Ministrative, for example) gives KernPage a template and a data
file and gets back a filled `.kern` file and, if asked, a PDF. No window opens.

## Command

```
kernpage.exe fill <template.kern> --data <file.csv> --out <result.kern> [--pdf <result.pdf>] [--open]
```

| Argument | Meaning |
|---|---|
| `<template.kern>` | The template (a KernPage file). |
| `--data` | The data file: CSV (RFC 4180) or tab-separated text. |
| `--out` | The filled publication, written as `.kern`. It opens in KernPage. |
| `--pdf` | Also write the filled publication as a PDF (the same export as File > Save as PDF). |
| `--open` | After writing, open `result.kern` in the normal editor window. Without it no window opens. |

Existing output files are replaced (the `.kern` is written through a temp file and checked, so a
failure leaves the old file alone). `kernpage.exe --version` prints `KernPage <version>` and exits 0.

## Exit codes

On any error one line goes to stderr and the exit code is non-zero. Warnings do not change the
exit code.

| Code | Meaning |
|---|---|
| 0 | Done (warnings may have been printed). |
| 1 | Bad arguments (missing template, `--data` or `--out`, unknown option, missing value). |
| 2 | Template not found, not readable, or not a valid `.kern` file. |
| 3 | Data file not found, not readable, has no header, or has no rows. |
| 4 | An output file (`--out` or `--pdf`) cannot be written. |

The exe is a Windows-subsystem program. It attaches to the parent's console when there is one, so
messages reach a console or a redirected pipe, and the exit code is always set.

## Data file

UTF-8 CSV, header row first, byte-order mark optional, CRLF or LF line endings; quoted values may
hold commas, quotes (doubled) and line breaks. A `.tsv`, `.tab` or tab-separated `.txt` file also
works. UTF-16 files with a byte-order mark are read too. Column names are matched to field names
exactly (case-sensitive).

## Template and fields

1. Literal `{{column}}` text anywhere (text boxes, table cells, master pages; spaces inside the
   braces are ignored) is converted to a data field first. Fields already in the template stay.
2. Then the same expansion as Finish > Create filled publication runs:
   - A table with a **repeat row** gets one row per data row. **group_by** columns join runs of
     equal values into one merged first-cell, with the group fill colours and the group rule as set
     in the template. Fields outside a repeat row take the values of the **first data row**.
   - When a repeating table grows past the bottom margin, the rest continues on **overflow pages**
     (copies of the page that carry the remaining rows).
3. A template **without a repeat row** produces one copy of all its pages per data row, like
   Finish > Create new publication.

The result has no data source and no repeat settings: every value is plain text.

## Unknown fields

A field whose name is not a column of the data file stays visible as `«name»`. One line per
unknown name (each name once) goes to stderr: `warning: unknown field "name"`. The exit code stays 0.

## Finding kernpage.exe

The installer writes `Software\Microsoft\Windows\CurrentVersion\App Paths\kernpage.exe` (default
value: full path of kernpage.exe) under HKCU for a per-user install and under HKLM for an
all-users install (`HKMU` in `packaging/windows/kernpage.wxs`). Read HKCU first, then HKLM.

## Version gate

Run `kernpage.exe --version` and compare the number with the first release that has `fill`
(**0.3.0**). Older versions treat `fill`
as a file name and open a window, so check the version before calling.

## Example: Ministrative schedule export

Columns written by Ministrative, then four columns per class (`<slug>` is the class name in lower
case with underscores, e.g. `childrens_church`, `adult_sunday_school`):

```
schedule_title,date_iso,date_label,month_label,month_iso,weekday,lesson_title,lesson_number,
scripture,series,notes,footnote_mark,
<slug>,<slug>_all,<slug>_full,<slug>_lesson
```

(one line in the file; the line break above is only for reading). Example header and row:

```
schedule_title,date_iso,date_label,month_label,month_iso,weekday,lesson_title,lesson_number,scripture,series,notes,footnote_mark,childrens_church,childrens_church_all,childrens_church_full,childrens_church_lesson,adult_sunday_school,adult_sunday_school_all,adult_sunday_school_full,adult_sunday_school_lesson
Sunday School Teacher Schedule,2026-12-06,Dec 6,December,2026-12,Sunday,In the Beginning,1,,Stories of Faith,,,Ruth,Ruth,Ruth Miller,In the Beginning,Brother Tom,Brother Tom,Brother Tom Miller,In the Beginning
```

A template puts `{{month_label}}` in a group column, `{{date_label}}` and `{{childrens_church}}` in the
repeat row, and `{{schedule_title}}` in a heading (taken from the first row).

## Listing fields

```
kernpage.exe fields <template.kern> [--json]
```

Lists the data fields a template uses, without filling it. Both real field runs (`«name»`) and
literal `{{name}}` text count, in text boxes, table cells and master pages. Each name appears once,
in first-seen order (page order, then object order, then text order). No window opens; the console
handling is the same as for `fill`. Available from **0.3.2**.

With `--json`, one line of UTF-8 on stdout:

```
{"fields":[{"name":"month_label","inRepeat":false},{"name":"date_label","inRepeat":true}],"repeatRows":1,"groupBy":["month_label"]}
```

`inRepeat` is true when the name occurs anywhere in a table row marked Repeat Row for Each Data
Row. `repeatRows` is the number of tables with such a row; `groupBy` lists the group columns those
tables use. Without `--json`: one line per field (`name`, then a tab and `(repeat)` when
`inRepeat`), then a summary line such as `2 fields, 1 repeat rows`.

Exit codes: 0 done, 1 bad arguments, 2 template not found, not readable or not a valid `.kern`
(one line on stderr).
