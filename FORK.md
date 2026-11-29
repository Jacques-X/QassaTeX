# This fork

A fork of [TeXyoN](https://github.com/texyon-org/texyon), the XeTeX-based engine built for live preview, kept as
its own repository so Folja can use it as a real-time preview engine for XeLaTeX documents. Folja talks to it as a
separate program (`texyon preview`, the MessagePack protocol in `crates/preview_protocol`); no Rust goes into Folja.

## Branches

- `master` tracks upstream unchanged. Never commit to it.
- `folja` holds our changes. Keep them small and on top of upstream so they can be rebased or offered back.

Update from upstream:

    git fetch upstream
    git checkout master && git merge --ff-only upstream/master
    git checkout folja && git rebase master
    git submodule update --init

## What we intend to change

Work starts only after the trial (compile copies of the Writing and Dokumenti collections, compare with MacTeX,
time a keystroke). Likely areas: reading the local MacTeX tree so the preview matches Publish, PDF and SyncTeX
output that Folja's PDFKit page can use, and finding fonts in a collection's `style/fonts` folder.

## Licences

Code MIT. dvipdfmx (PDF output) is GPL v2 or later. Builds with the MuPDF renderer are AGPL v3 or later; Folja
should use the SVG/PDF paths and leave MuPDF off. See `THIRD_PARTY_NOTICES.md`.
