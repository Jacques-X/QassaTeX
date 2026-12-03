//! Profile-guided optimization: an instrumented build replays the training
//! sessions, and the release build is optimized with what it counted.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Result, bail};

use crate::{
    cargo, corpus, native,
    pack::{self, Archive},
    process, scenario,
    session::{Host, Output},
};

/// Build the native binary for `target` optimized with a profile of the training sessions.
pub fn native(target: &str, features: &[String]) -> Result<PathBuf> {
    if target != cargo::host()? {
        bail!("training runs the instrumented binary, so build {target} on a machine of that kind");
    }
    if !features.iter().any(|feature| feature == "preview-mupdf") {
        bail!("training runs preview sessions, which need the preview-mupdf feature");
    }
    let raw = raw_dir(target)?;
    let binary = native::build(target, features, &native::Variant::Instrumented)?;
    // Its compiles of the training documents count too, as the command-line path.
    let pack = training_pack(&binary, Some(&raw))?;
    let profile = train(&Host { binary, pack }, &raw)?;
    native::build(target, features, &native::Variant::Optimized(profile))
}

/// An empty directory for one target's raw counts.
fn raw_dir(name: &str) -> Result<PathBuf> {
    let raw = cargo::target_dir().join("pgo").join(name).join("raw");
    if raw.exists() {
        fs::remove_dir_all(&raw)?;
    }
    fs::create_dir_all(&raw)?;
    Ok(raw)
}

/// A pack with what the training documents read, so training never waits on the network.
fn training_pack(qassatex: &Path, profile: Option<&Path>) -> Result<PathBuf> {
    let out = cargo::target_dir().join("pgo/pack");
    let mut seeds = pack::standard_seeds()?;
    seeds.extend(corpus::training_seeds()?);
    pack::build(qassatex, profile, &seeds, &out, Archive::Skip)?;
    Ok(out)
}

/// Replay the session on every training document in `host`, and merge the counts in `raw`.
fn train(host: &Host, raw: &Path) -> Result<PathBuf> {
    for project in corpus::training()? {
        println!(
            "training on {}",
            project.root.join(&project.primary).display()
        );
        scenario::run(host, project, Some(raw), Output::Raster)?;
    }
    let profile = raw.with_file_name("merged.profdata");
    process::run(
        Command::new(llvm_profdata()?)
            .arg("merge")
            .arg("-o")
            .arg(&profile)
            .arg(raw),
    )?;
    Ok(profile)
}

/// rustup's llvm-profdata, which reads the profile format of rustc's own LLVM.
fn llvm_profdata() -> Result<PathBuf> {
    let sysroot = process::stdout(Command::new("rustc").args(["--print", "sysroot"]))?;
    let name = if cfg!(windows) {
        "llvm-profdata.exe"
    } else {
        "llvm-profdata"
    };
    let tool = PathBuf::from(sysroot.trim())
        .join("lib/rustlib")
        .join(cargo::host()?)
        .join("bin")
        .join(name);
    if !tool.exists() {
        bail!("no llvm-profdata, run: rustup component add llvm-tools");
    }
    Ok(tool)
}
