//! `pod-trial`: run a measurement from a manifest, and check its evidence.

use std::io::Write;
use std::path::{Path, PathBuf};

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use pod_trial::cli::{EXIT_OK, EXIT_USAGE, cell_line, code, lines};
use pod_trial::{Error, Manifest, evidence};

/// A line on the standard output. A closed pipe ends the output, not the
/// process with a panic.
macro_rules! out {
    ($($t:tt)*) => {{
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}

/// Run a measurement from a manifest, and check its evidence.
// The help and the manual come from the model of pod-manual: the parser of
// clap gives no help of its own.
#[derive(Parser)]
#[command(name = "pod-trial", version, disable_help_flag = true, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run each case and run of the manifest, and write the evidence into a
    /// new or empty directory.
    Run {
        /// The manifest of the measurement, a JSON file.
        #[arg(value_name = "MANIFEST")]
        manifest: PathBuf,
        /// The directory of the evidence. It must be new or empty.
        #[arg(value_name = "DIR")]
        dir: PathBuf,
    },
    /// Check the evidence in a directory against the manifest, and write
    /// one line for each case.
    Check {
        /// The manifest of the measurement, a JSON file.
        #[arg(value_name = "MANIFEST")]
        manifest: PathBuf,
        /// The directory of the evidence.
        #[arg(value_name = "DIR")]
        dir: PathBuf,
    },
    /// The manual: each command, exit code and variable. A pager shows it
    /// on a terminal.
    Man {
        /// Write the text with no pager, also on a terminal.
        #[arg(long)]
        no_pager: bool,
        /// Write the manual as a man(7) page.
        #[arg(long, conflicts_with = "json")]
        roff: bool,
        /// Write the manual as one JSON object.
        #[arg(long)]
        json: bool,
        /// One section: a command, a topic, a table of facts.
        #[arg(value_name = "SECTION")]
        section: Vec<String>,
    },
}

/// The most bytes of a manifest.
const MOST_MANIFEST: u64 = 1 << 20;

/// The bytes of the manifest at `path`. A file that is not a regular one
/// (a FIFO, a directory) or that is over [`MOST_MANIFEST`] is a manifest
/// that cannot be used.
fn read_manifest(path: &Path) -> Result<Vec<u8>, Error> {
    // One open with no wait: a FIFO at the path is refused, not waited on.
    pod_core::files::read_public(path, MOST_MANIFEST).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::NotFound(pod_core::text::file_words(path, &e)),
        std::io::ErrorKind::InvalidInput | std::io::ErrorKind::FileTooLarge => {
            Error::Config(format!("{}: {e}", path.display()))
        }
        _ => Error::Unavailable(pod_core::text::file_words(path, &e)),
    })
}

fn run(cmd: Cmd) -> Result<(), Error> {
    match cmd {
        Cmd::Run { manifest, dir } => {
            let bytes = read_manifest(&manifest)?;
            let work = Manifest::parse(&bytes)?.work;
            let summary = pod_trial::run::run(&bytes, &dir)?;
            for cell in &summary.cells {
                out!("{}", cell_line(cell, &work));
            }
            out!("wrote: {}; check it with pod-trial check", dir.display());
        }
        Cmd::Check { manifest, dir } => {
            let bytes = read_manifest(&manifest)?;
            let work = Manifest::parse(&bytes)?.work;
            let cells = pod_trial::check(&bytes, &evidence::load(&dir)?)?;
            for cell in &cells {
                out!("{}", cell_line(cell, &work));
            }
            out!("checked: {} cases; manifest SHA-256 {}", cells.len(), pod_trial::sha256_hex(&bytes));
        }
        Cmd::Man { .. } => unreachable!("main answers man"),
    }
    Ok(())
}

/// The manual of this binary, as the name of `argv[0]` shows it.
fn manual(argv0: &str) -> pod_manual::Manual {
    pod_trial::cli::manual(Cli::command()).named(argv0)
}

fn main() {
    std::process::exit(start());
}

fn start() -> i32 {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    let manual = manual(args.first().map(String::as_str).unwrap_or("pod-trial"));
    if let Some(help) = pod_manual::help::request(&manual, args.get(1..).unwrap_or(&[])) {
        return match pod_manual::help::answer(&manual, &help) {
            Ok(text) => {
                let _ = std::io::stdout().write_all(text.as_bytes());
                EXIT_OK
            }
            Err(e) => {
                eprintln!("{e}");
                EXIT_USAGE
            }
        };
    }
    let cli = match Cli::command().try_get_matches().and_then(|m| Cli::from_arg_matches(&m)) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return if e.use_stderr() { EXIT_USAGE } else { EXIT_OK };
        }
    };
    if let Cmd::Man { no_pager, roff, json, section } = cli.command {
        let section = (!section.is_empty()).then(|| section.join(" "));
        let req = pod_manual::Request { section, no_pager, roff, json };
        let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr());
        let tty = pod_manual::pager::Tty::probed();
        return match pod_manual::run(&manual, &req, tty, &mut std::io::stdin().lock(), &mut out, &mut err) {
            Ok(()) => EXIT_OK,
            Err(e) => {
                eprintln!("{e}");
                EXIT_USAGE
            }
        };
    }
    match run(cli.command) {
        Ok(()) => EXIT_OK,
        Err(e) => {
            for line in lines(&e) {
                eprintln!("{line}");
            }
            code(&e)
        }
    }
}

// The root of a binary keeps its modules beside it: the path names the
// directory of the binary.
#[cfg(test)]
#[path = "pod-trial/tests.rs"]
mod tests;
