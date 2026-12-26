//! `podrelay`: the daemon of a middleware of the relays of PodUtils.

// The root of a binary keeps its modules beside it: each path names the
// directory of the binary.
#[path = "podrelay/args.rs"]
mod args;
#[path = "podrelay/conform.rs"]
mod conform;
#[path = "podrelay/cover.rs"]
mod cover;
#[path = "podrelay/door.rs"]
mod door;
#[path = "podrelay/limits.rs"]
mod limits;
#[path = "podrelay/list.rs"]
mod list;
#[path = "podrelay/manual.rs"]
mod manual;
#[path = "podrelay/mint.rs"]
mod mint;
#[path = "podrelay/resumes.rs"]
mod resumes;
#[path = "podrelay/run.rs"]
mod run;
#[path = "podrelay/site.rs"]
mod site;
#[path = "podrelay/state.rs"]
mod state;
#[path = "podrelay/token.rs"]
mod token;
#[path = "podrelay/way.rs"]
mod way;

use std::io::Write;
use std::path::PathBuf;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use pod_core::Class;

use manual::{EXIT_OK, EXIT_USAGE};

#[global_allocator]
static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;

/// Serve the DERP relay and the iroh relay of a middleware.
// The help and the manual come from the model of pod-manual: the parser of
// clap gives no help of its own.
#[derive(Parser)]
#[command(name = "podrelay", version, disable_help_flag = true, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Serve the relays until SIGTERM or SIGINT.
    Serve {
        #[command(flatten)]
        flags: args::Flags,
    },
    /// Write the unit of systemd that runs podrelay serve with these flags.
    /// Each secret file is a credential of the unit.
    PrintUnit {
        /// The absolute path of the binary in the unit.
        #[arg(long, value_name = "PATH", default_value = "/usr/local/bin/podrelay")]
        program: PathBuf,
        #[command(flatten)]
        flags: args::Flags,
    },
    /// Write one token of a scope, made from the first secret of a secret
    /// file. The file must be private.
    Mint {
        /// The scope of the token: forward or iroh.
        #[arg(long, value_name = "SCOPE")]
        scope: String,
        /// The file of the secrets, one on each line, the current one first.
        /// The first one makes the token.
        #[arg(long, value_name = "FILE")]
        secret: PathBuf,
        /// The life of the token in seconds, at most 259200 (3 days).
        #[arg(long, value_name = "SECONDS", default_value_t = token::LIFE_DEFAULT)]
        life: u64,
    },
    /// Write the documents of the relay of a host: its llms.txt, or its
    /// llms-full.txt with --full.
    Docs {
        /// Write the whole document in place of the index.
        #[arg(long)]
        full: bool,
        /// The name of the host, with its port if it has one.
        #[arg(value_name = "HOST")]
        host: String,
    },
    /// Check that each host keeps the contract of its relay: its health, its
    /// documents, its tokens, its sessions and its UDP. Each check gives one
    /// row: pass, fail or not seen.
    Conform {
        #[command(flatten)]
        args: conform::Args,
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

/// The text of the unit of `flags`.
fn print_unit(program: PathBuf, flags: &args::Flags) -> Result<String, pod_core::Failure> {
    let plan = pod_relay_serve::unit::Plan {
        program,
        args: flags.words(),
        secrets: flags.secret_files(),
        ceiling: flags.ceiling(),
        write: flags.state_paths().into_iter().map(PathBuf::from).collect(),
    };
    pod_relay_serve::unit::render(&plan)
}

fn main() {
    std::process::exit(start());
}

fn start() -> i32 {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    let manual = manual(args.first().map(String::as_str).unwrap_or("podrelay"));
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
    let failed = |e: pod_core::Failure| {
        eprintln!("podrelay: {}: {}", e.class.name(), e.chain());
        manual::code(e.class)
    };
    match cli.command {
        Cmd::Man { no_pager, roff, json, section } => {
            let section = (!section.is_empty()).then(|| section.join(" "));
            let req = pod_manual::Request { section, no_pager, roff, json };
            let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr());
            let tty = pod_manual::pager::Tty::probed();
            match pod_manual::run(&manual, &req, tty, &mut std::io::stdin().lock(), &mut out, &mut err) {
                Ok(()) => EXIT_OK,
                Err(e) => {
                    eprintln!("{e}");
                    EXIT_USAGE
                }
            }
        }
        Cmd::Mint { scope, secret, life } => match token::mint(&scope, &secret, life, pod_relay_serve::ssh::now_ms()) {
            Ok(token) => {
                let _ = writeln!(std::io::stdout(), "{token}");
                EXIT_OK
            }
            Err(e) => failed(e),
        },
        Cmd::Docs { full, host } => match site::text(&host, full) {
            Ok(text) => {
                let _ = std::io::stdout().write_all(text.as_bytes());
                EXIT_OK
            }
            Err(why) => failed(pod_core::Failure::new(pod_core::Stage::Host, Class::Internal, why)),
        },
        Cmd::Conform { args } => {
            let (hosts, options) = match conform::read(&args) {
                Ok(read) => read,
                Err(e) => return failed(e),
            };
            let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
                Ok(runtime) => runtime,
                Err(e) => return failed(pod_core::Failure::new(pod_core::Stage::Host, Class::Internal, e.to_string())),
            };
            runtime.block_on(conform::run(hosts, options, args.json))
        }
        Cmd::PrintUnit { program, flags } => match print_unit(program, &flags) {
            Ok(text) => {
                let _ = std::io::stdout().write_all(text.as_bytes());
                EXIT_OK
            }
            Err(e) => failed(e),
        },
        Cmd::Serve { flags } => {
            let runtime = match pod_alloc::runtime(tokio::runtime::Builder::new_multi_thread().enable_all()) {
                Ok(runtime) => runtime,
                Err(e) => return failed(pod_core::Failure::new(pod_core::Stage::Host, Class::Internal, e.to_string())),
            };
            match runtime.block_on(run::serve(flags)) {
                Ok(()) => EXIT_OK,
                Err(e) => failed(e),
            }
        }
    }
}

// The root of a binary keeps its modules beside it: the path names the
// directory of the binary.
#[cfg(test)]
#[path = "podrelay/tests.rs"]
mod tests;
