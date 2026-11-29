//! Builds, tests and profiles QassaTeX's release artifacts: `cargo xtask --help`.

mod bench;
mod cargo;
mod corpus;
mod deps;
mod differential;
mod fetch;
mod mupdf;
mod native;
mod pack;
mod pgo;
mod process;
mod project;
mod scenario;
mod session;
mod test;

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

use crate::session::Host;

#[derive(Parser)]
#[command(about = "Build, test and profile QassaTeX's release artifacts")]
struct Cli {
    #[command(subcommand)]
    command: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Build MuPDF for the native preview into deps/mupdf.
    Mupdf {
        /// A MuPDF source archive to use instead of downloading it.
        #[arg(long, value_name = "TARBALL")]
        source: Option<PathBuf>,
    },
    /// Build the native `qassatex` binary.
    Native {
        /// The target triple, the host's by default.
        #[arg(long)]
        target: Option<String>,
        /// Cargo features, such as preview-mupdf.
        #[arg(long, value_delimiter = ',')]
        features: Vec<String>,
        /// Optimize with a profile of the training sessions, which needs preview-mupdf.
        #[arg(long)]
        pgo: bool,
    },
    /// Build the support pack from the standard seed documents.
    Pack {
        /// Where the pack goes, target/pack by default.
        #[arg(long)]
        out: Option<PathBuf>,
        /// More documents to seed from: project directories around a main.tex, or .tex files.
        #[arg(long = "seed", value_name = "DIR")]
        seeds: Vec<PathBuf>,
    },
    /// Test the native host end to end through a live-preview session.
    Test(HostArgs),
    /// Time the editing session on documents.
    Bench {
        #[command(flatten)]
        host: HostArgs,
        /// Runs per document, the fastest counts.
        #[arg(long, default_value_t = 3)]
        rounds: usize,
        /// Project directories around a main.tex, or .tex files. The corpus fixtures by default.
        documents: Vec<PathBuf>,
    },
    /// Check that incremental typesetting matches fresh sessions on documents.
    Differential {
        #[command(flatten)]
        host: HostArgs,
        /// Project directories around a main.tex, or .tex files. The corpus fixtures by default.
        documents: Vec<PathBuf>,
    },
}

/// Where the native host's files are.
#[derive(Args)]
struct HostArgs {
    /// The support pack. target/pack by default.
    #[arg(long)]
    assets: Option<PathBuf>,
    /// A native binary to use instead of building one with preview-mupdf.
    #[arg(long)]
    binary: Option<PathBuf>,
}

impl HostArgs {
    fn host(self) -> Result<Host> {
        let binary = match self.binary {
            Some(binary) => binary,
            None => native::build(
                &cargo::host()?,
                &["preview-mupdf".into()],
                &native::Variant::Release,
            )?,
        };
        Ok(Host {
            binary,
            pack: assets(self.assets),
        })
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Task::Mupdf { source } => mupdf::build_native(source.as_deref()).map(drop),
        Task::Native {
            target,
            features,
            pgo,
        } => {
            let target = target.map_or_else(cargo::host, Ok)?;
            let binary = if pgo {
                pgo::native(&target, &features)?
            } else {
                native::build(&target, &features, &native::Variant::Release)?
            };
            println!("binary: {}", binary.display());
            Ok(())
        }
        Task::Pack { out, seeds } => {
            let mut all = pack::standard_seeds()?;
            for seed in &seeds {
                all.push(corpus::open(seed)?.into());
            }
            let qassatex = native::build(&cargo::host()?, &[], &native::Variant::Release)?;
            pack::build(&qassatex, None, &all, &assets(out), pack::Archive::Write)
        }
        Task::Test(args) => test::run(&args.host()?),
        Task::Bench {
            host,
            rounds,
            documents,
        } => bench::run(&host.host()?, &or_defaults(documents), rounds),
        Task::Differential { host, documents } => {
            differential::run(&host.host()?, &or_defaults(documents))
        }
    }
}

fn or_defaults(documents: Vec<PathBuf>) -> Vec<PathBuf> {
    if documents.is_empty() {
        corpus::defaults()
    } else {
        documents
    }
}

/// Where the pack goes: `out`, or the workspace's `target/pack`.
fn assets(out: Option<PathBuf>) -> PathBuf {
    out.unwrap_or_else(|| cargo::target_dir().join("pack"))
}

/// The repository checkout.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."))
}
