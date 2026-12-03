// Licensed under the MIT License.

//! The machine-readable summary printed by `qassatex compile --json`.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

use qassatex::driver::ProcessingSession;

use super::compile::Verdict;

/// One error or warning found in the log.
#[derive(Debug, Eq, PartialEq)]
pub struct Message {
    file: Option<String>,
    line: Option<u32>,
    text: String,
}

impl Message {
    fn to_json(&self) -> Value {
        json!({ "file": self.file, "line": self.line, "message": self.text })
    }
}

/// What a finished run produced and what TeX said about the document.
#[derive(Debug)]
pub struct Summary {
    files: Vec<PathBuf>,
    tex_passes: usize,
    bibtex_passes: usize,
    errors: Vec<Message>,
    warnings: Vec<Message>,
}

impl Summary {
    /// Collects the summary of a session that has run.
    pub fn new(sess: &ProcessingSession) -> Summary {
        let (errors, warnings) = sess
            .log_text()
            .map(|log| read_log(&log))
            .unwrap_or_default();
        Summary {
            files: sess.written_files().to_vec(),
            tex_passes: sess.tex_passes(),
            bibtex_passes: sess.bibtex_passes(),
            errors,
            warnings,
        }
    }

    /// The summary line for a run that failed before or while running.
    pub fn failed(reason: &str) -> Value {
        json!({ "status": "failed", "exit_code": 1, "error": reason })
    }

    /// The PDF, if one was written.
    pub fn pdf(&self) -> Option<&Path> {
        self.with_extension("pdf")
    }

    fn with_extension(&self, extension: &str) -> Option<&Path> {
        self.files
            .iter()
            .find(|f| f.extension().is_some_and(|e| e == extension))
            .map(PathBuf::as_path)
    }

    /// The summary as a JSON object.
    pub fn to_json(&self, verdict: Verdict) -> Value {
        let status = match verdict {
            Verdict::Clean => "ok",
            Verdict::TexErrors => "tex-errors",
        };
        json!({
            "status": status,
            "exit_code": verdict.exit_code(),
            "pdf": self.pdf(),
            "synctex": self.with_extension("gz"),
            "aux": self.with_extension("aux"),
            "log": self.with_extension("log"),
            "files": self.files,
            "tex_passes": self.tex_passes,
            "bibtex_passes": self.bibtex_passes,
            "errors": self.errors.iter().map(Message::to_json).collect::<Vec<_>>(),
            "warnings": self.warnings.iter().map(Message::to_json).collect::<Vec<_>>(),
        })
    }
}

/// Reads `file:line: message`, the shape TeX gives errors in file-line-error mode.
fn parse_file_line(line: &str) -> Option<(&str, u32, &str)> {
    for (colon, _) in line.match_indices(':') {
        let file = &line[..colon];
        let rest = &line[colon + 1..];
        let after_digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = &rest[..rest.len() - after_digits.len()];
        let Some(message) = after_digits.strip_prefix(": ") else {
            continue;
        };
        let names_a_file = file
            .rsplit('/')
            .next()
            .is_some_and(|name| name.contains('.'));
        if names_a_file && !file.starts_with(char::is_whitespace) {
            return Some((file, digits.parse().ok()?, message));
        }
    }
    None
}

/// Reads the one-line form of LaTeX, package and class warnings.
fn parse_warning(line: &str) -> Option<(Option<u32>, &str)> {
    let (head, rest) = line.split_once(" Warning: ")?;
    if !["LaTeX", "Package", "Class"]
        .iter()
        .any(|kind| head.starts_with(kind))
    {
        return None;
    }
    match rest.rsplit_once(" on input line ") {
        Some((text, number)) => Some((number.trim_end_matches('.').parse().ok(), text)),
        None => Some((None, rest)),
    }
}

/// Splits the log into its errors and one-line warnings.
fn read_log(log: &str) -> (Vec<Message>, Vec<Message>) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for line in log.lines() {
        if let Some((file, number, text)) = parse_file_line(line) {
            errors.push(Message {
                file: Some(file.to_owned()),
                line: Some(number),
                text: text.to_owned(),
            });
        } else if let Some(text) = line.strip_prefix("! ") {
            errors.push(Message {
                file: None,
                line: None,
                text: text.to_owned(),
            });
        } else if let Some((number, text)) = parse_warning(line) {
            warnings.push(Message {
                file: None,
                line: number,
                text: text.to_owned(),
            });
        }
    }

    (errors, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_errors_and_warnings() {
        let log = "(./a.tex\n./a.tex:174: LaTeX Error: Environment foo undefined.\n\
                   ! Emergency stop.\n\
                   LaTeX Warning: Reference `x' on page 1 undefined on input line 9.\n\
                   Overfull \\hbox (3.0pt too wide) in paragraph at lines 3--4\n";
        let (errors, warnings) = read_log(log);
        assert_eq!(
            errors,
            vec![
                Message {
                    file: Some("./a.tex".to_owned()),
                    line: Some(174),
                    text: "LaTeX Error: Environment foo undefined.".to_owned(),
                },
                Message {
                    file: None,
                    line: None,
                    text: "Emergency stop.".to_owned(),
                },
            ]
        );
        assert_eq!(
            warnings,
            vec![Message {
                file: None,
                line: Some(9),
                text: "Reference `x' on page 1 undefined".to_owned(),
            }]
        );
    }
}
