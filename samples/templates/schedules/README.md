# Schedules templates

Five one-page schedule templates (MIT-0, see `LICENSE`). They are also the File > New > Built-in >
Schedules tiles. Each has one table with a repeating row, grouped by month. The `.kern` files are
written by `cargo run -p kernpage-core --example make_schedule_templates -- samples/templates/schedules`.

| File | Page | Teacher columns | Style |
|---|---|---|---|
| `teacher-schedule-2.kern` | landscape Letter | 2 | poster: drawn banner, cream title plate, pills, month badges (turned, All Caps), dot leaders |
| `teacher-schedule-1.kern` | landscape Letter | 1 | same, wider lesson column |
| `teacher-schedule-3.kern` | landscape Letter | 3 | same, narrower lesson column, smaller text |
| `teacher-schedule-portrait-1.kern` | portrait Letter | 1 | poster style as a list |
| `teaching-schedule-starter.kern` | portrait Letter | 2 | plain: title, month headings, lesson with scripture underneath |

Fonts: Lilita One, Fredoka and Caprasimo (bundled with KernPage, `assets/fonts`) in the poster
templates; Arial in the starter.

## Fields

Every template uses these data columns (CSV, header row first). Columns a template does not use are
ignored; a name that is not a column stays visible as `«name»`.

| Field | Used by |
|---|---|
| `schedule_title` | all (title) |
| `month_label` | all (group column; poster templates show it turned, in capitals) |
| `date_label` | all (DATE column) |
| `lesson_title` | all (LESSON column) |
| `footnote_mark` | all (after the lesson title, for example a star) |
| `scripture` | starter (under the lesson title) |
| `legend_line` | all (footer, for example "★ Christmas lesson") |
| `teacher_1`, `teacher_1_header` | all (name; column heading) |
| `teacher_2`, `teacher_2_header` | 2- and 3-teacher posters, starter |
| `teacher_3`, `teacher_3_header` | 3-teacher poster |

Ministrative also writes `date_iso`, `month_iso`, `weekday`, `lesson_number`, `series`, `notes`,
`teacher_count` and `teacher_N_all`, `_full`, `_lesson`, `_name`; the templates do not need them.

## Fill

```
kernpage.exe fill teacher-schedule-2.kern --data schedule.csv --out filled.kern --pdf filled.pdf
```

`samples/data/schedule-generic-sample.csv` (13 Sundays, invented names) fills every template.
Data arrives in mixed case; the poster templates show names, lessons, dates and months in capitals
with the All Caps text effect. `kernpage fields <template.kern>` lists the fields a template uses.
All 13 rows fit one page; more rows continue on extra pages.
