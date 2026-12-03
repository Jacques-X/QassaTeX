//! A live-preview session in a child process, spoken to in protocol frames
//! over its stdio.

use std::{
    io::{BufReader, BufWriter},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use qassatex_preview_protocol::{
    frame,
    session::{
        CompileReport, HostRequest, InlineBytes, PageOutput, Request, Response,
        SESSION_PROTOCOL_VERSION, SessionRequest,
    },
};

use crate::{project::Project, scenario::SCALE};

/// What `\today` says in every session, so runs typeset alike.
const BUILD_DATE: u64 = 1_700_000_000;

/// What a session sends for each changed page.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum Output {
    /// Pixels drawn by MuPDF, which needs a binary built with `preview-mupdf`.
    #[default]
    Raster,
    /// Drawing instructions, which any binary sends.
    Drawing,
}

impl Output {
    /// The output an open request asks for.
    pub fn page_output(self) -> PageOutput {
        match self {
            Self::Raster => PageOutput::Raster,
            Self::Drawing => PageOutput::Drawing,
        }
    }

    /// The cargo features of the binary that serves it.
    pub fn features(self) -> Vec<String> {
        match self {
            Self::Raster => vec!["preview-mupdf".into()],
            Self::Drawing => Vec::new(),
        }
    }

    /// The pixels per bp a compile asks for, none when nothing is drawn to pixels.
    pub fn scale(self) -> Option<f32> {
        match self {
            Self::Raster => Some(SCALE),
            Self::Drawing => None,
        }
    }
}

/// What serves the session: `qassatex preview`.
pub struct Host {
    /// The binary.
    pub binary: PathBuf,
    /// The support pack it reads before the bundle.
    pub pack: PathBuf,
}

impl Host {
    /// The format name an open request gives this host.
    pub fn format(&self) -> Result<String> {
        Ok("latex".into())
    }

    fn command(&self, profile: Option<&Path>) -> Result<Command> {
        let mut command = Command::new(&self.binary);
        command
            .args([
                "preview",
                "--protocol",
                &SESSION_PROTOCOL_VERSION.to_string(),
            ])
            .arg("--pack")
            .arg(&self.pack);
        if let Some(dir) = profile {
            command.env("LLVM_PROFILE_FILE", dir.join("%m_%p.profraw"));
        }
        Ok(command)
    }
}

/// One running session.
pub struct Session {
    child: Child,
    input: BufWriter<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Session {
    /// Start a session. An instrumented host writes its profile into `profile` when it exits.
    pub fn start(host: &Host, profile: Option<&Path>) -> Result<Self> {
        let mut command = host.command(profile)?;
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .with_context(|| {
                format!(
                    "could not start {}",
                    command.get_program().to_string_lossy()
                )
            })?;
        let input = BufWriter::new(child.stdin.take().context("no stdin")?);
        let output = BufReader::new(child.stdout.take().context("no stdout")?);
        Ok(Self {
            child,
            input,
            output,
        })
    }

    /// Send a request to the open session and wait for its response.
    pub fn send(&mut self, request: SessionRequest) -> Result<Response<InlineBytes>> {
        self.exchange(&Request::Session(request))
    }

    /// Open the session on `project`, sending each changed page as `output`.
    pub fn open(&mut self, host: &Host, project: &Project, output: PageOutput) -> Result<()> {
        let root = std::path::absolute(&project.root)?;
        let request = HostRequest::Open {
            format: host.format()?,
            primary: project.primary.clone(),
            root: Some(root.to_string_lossy().into_owned()),
            raster: false,
            output: Some(output),
            build_date: Some(BUILD_DATE),
            patches: false,
            read_only: Vec::new(),
        };
        match self.exchange(&Request::Host(request))? {
            Response::Ok => Ok(()),
            other => bail!("could not open the session: {}", describe(&other)),
        }
    }

    /// Run a request that answers with a compile report.
    pub fn compile(&mut self, request: SessionRequest) -> Result<CompileReport<InlineBytes>> {
        match self.send(request)? {
            Response::Compiled(report) | Response::Passed { report, .. } => Ok(*report),
            other => bail!("expected a compile report, got {}", describe(&other)),
        }
    }

    /// Typeset what a viewport-bounded compile left, and return the page count after it.
    pub fn finish_tail(&mut self) -> Result<Option<usize>> {
        let mut pages = None;
        loop {
            match self.send(SessionRequest::ContinueTail)? {
                Response::Compiled(report) => {
                    pages = Some(report.page_count);
                    if !report.tail_pending {
                        return Ok(pages);
                    }
                }
                Response::Idle => return Ok(pages),
                other => bail!("expected the tail, got {}", describe(&other)),
            }
        }
    }

    /// The page a source line (zero-based) typeset onto, or the first page if it found none.
    pub fn page_of(&mut self, path: &str, line: usize) -> Result<usize> {
        Ok(
            match self.send(SessionRequest::ForwardSearch {
                path: path.into(),
                line: line + 1,
            })? {
                Response::Located {
                    rect: Some(rect), ..
                } => rect.page_index,
                _ => 0,
            },
        )
    }

    fn exchange(&mut self, request: &Request<InlineBytes>) -> Result<Response<InlineBytes>> {
        frame::write_message(&mut self.input, request)?;
        frame::read_message(&mut self.output)?.context("the session closed its output")
    }

    /// Shut the session down and wait for the host to exit.
    pub fn finish(mut self) -> Result<()> {
        self.exchange(&Request::Host(HostRequest::Shutdown))?;
        drop(self.input);
        let status = self.child.wait()?;
        if !status.success() {
            bail!("the session host exited with {status}");
        }
        Ok(())
    }
}

/// A response's status and message, for an error.
pub fn describe(response: &Response<InlineBytes>) -> String {
    match response {
        Response::Error { message } => format!("error: {message}"),
        other => serde_json::to_value(other)
            .ok()
            .and_then(|value| {
                value
                    .get("status")
                    .and_then(|status| status.as_str())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "an unexpected response".into()),
    }
}
