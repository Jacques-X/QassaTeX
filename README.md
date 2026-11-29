# QassaTeX

QassaTeX is a TeX engine for live preview: XeTeX written in Rust, kept running between edits so that a keystroke in a long document is typeset again in milliseconds rather than by a full compile.

It is the preview engine for Folja, a native macOS LaTeX editor that aims to feel like a word processor while the `.tex` files stay the source. Folja runs QassaTeX as a separate program and talks to it over the protocol in `crates/preview_protocol`.

QassaTeX is a fork of [TeXyoN](https://github.com/texyon-org/texyon) by Yendric, which in turn grew out of [Tectonic](https://github.com/tectonic-typesetting/tectonic). The engine work is TeXyoN's. This fork adds what Folja needs, and keeps following TeXyoN for engine work.

## Status

Early. The code is TeXyoN's, renamed, and has not yet been tried with Folja. The next step is a trial on real XeLaTeX collections: compile them with QassaTeX and with MacTeX, compare page counts and text, time a one-keystroke edit, and check custom fonts, TikZ and tcolorbox. The Folja integration is planned after that:

- read the local MacTeX tree, so the preview matches what Folja publishes
- send PDF pages and SyncTeX positions that Folja's PDFKit view can show, without the MuPDF renderer
- find fonts in a collection's `style/fonts` folder

TeXyoN's web build and VS Code extension were removed: QassaTeX is a native program for macOS, Windows and Linux.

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

## Testing

`cargo test --workspace` runs the unit and integration tests, including the TRIP test. `cargo xtask differential` checks that incremental typesetting matches a fresh compile after every keystroke. Changes to engine behaviour are checked against TeX Live's XeTeX with the upstream harness (`crates/engine_xetex/tests/upstream/run.py`).

## Thanks

QassaTeX is TeXyoN under another name, and TeXyoN stands on decades of work by others: Donald Knuth's TeX, Jonathan Kew and the XeTeX maintainers, the TeX Live team, the Tectonic project, the authors of dvipdfmx, the LaTeX Project and CTAN's package authors, HarfBuzz, ICU, Graphite and MuPDF, and TeXpresso, which showed that a resident TeX engine could work.

## Licence

The code is MIT licensed, see [LICENSE](LICENSE). It includes dvipdfmx (GPL v2 or later) for PDF output, so built programs are GPL v2 or later. Builds that link MuPDF are AGPL v3 or later. Details and credits are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
