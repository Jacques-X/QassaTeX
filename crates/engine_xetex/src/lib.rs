// Copyright 2021-2022 the Tectonic Project
// Licensed under the MIT License.

//! The XeTeX engine of QassaTeX, ported to Rust and kept resident for live preview.
//!
//! [`TexEngine`] runs one batch compile. [`IncrementalXeTeXSession`] keeps an
//! engine alive between edits and replays from the nearest checkpoint.

#![deny(clippy::cast_lossless)]

use std::time::SystemTime;

use qassatex_bridge_core::{CoreBridgeLauncher, EngineAbortedError};
use qassatex_errors::prelude::*;

use crate::state::ConfigState;

mod base;
mod build;
mod engine;
mod ffi;
mod files;
mod fonts;
mod memory;
mod preview;
mod print;
mod scanning;
mod shipout;
mod state;
mod tables;

pub use preview::cancellation::EngineCancellation;
pub use preview::introspect;
pub use preview::page_manifest::PageExecution;
pub use preview::replay::source::{
    SourceError, SourceIdentity, SourcePath, SourceRevision, SourceSnapshot, SourceUpdate,
};
pub use preview::session::{EngineFrame, EnginePreviewConfig, IncrementalXeTeXSession, PageRange};
pub use preview::sync_index::{Highlight, SyncBox, SyncBoxKind, SyncIndex, SyncRect};
pub use print::diagnostic::{Diagnostic, DiagnosticKind};

use crate::engine::run_engine;
use crate::preview::session::resident_active;

/// The binary layout version of format files. Formats of another serial must be regenerated.
pub const FORMAT_SERIAL: u32 = 35;

/// How a run ended. A fatal error is an `Err` instead, as are errors under `halt_on_error`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TexOutcome {
    /// Nothing bad happened.
    Spotless,

    /// Warnings were issued.
    Warnings,

    /// Errors were issued and recovered from.
    Errors,
}

/// How many columns a log or terminal line may hold before TeX wraps it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PrintWidth(i32);

impl PrintWidth {
    /// The width TeX Live uses, and the engine's default.
    pub const DEFAULT: PrintWidth = PrintWidth(79);

    /// Narrower widths break the engine's own messages.
    pub const MIN: i32 = 60;

    /// A generous bound that keeps the engine's column counters far from overflow.
    pub const MAX: i32 = 100_000;

    /// Checks the width against [`Self::MIN`] and [`Self::MAX`].
    pub fn new(columns: i32) -> Option<PrintWidth> {
        (Self::MIN..=Self::MAX)
            .contains(&columns)
            .then_some(PrintWidth(columns))
    }

    /// The number of columns.
    pub fn columns(self) -> i32 {
        self.0
    }
}

/// A batch XeTeX run. Only one engine runs at a time per process, batch or resident.
#[derive(Debug)]
pub struct TexEngine {
    halt_on_error: bool,
    initex_mode: bool,
    synctex_enabled: bool,
    semantic_pagination_enabled: bool,
    shell_escape_enabled: bool,
    file_line_error: bool,
    print_width: PrintWidth,
    deterministic_mode: bool,
    build_date: SystemTime,
}

impl Default for TexEngine {
    fn default() -> Self {
        TexEngine {
            halt_on_error: true,
            initex_mode: false,
            synctex_enabled: false,
            semantic_pagination_enabled: false,
            shell_escape_enabled: false,
            file_line_error: false,
            print_width: PrintWidth::DEFAULT,
            deterministic_mode: false,
            build_date: SystemTime::UNIX_EPOCH,
        }
    }
}

impl TexEngine {
    /// Stop at the first error. On by default.
    pub fn halt_on_error_mode(&mut self, halt_on_error: bool) -> &mut Self {
        self.halt_on_error = halt_on_error;
        self
    }

    /// Run as INITEX and dump a format instead of typesetting.
    pub fn initex_mode(&mut self, initex: bool) -> &mut Self {
        self.initex_mode = initex;
        self
    }

    /// Write SyncTeX data.
    pub fn synctex(&mut self, synctex_enabled: bool) -> &mut Self {
        self.synctex_enabled = synctex_enabled;
        self
    }

    /// Emit SPX instead of XDV. The mode is otherwise unimplemented.
    pub fn semantic_pagination(&mut self, enabled: bool) -> &mut Self {
        self.semantic_pagination_enabled = enabled;
        self
    }

    /// Allow shell escape.
    pub fn shell_escape(&mut self, shell_escape_enabled: bool) -> &mut Self {
        self.shell_escape_enabled = shell_escape_enabled;
        self
    }

    /// Report errors as `file:line: message` instead of `! message`.
    pub fn file_line_error(&mut self, enabled: bool) -> &mut Self {
        self.file_line_error = enabled;
        self
    }

    /// Wrap log and terminal lines at this width.
    pub fn print_width(&mut self, width: PrintWidth) -> &mut Self {
        self.print_width = width;
        self
    }

    /// Take the clock, timezone and random seed from the build date, with the elapsed timer at zero.
    pub fn deterministic_mode(&mut self, enabled: bool) -> &mut Self {
        self.deterministic_mode = enabled;
        self
    }

    /// The date `\today` and friends see. Defaults to the Unix epoch.
    pub fn build_date(&mut self, date: SystemTime) -> &mut Self {
        self.build_date = date;
        self
    }

    /// Compiles `input_file_name` (the job name, `texput` by default) with format
    /// `format_file_name`, which INITEX ignores.
    pub fn process(
        &mut self,
        launcher: &mut CoreBridgeLauncher,
        format_file_name: &str,
        input_file_name: &str,
    ) -> Result<TexOutcome> {
        if resident_active() {
            bail!("cannot start batch XeTeX while a resident XeTeX session is open");
        }
        ensure!(
            !format_file_name.contains('\0') && !input_file_name.contains('\0'),
            "XeTeX file names must not contain NUL bytes"
        );
        let config = ConfigState {
            halt_on_error_p: self.halt_on_error.into(),
            in_initex_mode: self.initex_mode,
            synctex_enabled: self.synctex_enabled.into(),
            semantic_pagination_enabled: self.semantic_pagination_enabled,
            shell_escape_enabled: self.shell_escape_enabled,
            file_line_error_style_p: self.file_line_error.into(),
            max_print_line: self.print_width.columns(),
            deterministic_mode: self.deterministic_mode,
            native_pgfmath: false,
            ..ConfigState::default()
        };

        launcher.with_global_lock(|state| {
            let r = run_engine(
                state,
                config,
                format_file_name,
                input_file_name,
                self.build_date
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .expect("invalid build date")
                    .as_secs() as libc::time_t,
            );

            match r {
                0 => Ok(TexOutcome::Spotless),
                1 => Ok(TexOutcome::Warnings),
                2 => Ok(TexOutcome::Errors),
                3 => Err(EngineAbortedError::new_abort_indicator().into()),
                x => Err(anyhow!("internal error: unexpected 'history' value {}", x)),
            }
        })
    }
}

mod linkage {
    // Anonymous imports deliberately make Cargo link these bridge crates.
    use {qassatex_bridge_icu as _, qassatex_pdf_io as _};
}

#[test]
fn linkage() {}

#[test]
fn print_width_accepts_only_workable_widths() {
    assert_eq!(PrintWidth::new(PrintWidth::MIN - 1), None);
    assert_eq!(PrintWidth::new(PrintWidth::MAX + 1), None);
    assert_eq!(PrintWidth::new(-79), None);
    assert_eq!(PrintWidth::new(79), Some(PrintWidth::DEFAULT));
    assert_eq!(
        PrintWidth::new(10_000).map(PrintWidth::columns),
        Some(10_000)
    );
}
