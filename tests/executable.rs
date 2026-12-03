// Licensed under the MIT License.

//! Test suite for the top-level `tectonic` executable.

use lazy_static::lazy_static;
use std::io::ErrorKind;
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    str,
};
use tempfile::TempDir;

#[path = "util/mod.rs"]
mod util;
use crate::util::{ensure_plain_format, qassatex_bin};

lazy_static! {
    static ref TEST_ROOT: PathBuf = {
        util::set_test_root();

        let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        root.push("tests");
        root
    };

    static ref TARGET_RUNNER_WORDS: Vec<String> = {
        // compile-time environment variable from build.rs:
        let target = env!("TARGET").to_owned();
        let mut target = target.replace('-', "_");
        target.make_ascii_uppercase();

        // run-time environment variable check:
        if let Ok(runtext) = env::var(format!("CARGO_TARGET_{target}_RUNNER")) {
            runtext.split_whitespace().map(|x| x.to_owned()).collect()
        } else {
            vec![]
        }
    };
}

fn get_plain_format_arg() -> String {
    util::set_test_root();
    let path = ensure_plain_format().expect("couldn't write format file");
    format!("--format={}", path.display())
}

/// Note the special sauce here — we set the magic environment variable that
/// tells the Tectonic binary to go into "test mode" and use local test
/// assets, rather than an actual network bundle.
fn prep_tectonic(cwd: &Path, args: &[&str]) -> Command {
    let tectonic = qassatex_bin();

    if fs::metadata(&tectonic).is_err() {
        panic!("qassatex binary not found at {tectonic:?}. Do you need to run `cargo build`?")
    }
    println!("using tectonic binary at {tectonic:?}");
    println!("using cwd {cwd:?}");

    // We may need to wrap the Tectonic invocation. If we're cross-compiling, we
    // might need to use something like QEMU to actually be able to run the
    // executable.
    let mut command = if !TARGET_RUNNER_WORDS.is_empty() {
        let mut cmd = Command::new(&TARGET_RUNNER_WORDS[0]);
        cmd.args(&TARGET_RUNNER_WORDS[1..]).arg(tectonic);
        cmd
    } else {
        Command::new(tectonic)
    };

    command.arg("compile").args(args).current_dir(cwd).env(
        qassatex::test_util::TEST_ROOT_ENV_VAR,
        TEST_ROOT.as_os_str(),
    );
    command
}

fn run_tectonic(cwd: &Path, args: &[&str]) -> Output {
    let mut command = prep_tectonic(cwd, args);
    command.env("BROWSER", "echo");
    println!("running {command:?}");
    command.output().expect("tectonic failed to start")
}

fn run_tectonic_with_stdin(cwd: &Path, args: &[&str], stdin: &str) -> Output {
    let mut command = prep_tectonic(cwd, args);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    println!("running {command:?}");
    let mut child = command.spawn().expect("tectonic failed to start");
    match write!(child.stdin.as_mut().unwrap(), "{stdin}") {
        Ok(_) => (),
        // Ignore if the child already died
        Err(e) if e.kind() == ErrorKind::BrokenPipe => (),
        Err(e) => panic!("failed to send data to tectonic subprocess: {e:?}"),
    }
    child
        .wait_with_output()
        .expect("failed to wait on tectonic subprocess")
}

fn setup_and_copy_files(files: &[&str]) -> TempDir {
    let tempdir = tempfile::Builder::new()
        .prefix("qassatex_executable_test")
        .tempdir()
        .unwrap();

    let executable_test_dir = if let Some(v) = env::var_os("CARGO_MANIFEST_DIR") {
        PathBuf::from(v)
    } else {
        PathBuf::new()
    }
    .join("tests/executable");

    for file in files {
        // Create parent directories, if the file is not at the root of `tests/executable/`
        let file_path = PathBuf::from(file);
        let parent_dir = file_path.parent().unwrap();
        let mut dirbuilder = fs::DirBuilder::new();
        dirbuilder.recursive(true);
        dirbuilder.create(tempdir.path().join(parent_dir)).unwrap();

        fs::copy(executable_test_dir.join(file), tempdir.path().join(file)).unwrap();
    }

    tempdir
}

fn success_or_panic(output: &Output) {
    if output.status.success() {
        println!("status: {}", output.status);
        println!("stdout:\n{}", String::from_utf8_lossy(&output.stdout));
        println!("stderr:\n{}", String::from_utf8_lossy(&output.stderr));
    } else {
        panic!(
            "Command exited badly:\nstatus: {}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn error_or_panic(output: &Output) {
    if !output.status.success() {
        println!("status: {}", output.status);
        println!("stdout:\n{}", String::from_utf8_lossy(&output.stdout));
        println!("stderr:\n{}", String::from_utf8_lossy(&output.stderr));
    } else {
        panic!(
            "Command should have failed but didn't:\nstatus: {}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn check_file(tempdir: &TempDir, rest: &str) {
    let mut p = tempdir.path().to_owned();
    p.push(rest);

    if !p.is_file() {
        panic!(
            "file \"{}\" should have been created but wasn\'t",
            p.to_string_lossy()
        );
    }
}

/* Keep tests alphabetized */

#[test]
fn bad_chatter_1() {
    let output = run_tectonic(&PathBuf::from("."), &["-", "--chatter=reticent"]);
    error_or_panic(&output);
}

#[test]
fn bad_input_path_1() {
    let output = run_tectonic(&PathBuf::from("."), &["/"]);
    error_or_panic(&output);
}

#[test]
fn bad_input_path_2() {
    let output = run_tectonic(&PathBuf::from("."), &["somedir/.."]);
    error_or_panic(&output);
}

#[test]
fn bad_outfmt_1() {
    let output = run_tectonic(&PathBuf::from("."), &["-", "--outfmt=dd"]);
    error_or_panic(&output);
}

fn run_with_biber(args: &str, stdin: &str) -> Output {
    run_with_biber_exe(None, args, stdin, &["subdirectory/empty.bib"])
}

fn run_with_biber_exe(executable: Option<&str>, args: &str, stdin: &str, files: &[&str]) -> Output {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(files);
    let mut command = prep_tectonic(tempdir.path(), &[&fmt_arg, "-"]);

    // The driver splits this on the unit separator, so paths may hold spaces.
    let mut parts: Vec<String> = if let Some(exe) = executable {
        vec![exe.to_owned()]
    } else if cfg!(windows) {
        vec![
            "cmd".to_owned(),
            "/c".to_owned(),
            util::test_path(&["fake-biber.bat"]).display().to_string(),
        ]
    } else {
        vec![util::test_path(&["fake-biber.sh"]).display().to_string()]
    };
    parts.extend(args.split_whitespace().map(str::to_owned));
    let test_cmd = parts.join("\u{1f}");

    command.env("QASSATEX_TEST_FAKE_BIBER", &test_cmd);

    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    println!("running {command:?}");
    let mut child = command.spawn().expect("tectonic failed to start");

    write!(child.stdin.as_mut().unwrap(), "{stdin}")
        .expect("failed to send data to tectonic subprocess");

    child
        .wait_with_output()
        .expect("failed to wait on tectonic subprocess")
}

const BIBER_TRIGGER_TEX: &str = r#"
% Test if we're on the second pass by seeing if the BCF already exists
\newif\ifsecond
\newread\r
\openin\r=texput.bcf
\ifeof\r
\message{first pass}
\secondfalse
\else
\message{second pass}
\secondtrue
\closein\r
\fi

% Now create BCF
\newwrite\w
\immediate\openout\w=texput.bcf\relax
\immediate\write\w{Hello BCF file}
\immediate\closeout\w

% Now create run.xml
\immediate\openout\w=texput.run.xml\relax
\immediate\write\w{
<requests version="1.0">
    <external package="biblatex" priority="5" active="1">
        <generic>biber</generic>
        <cmdline>
            <binary>biber</binary>
            <infile>texput</infile>
        </cmdline>
        <input>
            <file>texput.bcf</file>
        </input>
        <output>
            <file>texput.bbl</file>
        </output>
        <provides type="dynamic">
            <file>texput.bbl</file>
        </provides>
        <requires type="dynamic">
            <file>texput.bcf</file>
        </requires>
        <requires type="editable">
            <file>subdirectory/empty.bib</file>
        </requires>
    </external>
</requests>
}
\immediate\closeout\w
"#;

#[test]
fn biber_failure() {
    let output = run_with_biber("failure", BIBER_TRIGGER_TEX);
    error_or_panic(&output);
}

#[test]
fn biber_no_such_tool() {
    const REST: &str = r"\bye";
    let tex = format!("{BIBER_TRIGGER_TEX}{REST}");
    let output = run_with_biber_exe(Some("ohnothereisnobiberprogram"), "", &tex, &[]);
    error_or_panic(&output);
}

#[cfg(unix)]
#[test]
fn biber_signal() {
    let output = run_with_biber("signal", BIBER_TRIGGER_TEX);
    error_or_panic(&output);
}

const BIBER_VALIDATE_TEX: &str = r"
\ifsecond
\ifnum\input{biberout.qqq}=456\relax
a
\else
\ohnothebiberdidntwork
\fi
\fi
\bye";

#[test]
fn biber_success() {
    let tex = format!("{BIBER_TRIGGER_TEX}{BIBER_VALIDATE_TEX}");
    let output = run_with_biber("success", &tex);
    success_or_panic(&output);
}

/// The fake biber lives in a folder whose name has spaces, like a checkout in "My Projects".
#[cfg(unix)]
#[test]
fn biber_success_with_spaces_in_path() {
    let dir = tempfile::Builder::new()
        .prefix("fake biber ")
        .tempdir()
        .unwrap();
    let exe = dir.path().join("fake biber.sh");
    fs::copy(util::test_path(&["fake-biber.sh"]), &exe).unwrap();

    let tex = format!("{BIBER_TRIGGER_TEX}{BIBER_VALIDATE_TEX}");
    let output = run_with_biber_exe(
        Some(exe.to_str().unwrap()),
        "success",
        &tex,
        &["subdirectory/empty.bib"],
    );
    success_or_panic(&output);
}

/// Test `tectonic-biber` override: when no args passed, fall back to $PATH
/// lookup for `tectonic-biber` first, and then `biber`. Currently defined in:
/// [`qassatex::driver::ProcessingSession::check_biber_requirement`]
#[cfg(unix)]
#[test]
fn biber_tectonic_override() {
    let tex = format!("{BIBER_TRIGGER_TEX}{BIBER_VALIDATE_TEX}");
    let output = run_with_biber_exe(
        Some(""),
        "", // no args passed
        &tex,
        &["subdirectory/empty.bib", "tectonic-biber"],
    );
    success_or_panic(&output);
}

/// #844: biber input with absolute path blows away the file
///
/// We need to create a separate temporary directory to see if the abspath input
/// gets messed up.
///
/// Backslashes in Windows paths mess up our naive test. I can't figure out how
/// to get them to work here (admittedly, not trying too hard) so I'm just
/// skipping this test on that platform.
#[test]
#[cfg(not(windows))]
fn biber_issue_844() {
    let temp_source = setup_and_copy_files(&[]);
    let mut bibpath = std::fs::canonicalize(temp_source.path()).unwrap();
    bibpath.push("single_entry.bib");

    let contents = include_str!("bibtex/cites/single_entry.bib");
    std::fs::write(&bibpath, contents.as_bytes()).unwrap();

    // Futz the basic template to reference our absolute path input file:
    let tex = format!(
        "{}{}",
        BIBER_TRIGGER_TEX.replace(">texput.bcf<", &format!(">{}<", bibpath.to_str().unwrap())),
        "kthx\\bye"
    );

    let output = run_with_biber("success", &tex);
    success_or_panic(&output);

    let stat = std::fs::metadata(&bibpath).unwrap();
    assert_eq!(stat.len(), contents.len() as u64);
}

/// Fakily testing the bibtex implementation even though we don't have LaTeX.
/// This implementation is strongly cribbed from the biber tests, which came
/// first.
#[test]
fn bibtex_multiple_aux_files() {
    let fmt_arg = get_plain_format_arg();
    let tempdir =
        setup_and_copy_files(&["bibtex_multiple_aux_files.tex", "refs.bib", "catchkey.bst"]);
    let output = run_tectonic(tempdir.path(), &[&fmt_arg, "bibtex_multiple_aux_files.tex"]);
    success_or_panic(&output);
}

#[test]
fn help_flag() {
    let output = run_tectonic(&PathBuf::from("."), &["-h"]);
    success_or_panic(&output);
}

#[test]
fn keep_logs_on_error() {
    // No input files here, but output files are created.
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&[]);
    let output = run_tectonic_with_stdin(
        tempdir.path(),
        &[&fmt_arg, "-", "--keep-logs"],
        "no end to this file",
    );
    error_or_panic(&output);

    let mut log = String::new();
    File::open(tempdir.path().join("texput.log"))
        .expect("`texput.log` not found")
        .read_to_string(&mut log)
        .expect("Cannot read `texput.log`");

    assert!(log.contains(r"job aborted, no legal \end found"));
}

#[test]
fn no_color_option() {
    // No input files here, but output files are created.
    let fmt_arg = get_plain_format_arg();

    let tempdir = setup_and_copy_files(&[]);
    let output_nocolor = run_tectonic_with_stdin(
        tempdir.path(),
        &[&fmt_arg, "-", "--color=never"],
        "no end to this file",
    );

    // Output is not a terminal, so these two should be the same
    let tempdir = setup_and_copy_files(&[]);
    let output_autocolor = run_tectonic_with_stdin(
        tempdir.path(),
        &[&fmt_arg, "-", "--color=auto"],
        "no end to this file",
    );

    assert_eq!(output_nocolor, output_autocolor);

    error_or_panic(&output_nocolor);
    error_or_panic(&output_autocolor);
}

#[test]
fn outdir_option() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&["subdirectory/content/1.tex"]);

    let output = run_tectonic(
        tempdir.path(),
        &[
            &fmt_arg,
            "subdirectory/content/1.tex",
            "--outdir=subdirectory",
        ],
    );
    success_or_panic(&output);
    check_file(&tempdir, "subdirectory/1.pdf");
}

#[test]
#[should_panic]
// panic unwinding broken: https://github.com/rust-embedded/cross/issues/343
#[cfg(not(all(target_arch = "arm", target_env = "musl")))]
fn outdir_option_bad() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&["subdirectory/content/1.tex"]);

    let output = run_tectonic(
        tempdir.path(),
        &[
            &fmt_arg,
            "subdirectory/content/1.tex",
            "--outdir=subdirectory/non_existent",
        ],
    );
    success_or_panic(&output);
}

#[test]
#[should_panic]
// panic unwinding broken: https://github.com/rust-embedded/cross/issues/343
#[cfg(not(all(target_arch = "arm", target_env = "musl")))]
fn outdir_option_is_file() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&["test space.tex", "subdirectory/content/1.tex"]);

    let output = run_tectonic(
        tempdir.path(),
        &[
            &fmt_arg,
            "subdirectory/content/1.tex",
            "--outdir=test space.tex",
        ],
    );
    success_or_panic(&output);
}

#[test] // GitHub #31
fn relative_include() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&[
        "subdirectory/relative_include.tex",
        "subdirectory/content/1.tex",
    ]);

    let output = run_tectonic(
        tempdir.path(),
        &[&fmt_arg, "subdirectory/relative_include.tex"],
    );
    success_or_panic(&output);
    check_file(&tempdir, "subdirectory/relative_include.pdf");
}

// Regression #36
#[test]
fn space_in_filename() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&["test space.tex"]);

    let output = run_tectonic(tempdir.path(), &[&fmt_arg, "test space.tex"]);
    success_or_panic(&output);
}

#[test]
fn stdin_content() {
    // No input files here, but output files are created.
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&[]);
    let output = run_tectonic_with_stdin(
        tempdir.path(),
        &[&fmt_arg, "-"],
        "Standard input content.\\bye",
    );
    success_or_panic(&output);
}

/// Test where `--bundle` may go on the command line
#[test]
fn bundle_overrides() {
    let filename = "subdirectory/content/1.tex";
    let fmt_arg: &str = &get_plain_format_arg();
    let tempdir = setup_and_copy_files(&[filename]);
    let temppath = tempdir.path().to_owned();

    let arg_bad_bundle = ["--bundle", "bad-bundle"];
    let arg_good_bundle = ["--bundle", "test-bundle://"];

    // test with a bad bundle
    let output = run_tectonic(
        &temppath,
        &[&arg_bad_bundle[..], &[fmt_arg, filename]].concat(),
    );
    error_or_panic(&output);

    // test with a good bundle (override)
    let valid_args: Vec<Vec<&str>> = vec![
        // different positions
        [&arg_good_bundle[..], &[fmt_arg, filename]].concat(),
        [&[fmt_arg], &arg_good_bundle[..], &[filename]].concat(),
        [&[fmt_arg], &[filename], &arg_good_bundle[..]].concat(),
    ];

    for args in valid_args {
        let output = run_tectonic(&temppath, &args);
        success_or_panic(&output);
    }
}

const SHELL_ESCAPE_TEST_DOC: &str = r"\immediate\write18{mkdir shellwork}
\immediate\write18{echo 123 >shellwork/persist}
\ifnum123=\input{shellwork/persist}
a
\else
\ohnotheshellescapedidntwork
\fi
\bye
";

/// Test that shell escape actually runs the commands
#[test]
fn shell_escape() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&[]);

    let output = run_tectonic_with_stdin(
        tempdir.path(),
        &[&fmt_arg, "-", "-Zshell-escape"],
        SHELL_ESCAPE_TEST_DOC,
    );
    success_or_panic(&output);
}

/// Initial revisions with shell-escape ignored any value specified.
/// Rather than allow this to toggle shell-escape which won't work with old installs.
/// Test that shell-escape=false gives an error.
#[test]
fn shell_escape_arg_err() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&[]);

    let output = run_tectonic_with_stdin(
        tempdir.path(),
        &[&fmt_arg, "-", "-Zshell-escape=false"],
        SHELL_ESCAPE_TEST_DOC,
    );
    error_or_panic(&output);
}

/// Test that shell-escape can be killed by command-line-option
#[test]
fn shell_escape_cli_override() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&[]);

    let output = run_tectonic_with_stdin(
        tempdir.path(),
        &[&fmt_arg, "--untrusted", "-", "-Zshell-escape"],
        SHELL_ESCAPE_TEST_DOC,
    );
    error_or_panic(&output);
}

/// Test that shell-escape can be killed by environment variable
#[test]
fn shell_escape_env_override() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&[]);

    // Note that we intentionally set the variable to 0 below -- it takes it
    // effect if it has ANY value, not just a "truthy" one.

    let mut command = prep_tectonic(tempdir.path(), &[&fmt_arg, "-", "-Zshell-escape"]);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("QASSATEX_UNTRUSTED_MODE", "0");

    println!("running {command:?}");
    let mut child = command.spawn().expect("tectonic failed to start");
    write!(child.stdin.as_mut().unwrap(), "{SHELL_ESCAPE_TEST_DOC}")
        .expect("failed to send data to tectonic subprocess");

    let output = child
        .wait_with_output()
        .expect("failed to wait on tectonic subprocess");

    error_or_panic(&output);
}

/// Test that include paths work
#[test]
fn extra_search_paths() {
    let fmt_arg = get_plain_format_arg();
    let tempdir = setup_and_copy_files(&["subdirectory/content/1.tex"]);

    let output = run_tectonic_with_stdin(
        tempdir.path(),
        &[&fmt_arg, "-", "-Zsearch-path=subdirectory/content"],
        "\\input 1.tex\n\\bye",
    );
    success_or_panic(&output);

    let output = run_tectonic_with_stdin(
        tempdir.path(),
        &[
            &fmt_arg,
            "-",
            "--hide=subdirectory/content/1.tex",
            "-Zsearch-path=subdirectory/content",
        ],
        "\\input 1.tex\n\\bye",
    );
    error_or_panic(&output);

    let output = run_tectonic_with_stdin(
        tempdir.path(),
        &[
            &fmt_arg,
            "-",
            "-Zsearch-path=subdirectory/content",
            "--untrusted",
        ],
        "\\input 1.tex\n\\bye",
    );
    error_or_panic(&output);
}

/// A collection in a temporary folder with a space and a non-ASCII letter in its name, as
/// Folja's are: sources under `src`, the build in `out`.
struct Collection {
    dir: TempDir,
}

impl Collection {
    fn new() -> Collection {
        let dir = tempfile::Builder::new()
            .prefix("qassatex Proġetti ")
            .tempdir()
            .unwrap();
        fs::create_dir(dir.path().join("out")).unwrap();
        Collection { dir }
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.dir.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
    }

    fn names_in(&self, rel: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path(rel))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Compiles `main` the way Folja does, plus `extra` arguments.
    fn compile(&self, main: &str, extra: &[&str]) -> Output {
        self.compile_into("out", main, extra)
    }

    fn compile_into(&self, outdir: &str, main: &str, extra: &[&str]) -> Output {
        let fmt_arg = get_plain_format_arg();
        let mut args = vec![
            fmt_arg.as_str(),
            "--outdir",
            outdir,
            "--keep-intermediates",
            "--keep-logs",
            "--synctex",
            "--json",
        ];
        args.extend_from_slice(extra);
        args.push(main);
        run_tectonic(self.dir.path(), &args)
    }
}

fn exit_code(output: &Output) -> i32 {
    output.status.code().expect("qassatex was killed")
}

/// The JSON summary, which must be the only thing on standard output.
fn summary_of(output: &Output) -> serde_json::Value {
    let stdout = str::from_utf8(&output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "stdout was: {stdout:?}");
    serde_json::from_str(stdout).unwrap()
}

fn same_file(a: &serde_json::Value, b: &Path) -> bool {
    let a = a.as_str().expect("the summary has no such path");
    fs::canonicalize(a).unwrap() == fs::canonicalize(b).unwrap()
}

const CLEAN_DOC: &str = r"\newwrite\w
\immediate\openout\w=\jobname.aux
\immediate\write\w{\string\relax}
\immediate\closeout\w
Hello.
\bye
";

#[test]
fn compile_writes_everything_to_outdir_and_nothing_to_the_source() {
    let c = Collection::new();
    c.write("src/doc.tex", CLEAN_DOC);

    let output = c.compile("src/doc.tex", &[]);
    assert_eq!(exit_code(&output), 0, "{output:?}");

    assert_eq!(c.names_in("src"), ["doc.tex"]);
    assert_eq!(
        c.names_in("out"),
        ["doc.aux", "doc.log", "doc.pdf", "doc.synctex.gz"]
    );

    let summary = summary_of(&output);
    assert_eq!(summary["status"], "ok");
    assert_eq!(summary["exit_code"], 0);
    assert_eq!(summary["tex_passes"], 1);
    assert_eq!(summary["errors"], serde_json::json!([]));
    assert!(same_file(&summary["pdf"], &c.path("out/doc.pdf")));
    assert!(same_file(
        &summary["synctex"],
        &c.path("out/doc.synctex.gz")
    ));
    assert!(same_file(&summary["aux"], &c.path("out/doc.aux")));
    assert!(same_file(&summary["log"], &c.path("out/doc.log")));

    let mut synctex = String::new();
    flate2::read::GzDecoder::new(File::open(c.path("out/doc.synctex.gz")).unwrap())
        .read_to_string(&mut synctex)
        .unwrap();
    assert!(synctex.starts_with("SyncTeX Version:"), "{synctex:.80}");
    assert!(synctex.contains("doc.tex"), "{synctex}");
    assert!(c.read("out/doc.log").contains("(doc.tex"));
}

#[test]
fn compile_without_keep_flags_writes_only_the_pdf_and_synctex() {
    let c = Collection::new();
    c.write("src/doc.tex", "Hello.\n\\bye\n");

    let fmt_arg = get_plain_format_arg();
    let output = run_tectonic(
        c.dir.path(),
        &[&fmt_arg, "--outdir", "out", "--synctex", "src/doc.tex"],
    );
    success_or_panic(&output);
    assert_eq!(c.names_in("out"), ["doc.pdf", "doc.synctex.gz"]);
}

#[test]
fn compile_finds_inputs_in_search_folders() {
    let c = Collection::new();
    c.write("src/style/macros.tex", "\\def\\macroa{aa}\n");
    c.write("src/style/more.tex", "\\def\\macrob{bb}\n");
    c.write("src/shared/up.tex", "\\def\\macroc{cc}\n");
    c.write(
        "src/chapters/ch.tex",
        "\\input ../shared/up.tex\n\\input macros.tex\n\\input style/more.tex\n\
         \\message{[\\macroa-\\macrob-\\macroc]}\nText.\n\\bye\n",
    );

    let output = c.compile(
        "src/chapters/ch.tex",
        &["-I", "src/style", "--search-path", "src"],
    );
    assert_eq!(exit_code(&output), 0, "{output:?}");
    assert!(c.read("out/ch.log").contains("[aa-bb-cc]"));
    assert_eq!(c.names_in("src/chapters"), ["ch.tex"]);

    // Without the folders the same document fails.
    let output = c.compile_into("out", "src/chapters/ch.tex", &[]);
    assert_eq!(exit_code(&output), 3, "{output:?}");
    let summary = summary_of(&output);
    assert_eq!(summary["status"], "tex-errors");
    assert_eq!(summary["pdf"], serde_json::Value::Null);
}

#[test]
fn compile_loads_fonts_from_a_search_folder() {
    let c = Collection::new();
    fs::create_dir_all(c.path("src/style/fonts")).unwrap();
    fs::copy(
        util::test_path(&["assets", "Inconsolatazi4-Regular.otf"]),
        c.path("src/style/fonts/Inconsolatazi4-Regular.otf"),
    )
    .unwrap();
    c.write(
        "src/chapters/ch.tex",
        "\\font\\f=\"[style/fonts/Inconsolatazi4-Regular.otf]\" at 12pt\n\\f Mono\n\\bye\n",
    );

    let output = c.compile("src/chapters/ch.tex", &["-I", "src"]);
    assert_eq!(exit_code(&output), 0, "{output:?}");

    let output = c.compile("src/chapters/ch.tex", &[]);
    assert_eq!(exit_code(&output), 3, "{output:?}");
    assert!(c.read("out/ch.log").contains("not loadable"));
}

#[test]
fn compile_reads_the_aux_file_of_another_document_from_outdir() {
    let c = Collection::new();
    c.write(
        "src/one.tex",
        "\\newwrite\\w\n\\immediate\\openout\\w=\\jobname.aux\n\
         \\immediate\\write\\w{\\string\\gdef\\string\\answer{42}}\n\\immediate\\closeout\\w\nOne.\n\\bye\n",
    );
    c.write(
        "src/two/two.tex",
        "\\input one.aux\n\\message{[ANSWER=\\answer]}\nTwo.\n\\bye\n",
    );

    let output = c.compile("src/one.tex", &[]);
    assert_eq!(exit_code(&output), 0, "{output:?}");
    assert_eq!(c.names_in("src"), ["one.tex", "two"]);

    let output = c.compile("src/two/two.tex", &[]);
    assert_eq!(exit_code(&output), 0, "{output:?}");
    assert!(c.read("out/two.log").contains("[ANSWER=42]"));
    assert_eq!(c.names_in("src/two"), ["two.tex"]);

    // Another output folder does not have it.
    fs::create_dir(c.path("elsewhere")).unwrap();
    let output = c.compile_into("elsewhere", "src/two/two.tex", &[]);
    assert_eq!(exit_code(&output), 3, "{output:?}");
}

#[test]
fn compile_starts_from_the_aux_file_of_the_previous_run() {
    let c = Collection::new();
    // The value stored in the .aux file is only known to the second pass of a first run.
    c.write(
        "src/doc.tex",
        "\\def\\val{unknown}\n\\newread\\r\n\\openin\\r=\\jobname.aux\n\
         \\ifeof\\r\\else\\closein\\r\\input \\jobname.aux \\fi\n\
         \\message{[VAL=\\val]}\n\
         \\newwrite\\w\n\\immediate\\openout\\w=\\jobname.aux\n\
         \\immediate\\write\\w{\\string\\gdef\\string\\val{known}}\n\\immediate\\closeout\\w\n\
         Text.\n\\bye\n",
    );

    let first = summary_of(&c.compile("src/doc.tex", &[]));
    assert_eq!(first["tex_passes"], 2);
    assert!(c.read("out/doc.log").contains("[VAL=known]"));

    let second = summary_of(&c.compile("src/doc.tex", &[]));
    assert_eq!(second["tex_passes"], 1);
    assert_eq!(second["status"], "ok");
}

/// Errors on lines 2, 4 and 6, the one on line 4 with a message of more than 200 columns.
fn two_errors_doc() -> String {
    format!(
        "First.\n\\undefinedone\n\n\\errmessage{{A message that a narrow log wraps: {}}}\n\n\\undefinedtwo\n\\bye\n",
        "a".repeat(250)
    )
}

#[test]
fn compile_exit_status_for_tex_errors_and_the_pdf_is_kept() {
    let c = Collection::new();
    c.write("src/doc.tex", &two_errors_doc());

    let output = c.compile("src/doc.tex", &[]);
    assert_eq!(exit_code(&output), 3, "{output:?}");
    assert_eq!(c.names_in("out"), ["doc.log", "doc.pdf", "doc.synctex.gz"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("the output files were still written"),
        "{stderr}"
    );

    let summary = summary_of(&output);
    assert_eq!(summary["status"], "tex-errors");
    assert_eq!(summary["exit_code"], 3);
    let errors = summary["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert_eq!(errors[0]["file"], "doc.tex");
    assert_eq!(errors[0]["line"], 2);
    assert_eq!(errors[0]["message"], "Undefined control sequence.");
    assert_eq!(errors[1]["line"], 4);
    assert_eq!(errors[2]["line"], 6);
}

#[test]
fn compile_halt_on_error_stops_at_the_first_error_and_writes_no_pdf() {
    let c = Collection::new();
    c.write("src/doc.tex", &two_errors_doc());

    let output = c.compile("src/doc.tex", &["--halt-on-error"]);
    assert_eq!(exit_code(&output), 3, "{output:?}");
    assert_eq!(c.names_in("out"), ["doc.log"]);
    let summary = summary_of(&output);
    assert_eq!(summary["pdf"], serde_json::Value::Null);
    assert_eq!(summary["errors"].as_array().unwrap().len(), 1);
    assert_eq!(summary["errors"][0]["line"], 2);
}

#[test]
fn compile_exit_status_for_qassatex_failures() {
    let c = Collection::new();
    c.write("src/doc.tex", CLEAN_DOC);

    // A main file that is not there.
    let output = c.compile("src/missing.tex", &[]);
    assert_eq!(exit_code(&output), 1, "{output:?}");
    let summary = summary_of(&output);
    assert_eq!(summary["status"], "failed");
    assert_eq!(summary["exit_code"], 1);
    assert!(summary["error"].as_str().unwrap().contains("missing.tex"));

    // An output folder that is not there.
    let output = c.compile_into("nowhere", "src/doc.tex", &[]);
    assert_eq!(exit_code(&output), 1, "{output:?}");

    // A search folder that is not there.
    let output = c.compile("src/doc.tex", &["-I", "nowhere"]);
    assert_eq!(exit_code(&output), 1, "{output:?}");

    // The same arguments with everything in place work.
    let output = c.compile("src/doc.tex", &["-I", "src"]);
    assert_eq!(exit_code(&output), 0, "{output:?}");
}

#[test]
fn compile_exit_status_for_bad_arguments() {
    let output = run_tectonic(Path::new("."), &["--no-such-flag", "doc.tex"]);
    assert_eq!(exit_code(&output), 2, "{output:?}");

    let output = run_tectonic(Path::new("."), &["--print-width=10", "doc.tex"]);
    assert_eq!(exit_code(&output), 2, "{output:?}");
}

#[test]
fn compile_log_has_file_line_errors_and_does_not_wrap_long_lines() {
    let c = Collection::new();
    c.write("src/doc.tex", &two_errors_doc());

    let output = c.compile("src/doc.tex", &[]);
    assert_eq!(exit_code(&output), 3, "{output:?}");
    let log = c.read("out/doc.log");
    assert!(
        log.lines()
            .any(|l| l == "doc.tex:2: Undefined control sequence."),
        "{log}"
    );
    assert!(!log.lines().any(|l| l.starts_with("! ")), "{log}");
    let long = log
        .lines()
        .find(|l| l.starts_with("doc.tex:4: A message that"))
        .unwrap_or_else(|| panic!("{log}"));
    assert!(long.ends_with("aaa."), "{long}");
    assert!(long.len() > 200, "{long}");

    // A narrow width wraps the same line.
    let output = c.compile("src/doc.tex", &["--print-width", "79"]);
    assert_eq!(exit_code(&output), 3, "{output:?}");
    let log = c.read("out/doc.log");
    assert!(log.lines().all(|l| l.len() <= 79), "{log}");
    let wrapped = log
        .lines()
        .find(|l| l.starts_with("doc.tex:4: A message that"))
        .unwrap_or_else(|| panic!("{log}"));
    assert_eq!(wrapped.len(), 79, "{log}");
}

#[test]
fn compile_never_asks_and_keeps_shell_escape_off() {
    let c = Collection::new();
    c.write(
        "src/doc.tex",
        "\\immediate\\write18{echo escaped > escaped.txt}\n\\undefinedcs\n\\read16 to \\x\nText.\n\\bye\n",
    );

    let output = run_tectonic_with_stdin(
        c.dir.path(),
        &[
            &get_plain_format_arg(),
            "--outdir",
            "out",
            "--keep-logs",
            "src/doc.tex",
        ],
        "",
    );
    assert_eq!(exit_code(&output), 3, "{output:?}");
    assert!(!c.path("escaped.txt").exists());
    assert!(!c.path("out/escaped.txt").exists());
}
