//! `podportal`: WebSockets, each copied to a fixed TCP target.

// The root of a binary keeps its modules beside it: each path names the
// directory of the binary.
#[path = "podportal/args.rs"]
mod args;
#[path = "podportal/board.rs"]
mod board;
#[cfg(unix)]
#[path = "podportal/connect.rs"]
mod connect;
#[cfg(target_os = "linux")]
#[path = "podportal/kin.rs"]
mod kin;
#[cfg(not(target_os = "linux"))]
#[path = "podportal/kin_none.rs"]
mod kin;
#[path = "podportal/log.rs"]
mod log;
#[path = "podportal/manual.rs"]
mod manual;
#[path = "podportal/memory.rs"]
mod memory;
#[path = "podportal/node.rs"]
mod node;
#[cfg(target_os = "linux")]
#[path = "podportal/replace.rs"]
mod replace;
#[cfg(not(target_os = "linux"))]
#[path = "podportal/replace_none.rs"]
mod replace;
#[path = "podportal/road.rs"]
mod road;
#[path = "podportal/run.rs"]
mod run;
#[path = "podportal/start.rs"]
mod start;
#[cfg(target_os = "linux")]
#[path = "podportal/supervise.rs"]
mod supervise;

use std::io::Write;
use std::path::PathBuf;

use clap::{CommandFactory, Parser, Subcommand};
use pod_core::{Class, Failure, Stage};

use manual::{EXIT_OK, EXIT_USAGE};

#[global_allocator]
static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;

/// Copy each WebSocket to a fixed local TCP target, or be the node of a pair.
// The help and the manual come from the model of pod-manual: the parser of
// clap gives no help of its own.
#[derive(Parser)]
#[command(name = "podportal", version, disable_help_flag = true, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
#[command(defer = true)]
enum Cmd {
    /// Serve WebSockets until SIGTERM or SIGINT.
    Serve {
        #[command(flatten)]
        flags: Box<args::Flags>,
    },
    /// Show the state of a server: its targets, its connections and its
    /// refusals.
    Status {
        /// The path that --status-socket of the server has.
        #[arg(long, value_name = "PATH", required = true)]
        socket: PathBuf,
        /// Write the state as one JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Be the node of a pair: stand at its relay, and give each session of an
    /// operator to a local target. It needs no open port.
    Node {
        #[command(flatten)]
        flags: Box<node::NodeFlags>,
    },
    /// Carry one session to the node of a pair on the standard input and output,
    /// as an SSH ProxyCommand.
    #[cfg(unix)]
    Connect {
        #[command(flatten)]
        flags: Box<connect::ConnectFlags>,
    },
    /// Check one owner file as a connection does, and write the code: ok,
    /// or the code of the refusal.
    CheckOwner {
        /// The owner file.
        #[arg(value_name = "FILE")]
        file: PathBuf,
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

/// The manual of this binary, as the name of `argv[0]` shows it.
fn manual(argv0: &str) -> pod_manual::Manual {
    manual::manual(Cli::command()).named(argv0)
}

fn main() {
    // First, while the process has one thread: the token leaves the
    // environment before anything else runs.
    let given = args::Given::take();
    std::process::exit(start(given));
}

/// Write `text` to the standard output. A reader that went away is no
/// failure.
fn say(text: &str) -> Result<(), Failure> {
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            Err(Failure::caused(Stage::Host, Class::IoErr, "writing to the standard output", e))
        }
        _ => Ok(()),
    }
}

/// The words of a failure on the error output, and its exit code.
fn failed(e: &Failure) -> i32 {
    eprintln!("podportal: {}: {}", e.class.name(), e.chain());
    manual::code(e.class)
}

fn start(given: args::Given) -> i32 {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    let manual = || manual(args.first().map(String::as_str).unwrap_or("podportal"));
    if let Some(answer) = pod_manual::help::on_request(args.get(1..).unwrap_or(&[]), manual) {
        return match answer {
            Ok(text) => say(&text).map_or_else(|e| failed(&e), |()| EXIT_OK),
            Err(e) => {
                eprintln!("{e}");
                EXIT_USAGE
            }
        };
    }
    let cli: Cli = match pod_manual::clap::parse(&mut Cli::command(), std::env::args_os()) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return if e.use_stderr() { EXIT_USAGE } else { EXIT_OK };
        }
    };
    let done = match cli.command {
        Cmd::Man { no_pager, roff, json, section } => {
            let section = (!section.is_empty()).then(|| section.join(" "));
            let req = pod_manual::Request { section, no_pager, roff, json };
            let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr());
            let tty = pod_manual::pager::Tty::probed();
            return match pod_manual::run(&manual(), &req, tty, &mut std::io::stdin().lock(), &mut out, &mut err) {
                Ok(()) => EXIT_OK,
                Err(e) => {
                    eprintln!("{e}");
                    EXIT_USAGE
                }
            };
        }
        Cmd::Serve { flags } if flags.supervise => kin::run(&flags, given),
        Cmd::Serve { flags } => run::serve(&flags, given),
        Cmd::Status { socket, json } => board::ask(&socket, json).and_then(|text| say(&text)).map(|()| EXIT_OK),
        Cmd::Node { flags } => node::run(&flags, given.pair),
        #[cfg(unix)]
        Cmd::Connect { flags } => connect::run(&flags, given.pair),
        Cmd::CheckOwner { file } => return check_owner(&file),
    };
    done.unwrap_or_else(|e| failed(&e))
}

/// The code of the owner file on the standard output, its sentence on the
/// error output, and the exit code of its class.
fn check_owner(file: &std::path::Path) -> i32 {
    let checked = pod_portal::Owner::read(file).and_then(|owner| owner.check());
    let (word, code) = match checked {
        Ok(_) => ("ok", EXIT_OK),
        Err(code) => {
            eprintln!("podportal: {}", code.sentence());
            (code.name(), manual::code(code.class()))
        }
    };
    say(&format!("{word}\n")).map_or_else(|e| failed(&e), |()| code)
}

// The root of a binary keeps its modules beside it: the path names the
// directory of the binary.
#[cfg(test)]
#[path = "podportal/tests.rs"]
mod tests;
