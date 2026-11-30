# Contributing to KernPage

Thank you for helping. Please read this short page first.

## Licence of contributions
KernPage is licensed under the GNU General Public License, version 3 only (GPL-3.0-only); see [LICENSE](LICENSE). Contributions are accepted under the GPL-3.0 **and** the [Contributor Licence Agreement](CLA.md) (CLA). You keep the copyright in your work. The CLA also lets the project owner offer KernPage under other terms, such as a commercial licence, while promising the contribution stays available under the GPL-3.0.

The first time you open a pull request, the CLA Assistant check on the pull request asks you to sign the CLA with your GitHub account. You sign once. A pull request cannot be merged until the check passes.

## Sign your commits (Developer Certificate of Origin)
Besides the CLA, we keep the Developer Certificate of Origin sign-off as a record of where each change came from. Sign off each commit with `git commit -s`. This adds a `Signed-off-by` line with your name and email and means you agree to the Developer Certificate of Origin, the text of which is at https://developercertificate.org/.

## AI coding assistants and the task list
The repository includes configuration files for AI coding assistants (`.claude/`, `.codex/`, `.cursor/`, `.agents/`, and the `AGENTS.md` and `CLAUDE.md` files). They tell an assistant to use `bd` (the beads issue tracker) when it is installed. You do not need `bd` or any assistant to contribute.

The public task list is `.beads/issues.jsonl`. To load it into a local `bd` database, install `bd`, then from the repository root run:

```
bd init --prefix pw
bd import .beads/issues.jsonl
```

`bd import` creates new issues and updates existing ones from the file, so it is safe to run again after pulling a newer list.

## Research rules (important)
- Study Publisher only through its public automation interface, what it shows on screen and files you made yourself. Never look inside Microsoft program code, and never paste or translate code from one.
- Do not copy Microsoft's icons, artwork, templates, clip art, help text, dialog text, screenshots or colour-scheme names. Write feature names and descriptions in your own words (plain command names like "Bold" are fine).
- Learn about the `.pub` format only from files you created yourself and from Microsoft's published Open Specifications (for example [MS-CFB] and [MS-ODRAW]). Do not use `.pub` files you do not have the right to share.
- Do not add code or data from other projects unless its licence is compatible with the GPL-3.0 (and, because the project owner may also offer commercial licences, is permissive such as MIT, Apache-2.0 or BSD; never GPL, LGPL or AGPL code), and record it in THIRD_PARTY_NOTICES.
- Do not add network calls, telemetry or crash reporting without discussing it first (see PRIVACY.md).
- AI tools: you are responsible for what you submit. Do not submit AI output you cannot show is yours to license, and say in the pull request if AI wrote a significant part.

## Names and trademarks
Use KernPage's own feature names (for example Data tab, Contact Details, Check Publication); see FEATURES.md "Names in KernPage" ([docs/FEATURES.md](docs/FEATURES.md#names-in-kernpage)).

"Microsoft", "Office" and "Publisher" are Microsoft trademarks, used only to name the file format. Do not use them in names, icons or logos.

## Practicalities
Run the tests for the area you changed (`cargo test -p <crate>`); the full suite must pass before a release. Security problems go to SECURITY.md, not to public issues.

## Building from source
Windows is the main platform. You need Rust (the project builds with the GNU toolchain, `x86_64-pc-windows-gnu`, and MSYS2 UCRT64 gcc on the `PATH`). `rust-toolchain.toml` pins Rust 1.100.0 (run `rustup set default-host x86_64-pc-windows-gnu` once so rustup picks the GNU build); use `--locked` to build with the exact dependency versions in `Cargo.lock`.

```
cargo build --workspace --release
cargo test --workspace
cargo run --release -p kernpage -- samples/kern/showcase-newsletter.kern
cargo run --release -p kernpage-launcher
cargo run -p pubdump -- samples/hello.pub
cargo run -p pub2pdf -- samples/two-boxes.pub two-boxes.pdf
```

To build the installer, see [packaging/windows/INSTALLATION.md](packaging/windows/INSTALLATION.md). To regenerate the sample newsletter: `cargo run -p kernpage-core --example make_showcase -- showcase-newsletter.pub`, then open it in KernPage and Save As `.kern`.

## What's here
| Path | What it is |
|---|---|
| `crates/kernpage` | The desktop editor (egui): ribbon, canvas, File screen, dialogs |
| `crates/kernpage-core` | Editable document model, commands with undo/redo, and the save planner; no GUI code |
| `crates/kernpage-launcher` | KernPage Launcher: open KernPage and recent files, signed updates |
| `kernicons` (crates.io) | The icon set, a separate project (MIT OR Apache-2.0, published separately), used as an ordinary dependency from crates.io |
| `crates/kernpage-release` | Release tool that signs the update list (not shipped in the installer) |
| `crates/pub-format` | Reads `.pub` files (Publisher 2003 to 2021) |
| `crates/pub-write` | Writes changes back into `.pub` files |
| `crates/pub2pdf` | Converts a publication to PDF (library and command-line tool) |
| `crates/pubdump` | Command-line tool that prints what is inside a `.pub` file |
| `crates/metafile` | Reads WMF/EMF pictures from their public specifications |
| `docs/` | [Feature catalogue](docs/FEATURES.md), [format description](docs/spec/PUB-FORMAT-SPEC.md), [command-line fill](docs/spec/DATA-FILL.md), design and research notes, [release process](docs/RELEASING.md) |
| `packaging/windows/` | Windows installer (WiX MSI and Setup.exe) |
| `samples/` | Test and sample files (sources and licences in `samples/SOURCES.md`) |
| `tools/` | Small scripts used to study the format |

## Command-line use
Other programs can fill a template from a data file with `kernpage.exe fill`, and `kernpage.exe fields` lists a template's fields. See [docs/spec/DATA-FILL.md](docs/spec/DATA-FILL.md). KernPage's own format is described in [docs/spec/KERN-FORMAT.md](docs/spec/KERN-FORMAT.md).

## How this was built
The `.pub` format description in `docs/spec` is written in our own words, from files we created ourselves, from comparing the files Publisher writes after known edits made through its public automation interface, and from Microsoft's published Open Specifications (for example [MS-ODRAW]). The code is written from that description. We do not use Microsoft code, icons, artwork or templates. We check the files KernPage writes by opening them in Publisher 2021 on our own machines.

KernPage is an independent project. It is not affiliated with, endorsed by or sponsored by Microsoft. Microsoft, Publisher, Office and Windows are trademarks of the Microsoft group of companies.
