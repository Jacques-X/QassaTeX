# CLAUDE.md

## Project goal

QassaTeX is a LaTeX engine built for live preview: XeTeX ported to Rust from Tectonic, kept resident between edits so a keystroke re-typesets only what it has to and redraws only the pages that changed. It is a fork of TeXyoN (github.com/texyon-org/texyon), made to be the preview engine of Folja, a native macOS LaTeX editor, which runs the native binary as a separate program. TeXyoN's web build and VS Code extension were removed.

Planned work is in `PLAN.md`.

## Following upstream

- QassaTeX is its own repository with one branch, `main`, published as `origin`. `upstream` is TeXyoN (https://github.com/texyon-org/texyon), added with pushing switched off: `git remote add upstream https://github.com/texyon-org/texyon.git` and `git remote set-url --push upstream DISABLED`. Keep changes small so upstream changes can still be brought in.
- To update: `git fetch upstream`, then `git merge upstream/master` into `main` (never rebase `main`, it is published), then `git submodule update --init`.
- Upstream still says TeXyoN, so a merge conflicts wherever upstream changed a line with the old name. Take upstream's change, rename it (TeXyoN and TeXyon to QassaTeX, Texyon to Qassatex, TEXYON to QASSATEX, texyon to qassatex), then run `cargo fmt --all`, since renamed imports sort differently.
- Upstream changes to the removed web build and VS Code extension (`crates/wasm`, `packages/`, the wasm and vscode workflows) are dropped when merging.
- Links to TeXyoN's own sites (github.com/texyon-org, bundles.texyon.org, the upstream crates on docs.rs and crates.io) and the copyright lines keep the old name.

`README.md` is the front door and should describe the project this way: what it does, current status, how to build and run it.

## Layering

- The engines (`engine_xetex`, `xetex_layout`, `engine_xdvipdfmx`, `pdf_io`, the `bridge_*` crates) typeset and nothing else. Upstream `xetex.web` is the source of truth for engine behaviour. The C oracle and passing goldens are only proxies, so when they disagree with WEB, fix toward WEB. `crates/engine_xetex/ARCHITECTURE.md` maps the engine.
- `live_preview` owns the preview: source staging, the resident engine driver, the pipeline, publication, diagnostics, pixels and SVG, PDF export and source navigation. `PreviewSession` is the one interface to it. Read-only folders (`DocumentRoot::with_read_only`) are read by the engine's source adapter after the root and before the bundle, canonicalized and confined like the root, and a file the session writes is never read back from them. Its core is portable, and only the `native` feature may assume an operating system.
- Hosts are thin: the `preview` command is the native host. A host supplies I/O, tuning and transport, and contains no preview logic. A feature one frontend needs goes into `live_preview`, so every frontend gets it.
- `qassatex compile` is the batch host Folja calls. Its exit status is part of the interface: 0 clean, 1 QassaTeX failure (an `Err`), 2 usage (clap), 3 TeX errors in the document (`ProcessingSession::document_has_errors`). Keep the log in file-line-error form with `--print-width` 10000 by default, and keep standard output for `--json` only (chatter goes to stderr then). The output folder is searched for inputs after the main file's folder, which is how other documents' `.aux` files are found.
- `preview_protocol` holds the message types, defined once for every host. `drawing` holds the instructions a host draws itself, and the session's `PageOutput` picks SVG, pixels or drawings.
- `preview_render` holds the renderer. The MuPDF backend is AGPL and stays behind an opt-in feature. Drawing instructions come from the same page plans as SVG and pixels (`drawing.rs`), never from a second XDV walk, and the `preview` command and drawing mode must keep building without MuPDF. Licensing and credits live in `THIRD_PARTY_NOTICES.md`, keep it current when adding vendored code.
- Build, test, benchmark and profiling tasks live in `crates/xtask` (`cargo xtask --help`), in Rust. No shell scripts or loose JS tools.

## Code style

- Type safety is key. When something can be built so the compiler catches future mistakes, prefer that over a shape that relies on remembering manual changes: newtypes for indices, ids and units (`FontId`, `StrNumber`, `Scaled`, `RequestSeq`) instead of bare integers, enums for codes and message kinds instead of numeric or string literals.
- No type hacks: no `unwrap`/`expect` outside tests, no lossy `as` casts where `try_from` fits, no `#[allow(...)]` to silence warnings, no stringly-typed state. Fix the typing at the root.
- `unsafe` only at FFI and allocation boundaries, each block with a `// SAFETY:` line (clippy denies undocumented ones).
- Errors are typed in libraries; `anyhow` only at the host and binary edge.
- Engine code: a function whose first parameter is one sub-state (`MemState`, `FontState`, `EqtbState`, ...) is a method on it. TeX procedures taking the whole `EngineState` stay free functions named as in tex.web, with no `_in` suffix.
- Comments only for a constraint or rationale the code cannot show, usually one line. No narration, no em dashes, no semicolons in comments. `missing_docs` is denied, so public items get a short doc line, nothing more.
- No debug knobs or leftovers in shipped code: no env-var switches, no ad hoc dumps or timing prints, no dead experiment paths.
- Tests must be able to fail: assert exact outputs, and check a new test catches the bug it is for.
- User-facing text (CLI output, errors) is short and clear. Spell the name QassaTeX in prose and UI, and `qassatex` for identifiers. No em dashes.

## Checks

- `cargo fmt --all` (stable rustfmt), `cargo clippy -p <crate> --all-targets --no-deps -- -D warnings`, `cargo test -p <crate>` for what changed.
- Engine behaviour changes: the upstream harness (`crates/engine_xetex/tests/upstream/run.py`). It takes minutes and loads the machine, so ask before running it.
- Preview changes: `cargo xtask test` and `cargo xtask differential`. A change to what the walker records or to `PagePlan` needs the drawing tests in `crates/preview_render/src/drawing/tests.rs`.
- Agent worktrees use their own target directory, never the main checkout's.

## Commits

- Short conventional commits, e.g. `fix(preview): keep the last frame on abort`. Summary line only, no body unless the why is not obvious.
- No AI references: no session links, no `Co-Authored-By`, no "generated with" lines.
