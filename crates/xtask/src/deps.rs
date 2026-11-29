//! Third-party sources the builds need, kept in `deps/`.

use std::path::PathBuf;

use crate::{fetch::Archive, root};

/// The MuPDF release the native preview builds against.
pub const MUPDF: &str = "1.24.9";

/// The `deps/` directory.
pub fn dir() -> PathBuf {
    root().join("deps")
}

/// MuPDF's release source archive.
pub fn mupdf_archive() -> Archive {
    Archive {
        name: "MuPDF",
        url: format!("https://mupdf.com/downloads/archive/mupdf-{MUPDF}-source.tar.gz"),
    }
}
