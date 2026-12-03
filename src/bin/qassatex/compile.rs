// Copyright 2016-2021 the Tectonic Project
// Licensed under the MIT License.

//! Standalone compilation of TeX documents. This implements the "classic" /
//! "V1" / "rustc-like" Tectonic command-line interface, as well as the
//! `compile` subcommand of the "V2" / "cargo-like" interface.

use clap::Parser;
use qassatex_bridge_core::{SecuritySettings, SecurityStance};
use std::path::{Path, PathBuf};

use qassatex::{
    config::{PersistentConfig, maybe_return_test_bundle},
    driver::{OutputFormat, PassSetting, ProcessingSession, ProcessingSessionBuilder},
    engines::tex::PrintWidth,
    errmsg,
    errors::{Error, ErrorKind, Result, SyncError},
    status::StatusBackend,
    tt_error, tt_note,
    unstable_opts::{UnstableArg, UnstableOptions},
};

use qassatex_bundles::detect_bundle;

use super::{CommandCustomizations, summary::Summary};

const AFTER_HELP: &str = "\
Exit status:
  0  the document compiled without TeX errors (warnings are not errors)
  1  QassaTeX itself failed: bad arguments or paths, I/O, bundle or internal error
  2  the command line could not be parsed
  3  TeX reported errors in the document; the PDF and the other outputs are
     still written unless TeX gave up (see the log)

For a build that another program reads, use:
  qassatex compile --outdir <dir> --keep-intermediates --keep-logs --synctex \\
    --search-path <collection root> --search-path <collection root>/style \\
    --json <folder>/<main>.tex

Everything lands in <dir>: <main>.pdf, <main>.synctex.gz, <main>.aux, <main>.log and
the other intermediate files. The folder of the main file is never written to. Input files
are looked for in the folder of the main file, then in <dir> (so that \\externaldocument
finds the .aux file of another document), then in the --search-path folders, then in the
bundle. TeX does not stop at errors, never asks questions, and writes errors to the
log as file:line: message without wrapping long lines. Shell escape is off.";

/// Parses the `--print-width` value.
fn parse_print_width(s: &str) -> std::result::Result<PrintWidth, String> {
    let columns: i32 = s.parse().map_err(|_| format!("`{s}` is not a number"))?;
    PrintWidth::new(columns).ok_or_else(|| {
        format!(
            "the width must be between {} and {}",
            PrintWidth::MIN,
            PrintWidth::MAX
        )
    })
}

/// How a compilation that ran to the end went.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    /// TeX reported no errors.
    Clean,
    /// TeX reported errors in the document.
    TexErrors,
}

impl Verdict {
    /// The process exit code, as documented in the command's help.
    pub fn exit_code(self) -> i32 {
        match self {
            Verdict::Clean => 0,
            Verdict::TexErrors => 3,
        }
    }
}

#[derive(Debug, Parser)]
#[command(after_long_help = AFTER_HELP)]
pub struct CompileOptions {
    /// The file to process, or "-" to process the standard input stream
    #[arg(value_hint = clap::ValueHint::FilePath)]
    input: String,

    /// The name of the "format" file used to initialize the TeX engine
    #[arg(long, short, name = "path", default_value = "latex")]
    format: String,

    /// Use this URL or path to find resource files instead of the default
    #[arg(long, short)]
    bundle: Option<String>,

    /// Use only resource files cached locally
    #[arg(short = 'C', long)]
    only_cached: bool,

    /// The kind of output to generate
    #[arg(long, name = "format", default_value = "pdf")]
    outfmt: OutputFormat,

    /// Write Makefile-format rules expressing the dependencies of this run to <dest_path>
    #[arg(long, name = "dest_path")]
    makefile_rules: Option<PathBuf>,

    /// Which engines to run
    #[arg(long, default_value = "default")]
    pass: PassSetting,

    /// Rerun the TeX engine exactly this many times after the first
    #[arg(name = "count", long = "reruns", short = 'r')]
    reruns: Option<usize>,

    /// Keep the intermediate files generated during processing
    #[arg(short, long)]
    keep_intermediates: bool,

    /// Keep the log files generated during processing
    #[arg(long)]
    keep_logs: bool,

    /// Generate SyncTeX data
    #[arg(long)]
    synctex: bool,

    /// Also look for input files in <dir>, after the folder of the main file and the output folder
    #[arg(long = "search-path", short = 'I', name = "dir", value_hint = clap::ValueHint::DirPath)]
    search_paths: Vec<PathBuf>,

    /// Stop at the first TeX error instead of going on
    #[arg(long)]
    halt_on_error: bool,

    /// Wrap lines of the TeX log at this many columns
    #[arg(long, name = "columns", default_value = "10000", value_parser = parse_print_width)]
    print_width: PrintWidth,

    /// Print a summary of the run as one line of JSON on standard output
    #[arg(long)]
    json: bool,

    /// Tell the engine that no file at <hide_path> exists, if it tries to read it
    #[arg(long, name = "hide_path")]
    hide: Option<Vec<PathBuf>>,

    /// Print the engine's chatter during processing
    #[arg(long = "print", short)]
    print_stdout: bool,

    /// The directory in which to place output files [default: the directory containing <input>]
    #[arg(name = "outdir", short, long)]
    outdir: Option<PathBuf>,

    /// Input is untrusted -- disable all known-insecure features
    #[arg(long)]
    untrusted: bool,

    /// Unstable options. Pass -Zhelp to show a list
    #[arg(name = "option", short = 'Z')]
    unstable: Vec<UnstableArg>,
}

// TODO: deprecate v1 interface and move this to v2cli/commands

//impl QassatexCommand for CompileOptions {
impl CompileOptions {
    /// Keeps standard output free for the JSON summary.
    pub fn customize(&self, cc: &mut CommandCustomizations) {
        cc.always_stderr = self.json;
    }

    pub fn execute(self, config: PersistentConfig, status: &mut dyn StatusBackend) -> Result<i32> {
        let json = self.json;
        match self.compile(config, status) {
            Ok((verdict, summary)) => {
                if json {
                    println!("{}", summary.to_json(verdict));
                }
                Ok(verdict.exit_code())
            }
            Err(e) => {
                if json {
                    println!("{}", Summary::failed(&e.to_string()));
                }
                Err(e)
            }
        }
    }

    fn compile(
        self,
        config: PersistentConfig,
        status: &mut dyn StatusBackend,
    ) -> Result<(Verdict, Summary)> {
        let unstable = UnstableOptions::from_unstable_args(self.unstable.into_iter());

        // Default to allowing insecure since it would be super duper annoying
        // to have to pass `--trusted` every time to build a personal document
        // that uses shell-escape! This default can be overridden by setting the
        // environment variable QASSATEX_UNTRUSTED_MODE to a nonempty value.
        let stance = if self.untrusted {
            SecurityStance::DisableInsecures
        } else {
            SecurityStance::MaybeAllowInsecures
        };

        let mut sess_builder =
            ProcessingSessionBuilder::new_with_security(SecuritySettings::new(stance));
        let format_path = self.format;
        let deterministic_mode = unstable.deterministic_mode;
        sess_builder
            .unstables(unstable)
            .format_name(&format_path)
            .keep_logs(self.keep_logs)
            .keep_intermediates(self.keep_intermediates)
            .format_cache_path(config.format_cache_path()?)
            .synctex(self.synctex)
            .halt_on_error(self.halt_on_error)
            .file_line_error(true)
            .print_width(self.print_width)
            .output_format(self.outfmt)
            .pass(self.pass);

        for dir in &self.search_paths {
            if !dir.is_dir() {
                return Err(errmsg!(
                    "search folder \"{}\" does not exist",
                    dir.display()
                ));
            }
            sess_builder.search_path(std::path::absolute(dir)?);
        }

        if let Some(s) = self.reruns {
            sess_builder.reruns(s);
        }

        if let Some(p) = self.makefile_rules {
            sess_builder.makefile_output_path(p);
        }

        // Input and path setup

        let input_path = self.input;
        if input_path == "-" {
            // Don't provide an input path to the ProcessingSession, so it will default to stdin.
            sess_builder.tex_input_name("texput.tex");
            sess_builder.output_dir(Path::new(""));
            tt_note!(
                status,
                "reading from standard input; outputs will appear under the base name \"texput\""
            );
        } else {
            let input_path = Path::new(&input_path);
            if !input_path.is_file() {
                return Err(errmsg!(
                    "input file \"{}\" does not exist",
                    input_path.display()
                ));
            }
            sess_builder.primary_input_path(input_path);

            if let Some(fname) = input_path.file_name() {
                sess_builder.tex_input_name(&fname.to_string_lossy());
            } else {
                return Err(errmsg!(
                    "can't figure out a basename for input path \"{}\"",
                    input_path.to_string_lossy()
                ));
            };

            if let Some(par) = input_path.parent() {
                sess_builder.output_dir(par);
            } else {
                return Err(errmsg!(
                    "can't figure out a parent directory for input path \"{}\"",
                    input_path.to_string_lossy()
                ));
            }
        }

        if let Some(output_dir) = self.outdir {
            if !output_dir.is_dir() {
                return Err(errmsg!(
                    "output directory \"{}\" does not exist",
                    output_dir.display()
                ));
            }
            sess_builder
                .output_dir(std::path::absolute(output_dir)?)
                .read_output_dir(true);
        }

        // Set up the rest of I/O.

        sess_builder.print_stdout(self.print_stdout);

        if let Some(items) = self.hide {
            for v in items {
                sess_builder.hide(v);
            }
        }

        if self.only_cached {
            tt_note!(status, "using only cached resource files");
        }

        if let Some(bundle) = self.bundle {
            // TODO: this is ugly.
            // It's probably a good idea to re-design our code so we
            // don't need special cases for tests our source.
            if let Ok(bundle) = maybe_return_test_bundle(Some(bundle.clone())) {
                sess_builder.bundle(bundle);
            } else if let Some(bundle) = detect_bundle(bundle.clone(), self.only_cached, None)? {
                sess_builder.bundle(bundle);
            } else {
                return Err(errmsg!("`{bundle}` doesn't specify a valid bundle."));
            }
        } else if let Ok(bundle) = maybe_return_test_bundle(None) {
            // TODO: this is ugly too.
            sess_builder.bundle(bundle);
        } else {
            sess_builder.bundle(config.default_bundle(self.only_cached)?);
        }
        sess_builder.build_date_from_env(deterministic_mode);

        run_and_report(sess_builder, status)
    }
}

fn run_and_report(
    sess_builder: ProcessingSessionBuilder,
    status: &mut dyn StatusBackend,
) -> Result<(Verdict, Summary)> {
    let mut sess = sess_builder.create(status)?;
    let result = sess.run(status);

    let verdict = match result {
        Ok(()) if !sess.document_has_errors() => Verdict::Clean,
        Ok(()) => Verdict::TexErrors,
        Err(e) if sess.document_has_errors() => {
            status.report_error(&SyncError::new(e).into());
            Verdict::TexErrors
        }
        Err(e) => {
            report_engine_failure(&e, &sess, status);
            return Err(e);
        }
    };

    let summary = Summary::new(&sess);
    if verdict == Verdict::TexErrors {
        if summary.pdf().is_some() {
            tt_error!(
                status,
                "TeX found errors in the document; the output files were still written"
            );
        } else {
            tt_error!(
                status,
                "TeX found errors in the document and no PDF was written"
            );
        }
    }

    Ok((verdict, summary))
}

fn report_engine_failure(e: &Error, sess: &ProcessingSession, status: &mut dyn StatusBackend) {
    if let ErrorKind::EngineError(engine) = e.kind() {
        let output = sess.get_stdout_content();

        if output.is_empty() {
            tt_error!(
                status,
                "something bad happened inside {}, but no output was logged",
                engine
            );
        } else {
            tt_error!(
                status,
                "something bad happened inside {}; its output follows:\n",
                engine
            );
            status.dump_error_logs(&output);
        }
    }
}
