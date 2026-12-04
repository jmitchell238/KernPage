<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/teal/kernpage-wordmark-dark.png">
    <img src="brand/teal/kernpage-wordmark-light.png" alt="KernPage" width="420">
  </picture>
</h1>

<p align="center"><strong>Free, open-source desktop publishing for Windows: bulletins, newsletters, flyers, programs and posters.</strong></p>

<p align="center">
  <a href="https://github.com/jmitchell238/KernPage/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/jmitchell238/KernPage?label=version&color=0F766E"></a>
  <a href="https://github.com/jmitchell238/KernPage/actions/workflows/tests.yml"><img alt="Tests" src="https://github.com/jmitchell238/KernPage/actions/workflows/tests.yml/badge.svg?branch=main"></a>
  <img alt="Licence: GPL-3.0" src="https://img.shields.io/badge/licence-GPL--3.0-blue">
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0F766E">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-orange">
</p>

![KernPage editing a newsletter](docs/images/editor-light.png)

KernPage is free desktop publishing for Windows. Make newsletters, flyers, bulletins, schedules and
cards: place text, pictures, tables and shapes on the page, then print it or save it as a PDF.

KernPage also opens and saves Publisher (`.pub`) files, so your old bulletins and newsletters are not
stuck.

## Download

### [Download the latest KernPage installer](https://github.com/jmitchell238/KernPage/releases/latest)

Windows may show a "Windows protected your PC" (SmartScreen) warning, because the installer isn't
code-signed yet. Click **More info**, then **Run anyway**. Step-by-step help is in
[INSTALL.md](INSTALL.md).

Website: [238apps.com/kernpage](https://238apps.com/kernpage)

## Why KernPage?

- It is free. No subscription and no account.
- It works offline. You only go online if you choose to check for updates.
- It is made for churches, schools and small groups that can't afford, or don't need, paid
  publishing software.
- Your files stay on your computer. See [PRIVACY.md](PRIVACY.md).

## What you can do today

- Type and format text, with fonts, bullets, numbering and linked text boxes that flow from one to the next.
- Add pictures, tables, shapes and lines; move, resize, rotate, group and align them.
- Add, move and duplicate pages; set the page size and margins.
- Use master pages (headers, footers, page numbers) and text styles.
- Fill a schedule or other template from a spreadsheet file (CSV or tab-separated), one copy per row
  or a repeating table.
- Start from ready-made templates, such as a church bulletin and teacher schedules.
- Save a PDF, or print straight to your printer.
- Light, Dark or Follow Windows themes, with five accent colours.
- Open and save `.pub` files (Publisher 2003 to 2021) and KernPage's own `.kern` files.
- AutoRecover brings your work back after a crash.
- The KernPage Launcher opens recent files and installs signed updates.

**Not there yet:** spell check, text box margins and autofit, fill effects, Package for Printing, and
many ribbon commands that are shown greyed out. KernPage is early software, so check it fits your job
first. The full list is in [docs/FEATURES.md](docs/FEATURES.md), and the plan is in
[ROADMAP.md](ROADMAP.md).

| Dark theme | Page Setup |
|---|---|
| ![Dark theme](docs/images/editor-dark.png) | ![Page Setup dialog](docs/images/page-setup.png) |

The pictures show an invented sample newsletter; every name and date in it is made up.

## Works with Ministrative

[Ministrative](https://github.com/jmitchell238/Ministrative-releases) is a free app for churches. It
exports teaching schedules straight into KernPage templates.

## Questions, bugs, ideas

Read [SUPPORT.md](SUPPORT.md), or open an [issue](https://github.com/jmitchell238/KernPage/issues).
To keep KernPage up to date, see [UPDATING.md](UPDATING.md).

## Support the project

KernPage is free and always will be. If it helps you, you can say thanks at
[buymeacoffee.com/238apps](https://buymeacoffee.com/238apps). Reporting problems and sharing ideas
helps just as much.

## Project status

Early development: version 0.3.5 is released (see the [latest release](https://github.com/jmitchell238/KernPage/releases/latest) and [docs/release-notes/0.3.5.md](docs/release-notes/0.3.5.md)). See
[ROADMAP.md](ROADMAP.md) for what is done and what is next, and [docs/FEATURES.md](docs/FEATURES.md)
for the feature-by-feature list.

## For developers

Windows is the main platform. Build with Rust (GNU toolchain):

```
cargo build --workspace --release
cargo test --workspace
```

The full build steps, the map of the code and how this was built are in
[CONTRIBUTING.md](CONTRIBUTING.md). Contributions are welcome. Security reports: [SECURITY.md](SECURITY.md).
Logo and brand files: [brand/README.md](brand/README.md).

## Licence

KernPage is licensed under the [GNU General Public License, version 3 only](LICENSE) (GPL-3.0-only).
Versions up to and including 0.2.0 were released under MIT OR Apache-2.0 and remain available under
those terms at the [v0.2.0 tag](https://github.com/jmitchell238/KernPage/tree/v0.2.0). Contributions
are accepted under the GPL-3.0 and the [Contributor Licence Agreement](CLA.md). Third-party licences:
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The icons come from Kernicons, published separately
under MIT OR Apache-2.0.

"KernPage" and the KernPage logo are trademarks of James Mitchell. The GPL covers the code, not the name or
logo: a changed version must use a different name and logo. See [TRADEMARKS.md](TRADEMARKS.md).

KernPage is an independent project. It is not affiliated with, endorsed by or sponsored by Microsoft. Microsoft, Publisher, Office and Windows are trademarks of the Microsoft group of companies.
