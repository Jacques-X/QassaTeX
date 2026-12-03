//! Timings of the editing session for each document.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Result, bail};

use crate::{
    corpus, scenario,
    session::{Host, Output},
};

/// What a keystroke has to fit in to feel immediate, one frame at 60 Hz.
const FRAME: Duration = Duration::from_millis(16);

/// Run the session `rounds` times on each document and print the fastest of each step.
pub fn run(host: &Host, documents: &[PathBuf], rounds: usize, output: Output) -> Result<()> {
    println!(
        "{:<32} {:>6} {:>8} {:>8} {:>8} {:>9} {:>9} {:>9} {:>9} {:>8}",
        "document",
        "pages",
        "cold",
        "tail",
        "full",
        "key med",
        "key p90",
        "key max",
        "key tail",
        "export"
    );
    let mut failed = 0;
    let mut within_frame = 0;
    for path in documents {
        match fastest(host, path, rounds, output) {
            Ok(row) => {
                within_frame += usize::from(row.keystroke.slowest <= FRAME);
                println!(
                    "{:<32} {:>6} {:>8} {:>8} {:>8} {:>9} {:>9} {:>9} {:>9} {:>8}",
                    label(path),
                    row.pages,
                    ms(row.cold),
                    ms(row.tail),
                    ms(row.full_pass),
                    ms(row.keystroke.median),
                    ms(row.keystroke.p90),
                    ms(row.keystroke.slowest),
                    ms(row.keystroke_tail),
                    ms(row.export)
                );
            }
            Err(error) => {
                failed += 1;
                println!("{:<32} failed: {error:#}", label(path));
            }
        }
    }
    println!(
        "milliseconds, fastest of {rounds} rounds, keystrokes as the median, 90th percentile and slowest of each round"
    );
    println!("{}", measured(output));
    println!(
        "slowest keystroke within one frame ({} ms) on {within_frame} of {} documents",
        FRAME.as_millis(),
        documents.len() - failed
    );
    if failed > 0 {
        bail!("{failed} of {} documents failed", documents.len());
    }
    Ok(())
}

/// What the times cover.
fn measured(output: Output) -> &'static str {
    match output {
        Output::Drawing => {
            "measured: engine time until the changed pages' drawings are ready, without drawing them on screen"
        }
        Output::Raster => "measured: engine time and MuPDF drawing the changed pages to pixels",
    }
}

fn fastest(host: &Host, path: &Path, rounds: usize, output: Output) -> Result<Row> {
    let round = || -> Result<Row> {
        Ok(Row::from(scenario::run(
            host,
            corpus::open(path)?,
            None,
            output,
        )?))
    };
    let mut best = round()?;
    for _ in 1..rounds {
        best = best.fastest(&round()?);
    }
    Ok(best)
}

/// The last two parts of a path, enough to tell `paper/main.tex` from `thesis/main.tex`.
fn label(path: &Path) -> String {
    let parts: Vec<_> = path.components().rev().take(2).collect();
    parts
        .iter()
        .rev()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

struct Row {
    pages: usize,
    cold: Duration,
    tail: Duration,
    full_pass: Duration,
    keystroke: Keystrokes,
    keystroke_tail: Duration,
    export: Duration,
}

/// How long a run's keystrokes took.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Keystrokes {
    median: Duration,
    p90: Duration,
    slowest: Duration,
}

impl Keystrokes {
    fn of(mut durations: Vec<Duration>) -> Self {
        durations.sort();
        let at = |index: usize| durations.get(index).copied().unwrap_or_default();
        Self {
            median: at(durations.len() / 2),
            // Nearest rank: the smallest time that at least 90 % of the keystrokes did not exceed.
            p90: at((durations.len() * 9).div_ceil(10).saturating_sub(1)),
            slowest: at(durations.len().saturating_sub(1)),
        }
    }

    fn fastest(self, other: Self) -> Self {
        Self {
            median: self.median.min(other.median),
            p90: self.p90.min(other.p90),
            slowest: self.slowest.min(other.slowest),
        }
    }
}

impl From<scenario::Timings> for Row {
    fn from(timings: scenario::Timings) -> Self {
        Self {
            pages: timings.pages,
            cold: timings.cold,
            tail: timings.tail,
            full_pass: timings.full_pass,
            keystroke: Keystrokes::of(timings.keystrokes),
            keystroke_tail: Keystrokes::of(timings.keystroke_tails).median,
            export: timings.export,
        }
    }
}

impl Row {
    fn fastest(&self, other: &Self) -> Self {
        Self {
            pages: self.pages,
            cold: self.cold.min(other.cold),
            tail: self.tail.min(other.tail),
            full_pass: self.full_pass.min(other.full_pass),
            keystroke: self.keystroke.fastest(other.keystroke),
            keystroke_tail: self.keystroke_tail.min(other.keystroke_tail),
            export: self.export.min(other.export),
        }
    }
}

fn ms(duration: Duration) -> String {
    format!("{:.1}", duration.as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Keystrokes;

    fn millis(values: &[u64]) -> Vec<Duration> {
        values.iter().copied().map(Duration::from_millis).collect()
    }

    #[test]
    fn keystroke_statistics_are_order_independent_nearest_ranks() {
        let twelve = Keystrokes::of(millis(&[9, 3, 7, 5, 11, 4, 6, 8, 10, 2, 40, 1]));
        assert_eq!(twelve.median, Duration::from_millis(7));
        assert_eq!(twelve.p90, Duration::from_millis(11));
        assert_eq!(twelve.slowest, Duration::from_millis(40));

        let ten = Keystrokes::of(millis(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
        assert_eq!(ten.p90, Duration::from_millis(9));
        assert_eq!(ten.slowest, Duration::from_millis(10));
    }

    #[test]
    fn no_keystrokes_take_no_time() {
        let none = Keystrokes::of(Vec::new());
        assert_eq!(none.median, Duration::ZERO);
        assert_eq!(none.p90, Duration::ZERO);
        assert_eq!(none.slowest, Duration::ZERO);
    }

    #[test]
    fn the_best_of_rounds_is_taken_per_statistic() {
        let slow_start = Keystrokes::of(millis(&[5, 6, 30]));
        let steady = Keystrokes::of(millis(&[7, 8, 9]));
        let best = slow_start.fastest(steady);
        assert_eq!(best.median, Duration::from_millis(6));
        assert_eq!(best.slowest, Duration::from_millis(9));
    }
}
