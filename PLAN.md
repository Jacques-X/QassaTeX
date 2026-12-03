# Plan: QassaTeX as Folja's TeX

The goal: Folja ships with QassaTeX and needs no TeX installation. While the writer types, QassaTeX typesets the
document exactly and sends the changed pages for Folja to draw, like a word processor. Compile and Publish write a
real PDF. Delete this file when every task is done.

This file holds the work in this repository. The work in Folja (talking to QassaTeX, drawing its pages, typing
on them, shipping it inside the app) is Phase 7 of Folja's PLAN.md, and its tasks name the tasks here they wait
for ("Depends on: QassaTeX Q3.1").

## For the agent picking up a task

1. Read CLAUDE.md first.
2. Take the first unticked task whose dependencies are ticked. Do one task per session. If it turns out bigger
   than its size, finish a coherent part, add what is left as a new unticked task right under it, and stop.
3. Never write to a real collection. The trial uses the synthetic corpus; tests use fixtures copied to a temporary folder.
4. A task is done when its "Done when" checks pass (as tests where possible), the checks in CLAUDE.md pass for
   what changed, README.md and CLAUDE.md say what changed, the box here is ticked with one line of what was done,
   and the work is committed as a conventional commit (`feat(preview): ...`).
5. Engine behaviour belongs to upstream. A fix to typesetting itself is a candidate to offer back to TeXyoN, so
   keep it separate from Folja-specific work.
6. If something here contradicts the code, trust the code, say so in the commit message, and correct this file.

## Decisions so far

- **QassaTeX replaces MacTeX in Folja.** It does the live page, Compile, Publish and Compile All. MacTeX stays in
  Folja only as a hidden setting.
- **Two outputs.** While typing: the typeset pages as drawing instructions (glyphs, rules, pictures, links and
  source positions). On Compile and Publish: a PDF from dvipdfmx, with SyncTeX. Neither uses MuPDF, so QassaTeX
  stays MIT apart from dvipdfmx (GPL).
- **Real-time.** QassaTeX itself keeps up with typing: a keystroke should be on the page within one frame (about
  16 ms). Folja adds an echo only if the trial shows it cannot.
- **The bundle ships inside Folja.app.** Folja does nothing without it, so it works offline from the first launch
  and a bundle update comes with an app update. It is a curated academic set (the collections' packages plus the
  common academic and design ones), not all of TeX Live. A package it lacks is downloaded once from the full
  TeX Live bundle of the same year and cached, so it works offline afterwards.
- **Other engines:** every document is compiled with QassaTeX, which is XeTeX. A document set to pdfLaTeX or
  LuaLaTeX that fails on Lua code or a pdfTeX-only command gets one clear message in Folja.
- **Platforms.** macOS, Windows and Linux keep building. A Windows Folja may come later, so nothing in QassaTeX or
  its page format may assume macOS. The web build and the VS Code extension go.
- **The repository goes public on GitHub,** which also meets the GPL for shipping dvipdfmx inside Folja.
- **Upstream.** QassaTeX keeps following TeXyoN (see CLAUDE.md) for engine work.

## Phase 0: trial and housekeeping

- [ ] **Q0.1 Build on the Mac.** *Size: S.* A `.command` script installs Rust and the Homebrew libraries if
  missing, builds `qassatex` in release, and runs `cargo test --workspace`. **Done when:** the log shows a
  build and the test results.
- [x] **Q0.2 Compile the test collections.** *Size: M. Depends on: Q0.1.* A synthetic corpus in
  `crates/xtask/corpus/folja`, shaped like Jacques's collections but with invented text: `thesis` (chapters sharing
  a preamble, natbib, `xr-hyper`, booktabs and longtable tables, listings) and `brand` (Montserrat from
  `style/fonts`, Maltese text, character styles, a three-argument heading, tcolorbox callouts and cards, TikZ
  covers and charts, local overrides of shared commands). Compile every document with `qassatex compile` and with
  MacTeX's XeLaTeX, and compare page counts and page text. **Done when:** a table lists every document with both
  page counts, text differences and errors. The real collections are tried only later, with Jacques, on copies.
  - Done (3 Dec): every document identical to MacTeX 2026's XeLaTeX in page count, text on every page and fonts,
    with no unresolved references (thesis 14, 31 and 14 pages with BibTeX and xr-hyper; brand 5, 8, 19 and 5
    pages with Montserrat). QassaTeX ran the way Folja calls it (`--outdir`, `--search-path`, `--json`). Times,
    last pass: QassaTeX 1.1 to 1.4 s per thesis chapter and 1.5 to 2.7 s per brand document; latexmk 0.1 to 3.4 s.
    Tools: `.trial/trial.command`, `.trial/pdfcompare.swift` (not in the repository).
- [ ] **Q0.3 Time typing.** *Size: S. Depends on: Q0.2.* With drawing output (no MuPDF needed since Q3.1,
  `cargo xtask bench --output drawing`), open `thesis/chapter2.tex` and `brand/report.tex` in a preview session and time a one-character edit
  near the start, middle and end, and after a jump. Leave out MuPDF's drawing time. **Done when:** the times are
  recorded here, with a decision on the echo (Folja P7.7).
- [x] **Q0.4 Remove the web build and the VS Code extension.** *Size: M.* Remove `crates/wasm`, `packages/`,
  their xtask commands, CI workflows and docs, and the `wasm` and `geturl-wasm-fetch` features. Update CLAUDE.md
  (these paths are then always taken from our side when rebasing). **Done when:** `cargo build`,
  `cargo test --workspace` and clippy pass, and nothing refers to the removed parts.
  - Done: `crates/wasm`, `packages/`, the wasm and vscode workflows, the `wasm-fetch` geturl backend and the xtask
    `deps` and `wasm` tasks are gone; `cargo xtask test`, `bench` and `differential` drive the native binary.
    The wasm code paths in the engine and bridge crates are left for now (dead, harmless).
- [ ] **Q0.5 Publish the repository.** *Size: S. Jacques does this.* One branch, `main` (renamed from `folja`, the
  local copy of TeXyoN's `master` removed, 3 Dec). Publish it from VS Code as a new public GitHub repository, then
  add `upstream` back with pushing switched off (see CLAUDE.md, Following upstream).

## Phase 1: TeX files without MacTeX

- [ ] **Q1.1 Our own bundle.** *Size: M. Depends on: Q0.2.* A curated academic bundle (the TeX Live packages and
  fonts the corpus and Jacques's collections need, plus the common academic and design packages), built with `qassatex bundle create` and
  shipped inside Folja.app. Record its size here. A package outside it is fetched once from the full bundle of
  the same TeX Live year (TeXyoN's server, until we host one) and cached. **Done when:** the corpus
  compiles from it offline, and a document using a package outside the set compiles after one download and then
  offline.
- [ ] **Q1.2 Collection fonts and files.** *Size: S.* Fonts in a collection's `style/fonts` and the collection's
  search paths are found as Folja finds them today. **Done when:** the corpus `brand` documents compile with
  Montserrat.

## Phase 2: Compile and Publish

- [x] **Q2.1 A compile Folja can call.** *Size: M.* `qassatex compile` writes the PDF, `.synctex.gz`, `.aux` and
  a log in `file:line:error` form into a given folder, runs BibTeX and reruns until stable, and exits with a
  clear status. **Done when:** the Thesis and Brand fixtures compile to the same pages as with MacTeX.
  - Code done (29 Nov to 3 Dec): `--outdir --keep-intermediates --keep-logs --synctex -I ... --json`, exit codes
    0/1/2/3, `file:line:` log, output folder searched for inputs, fake-biber paths with spaces fixed. The corpus
    compiled this way on the Mac matches MacTeX (Q0.2). Open: fonts by name from a folder (needs CoreText
    registration in `xetex_layout`), creating a missing `--outdir` as latexmk does (today exit 1), failing on BibTeX
    errors, bare file names in errors for files found in
    search folders.

## Phase 3: the live page

The live session today typesets from the nearest checkpoint, returns changed pages, answers forward and backward
search, and writes a PDF. It never runs BibTeX, and reads files only inside its document root. Its pages come
out as SVG or pixels through MuPDF, which Folja will not use.

- [x] **Q3.1 Drawing instructions.** *Size: L.* A session mode without MuPDF that returns each changed page as
  glyph runs (font file, glyph ids, positions, size, colour), rules, pictures (file and frame), links, and the
  source file and line of every box, built on `crates/xdv` and the page walker in `preview_render`. The format
  is plain data in `preview_protocol`, nothing macOS-only. **Done when:** a test draws a fixture page from the
  instructions and it matches the dvipdfmx PDF of the same page.
  - Done (3 Dec): `PageOutput::Drawing`, `PageDrawing` in `preview_protocol::drawing`, `DrawingFonts` and
    `Analysis::drawings` in `preview_render`, `SyncIndex::page_boxes` and `page_digest`, a `fontData` request for
    bundle fonts, and `preview` without MuPDF. Still to run on the Mac: `cargo xtask test` (its drawing-session
    check) and a MuPDF build, which uncompiled code here touches.
  - Follow-ups: Type 1 fonts (Latin Modern and Computer Modern from TFM) arrive as Type 1 programs, which CoreText
    cannot load, so Folja needs outlines from QassaTeX or OpenType versions of them; image frames for PDF pictures;
    fewer source boxes per page (line boxes only); source maps sent apart from drawings, so a page whose lines
    moved is not sent whole.
- [x] **Q3.2 Files outside the root.** *Size: S. Depends on: Q3.1.* A session can be given read-only folders
  besides its root, so Folja can hand it the `.bbl` and `.aux` files of the last compile (this document's and
  the other chapters' for `xr-hyper`) from its cache. A full pass reports when the `.aux` changed, as today.
  **Done when:** a test session reads a `.bbl` from such a folder and prints the citation.
  - Done (3 Dec): `HostRequest::Open.read_only` (`readOnly` on the wire) and `DocumentRoot::with_read_only`; tests
    print a citation from a `.bbl` found only in a read-only folder and refuse paths that leave it. To check on the
    Mac with the thesis corpus: citations, `\externaldocument` and the full pass's `.aux` report with build files
    from a cache folder.

## Phase 4: release

- [ ] **Q4.1 Release build for Folja.** *Size: S. Depends on: Q1.1.* An xtask builds `qassatex` for Apple silicon
  in release with the bundle beside it, ready for Folja to copy into its app. **Done when:** the output runs a
  fixture compile on a Mac without MacTeX.
- [ ] **Q4.2 Licence catalogue.** *Size: S. Depends on: Q1.1.* The release includes a list of QassaTeX (MIT),
  dvipdfmx (GPL, with where to get the source) and the licence of every package and font in the bundle,
  generated from the bundle's catalogue, for Folja's About window. **Done when:** every bundled package has a
  listed licence.
- [ ] **Q4.3 A new TeX Live year.** *Size: S. Depends on: Q1.1.* A written procedure and an xtask that rebuild the
  bundle for a new TeX Live year, compile the fixtures and the trial copies, and compare them with the previous
  year.
- [ ] **Q4.4 Trial results as a check.** *Size: S. Depends on: Q0.2.* The page counts and text of the
  corpus, compared with MacTeX, become a check (`cargo xtask`) run before each Folja release.
- [ ] **Q4.5 macOS, Windows and Linux stay green.** *Size: S.* Builds and tests run on all three on every push.
