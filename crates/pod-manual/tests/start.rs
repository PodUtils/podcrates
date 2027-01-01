//! Count the command builders. A version builds none of them.
#![cfg(feature = "clap")]

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::OsString;

use clap::{CommandFactory, Parser, Subcommand};
use pod_manual::clap::parse;

thread_local! {
    static BUILT: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) };
}

fn count(name: &'static str) -> clap::builder::StringValueParser {
    BUILT.with_borrow_mut(|built| built.insert(name));
    clap::builder::StringValueParser::new()
}

#[derive(Parser, Debug)]
#[command(version)]
struct Cli {
    #[arg(long, global = true)]
    profile: Option<String>,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand, Debug)]
#[command(defer = true)]
enum Cmd {
    #[command(alias = "go")]
    Mux {
        #[arg(long, value_parser = count("mux"))]
        mode: Option<String>,
        #[command(subcommand)]
        command: Action,
    },
    #[command(hide = true)]
    Internal {
        #[arg(value_parser = count("internal"))]
        path: String,
    },
    Completion {
        #[arg(value_parser = count("completion"))]
        shell: String,
    },
}

#[derive(Subcommand, Debug)]
#[command(defer = true)]
enum Action {
    Exec {
        #[arg(value_parser = count("exec"))]
        word: String,
    },
    Open {
        #[arg(value_parser = count("open"))]
        file: String,
    },
}

#[test]
fn only_the_selected_path_builds_arguments() {
    for (args, builds, ok) in [
        ("mux exec a", 2, true),
        ("--version", 0, false),
        ("--help", 5, false),
        ("help mux exec", 5, false),
        ("--profile internal go exec -- --help", 2, true),
        ("mux --help", 5, false),
        ("mux exex", 5, false),
        ("mux exec", 5, false),
        ("mux exec --wrong", 5, false),
        ("internal a", 5, true),
        ("completion bash", 5, true),
    ] {
        BUILT.with_borrow_mut(BTreeSet::clear);
        let argv = std::iter::once("app").chain(args.split_whitespace()).map(OsString::from);
        let result = parse::<Cli>(&mut Cli::command(), argv);
        assert_eq!(result.is_ok(), ok, "{args}: {result:?}");
        assert_eq!(BUILT.with_borrow(BTreeSet::len), builds, "{args}");
    }
}
