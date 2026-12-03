# QassaTeX

QassaTeX is a Rust implementation of XeTeX for live preview. It keeps a typesetting session running between edits and resumes from a checkpoint to update the affected pages.

It is being developed for Folja, a native macOS LaTeX editor that aims to feel like a word processor while keeping the `.tex` files as the source. Folja will run QassaTeX as a separate process and communicate over the protocol in [`crates/preview_protocol`](crates/preview_protocol).

QassaTeX is a fork of [TeXyoN](https://github.com/texyon-org/texyon) by Yendric, which in turn grew out of [Tectonic](https://github.com/tectonic-typesetting/tectonic). The engine work is TeXyoN's. This fork adds what Folja needs, and keeps following TeXyoN for engine work.

## Status

QassaTeX can compile LaTeX to PDF today. The live-preview command uses the optional MuPDF renderer and supports changed-page updates and forward and backward SyncTeX search. Folja integration and keystroke-to-screen timing are still pending.

In a local trial against MacTeX, all four documents in the synthetic branded collection matched on page count, extracted page text after whitespace normalization, and reported font names. The collection exercises Maltese text, Montserrat, TikZ and tcolorbox. QassaTeX compiled all three thesis chapters, but the MacTeX runs stopped because they could not find `example-image-a`. Thesis output parity is still unverified.

## Folja integration

The [plan](PLAN.md) is to ship QassaTeX and a curated TeX Live bundle inside Folja.app. The bundled packages will work offline from first launch. Additional packages will be fetched from the full bundle for the same TeX Live year and cached for offline use.

- **Live preview** will send drawing instructions for changed pages, including glyphs, rules, images, links and source positions. Folja will draw those pages without MuPDF.
- **Compile and Publish** will produce a PDF with SyncTeX using dvipdfmx.
- **Collection resources** will include project files and fonts under `style/fonts`.

QassaTeX is a native program for macOS, Windows and Linux.

## Building

Clone with submodules, since HarfBuzz is built from source. The engine links fontconfig, FreeType, Graphite2, ICU, libpng, OpenSSL and zlib.

On macOS, install Rust from [rustup.rs](https://rustup.rs), then:

```sh
brew install pkg-config fontconfig freetype graphite2 icu4c libpng openssl
export PKG_CONFIG_PATH="$(brew --prefix icu4c)/lib/pkgconfig:$PKG_CONFIG_PATH"
```

On Debian or Ubuntu:

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libfreetype-dev \
  libgraphite2-dev libicu-dev libpng-dev libssl-dev zlib1g-dev
```

On Windows, build with MSVC and the repository's vcpkg dependencies, from PowerShell:

```powershell
$env:VCPKG_OVERLAY_PORTS = "$PWD\build\vcpkg\vcpkg-ports"
cargo vcpkg build
rustup component add llvm-tools-preview
$env:VCPKG_ROOT = "$PWD\target\vcpkg"
$env:VCPKGRS_TRIPLET = "x64-windows-static-release"
$env:QASSATEX_DEP_BACKEND = "vcpkg"
$env:RUSTFLAGS = "-Ctarget-feature=+crt-static"
```

Then build and compile a document:

```sh
cargo build --release -p qassatex
target/release/qassatex compile document.tex
```

The first compile downloads the TeX Live support files it needs from TeXyoN's bundle server and builds the format, so it takes longer until these are cached.

The `preview` command currently needs the MuPDF renderer, which is opt-in because MuPDF is AGPL licensed:

```sh
cargo xtask mupdf
cargo xtask native --features preview-mupdf
```

`cargo xtask --help` lists the build, test and benchmark tasks.

### Live preview for another program

`qassatex preview` serves one session over length-prefixed MessagePack frames on standard input and output. When the session is opened, `output` picks what each changed page is sent as:

- `"drawing"` works in every build. Each changed page comes as plain drawing instructions for a program that draws pages itself: glyph runs (font id, size, colour, glyph ids and positions), rules, pictures, paths, links, and the source file and line of every box. A page whose source lines moved is sent again even if it looks the same.
- `"svg"` and `"raster"` need a build with the `preview-mupdf` feature (MuPDF is AGPL).

A session can also read files from extra folders, given as `readOnly` in the open request (absolute paths, searched in order after the document's folder). QassaTeX reads `\input`, `\openin`, `.aux` and `.bbl` files from them but never writes there, so an editor that keeps its build files in a cache can hand the session the last build's `.aux` and `.bbl` files.

Lengths are PostScript points from the top left of the page. Fonts are listed once per session in `fonts`, and a `fontData` request returns a font file's bytes. Protocol version 3 only adds to version 2.

### Compiling for another program

This is how Folja calls QassaTeX:

```sh
qassatex compile --outdir build --keep-intermediates --keep-logs --synctex --json \
  --search-path . --search-path style chapters/one.tex
```

Everything is written to `build`: `one.pdf`, `one.synctex.gz`, `one.aux`, `one.log` and the other intermediate files. The folder of the main file is never written to. Inputs are looked for beside the main file, then in `build` (so `\externaldocument{two}` finds `two.aux`), then in the `--search-path` folders, then in the bundle. TeX goes on after errors, never asks, and writes `file:line: message` errors to the log without wrapping. Shell escape is off. `--halt-on-error` stops at the first error, and `--json` prints one line with the output paths, pass counts, errors and warnings.

Exit status: 0 clean, 1 QassaTeX failed, 2 bad command line, 3 TeX errors in the document (the PDF is still written unless TeX gave up).

## Testing

`cargo test --workspace` runs the unit and integration tests, including the TRIP test. `cargo xtask differential` checks that incremental typesetting matches a fresh compile after every keystroke. Changes to engine behaviour are checked against TeX Live's XeTeX with the upstream harness (`crates/engine_xetex/tests/upstream/run.py`).

## Thanks

QassaTeX is TeXyoN under another name, and TeXyoN stands on decades of work by others: Donald Knuth's TeX, Jonathan Kew and the XeTeX maintainers, the TeX Live team, the Tectonic project, the authors of dvipdfmx, the LaTeX Project and CTAN's package authors, HarfBuzz, ICU, Graphite and MuPDF, and TeXpresso, which showed that a resident TeX engine could work.

## Licence

The code is MIT licensed, see [LICENSE](LICENSE). It includes dvipdfmx (GPL v2 or later) for PDF output, so built programs are GPL v2 or later. Builds that link MuPDF are AGPL v3 or later. Details and credits are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
