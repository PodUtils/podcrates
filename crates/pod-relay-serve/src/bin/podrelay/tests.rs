//! The checks of pod-manual over the manual of `podrelay`, and the unit of
//! `podrelay print-unit`.

use std::path::{Path, PathBuf};

use clap::{CommandFactory as _, FromArgMatches as _};

use pod_manual::check::{assert_none, exit_codes, generated, help, model, texts, variables};
use pod_manual::{Manual, llms, roff, scan};

fn manual() -> Manual {
    super::manual("podrelay")
}

fn dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn generated_files() -> Vec<(PathBuf, String)> {
    let m = manual().for_repository();
    vec![
        (dir().join("man/podrelay.1"), roff::render(&m)),
        (dir().join("man/podrelay.bash"), pod_manual::completion::bash(&m)),
        (dir().join("man/llms.txt"), llms::index(&m, &super::manual::docs(), super::manual::DOCS_BASE)),
    ]
}

const WRITE: &str = "run cargo test -p pod-relay-serve --features cli -- --ignored write_the_generated_files";

#[test]
fn each_text_of_the_manual_keeps_the_rules() {
    let m = manual();
    assert_none(texts(&m));
    assert_none(model(&m));
    let names: Vec<_> = m.commands.iter().map(|c| c.name()).collect();
    for name in ["serve", "print-unit", "mint", "docs", "conform", "man"] {
        assert!(names.iter().any(|n| n == name), "{name} is not a command of the manual: {names:?}");
    }
    assert_eq!(names.len(), 7, "{names:?}");
}

#[test]
fn the_manual_agrees_with_the_parser() {
    assert_none(pod_manual::clap::all_flags_agree(&manual(), super::Cli::command()));
}

#[test]
fn the_parser_enforces_the_rules() {
    use pod_manual::clap::{RuleInputs, rule_contracts};
    assert_none(rule_contracts(&manual(), super::Cli::command(), |c| match c.name().as_str() {
        "serve" | "print-unit" => RuleInputs { args: &["--name", "example"], ..RuleInputs::default() },
        _ => RuleInputs::default(),
    }));
}

#[test]
fn the_generated_files_equal_the_model() {
    for (path, want) in generated_files() {
        assert_none(generated(&path, &want, WRITE));
    }
}

/// Writes the generated files from the model.
#[test]
#[ignore = "it writes the files of the repository"]
fn write_the_generated_files() {
    std::fs::create_dir_all(dir().join("man")).unwrap();
    for (path, want) in generated_files() {
        std::fs::write(&path, want).unwrap();
    }
}

/// Each variable that the code reads or sets is a fact, and each fact is
/// in the code; the pager of pod-manual reads its own.
#[test]
fn each_variable_of_the_code_is_a_fact() {
    let mut sources = scan::rust_sources(&[scan::src(env!("CARGO_MANIFEST_DIR"))]);
    sources.push((PathBuf::from("pod-manual/src/pager.rs"), scan::non_test(pod_manual::pager::SOURCE)));
    assert_none(variables(&manual(), &sources, &[]));
}

#[test]
fn each_exit_code_has_a_fact() {
    let given: Vec<i32> =
        scan::exit_constants(include_str!("manual.rs"), "EXIT_").into_iter().map(|(_, n)| n).collect();
    assert_eq!(given, [0, 1, 64, 69, 78]);
    assert_none(exit_codes(&manual(), &given));
}

#[test]
fn the_parser_takes_each_example() {
    assert_none(pod_manual::clap::examples_parse(&manual(), super::Cli::command()));
}

#[test]
fn the_help_of_each_command_comes_from_the_model() {
    let m = manual();
    assert_none(help(&m));
    let root = m.root().expect("the root");
    assert!(root.groups.len() >= 2 && root.lead.len() >= 2, "{root:?}");
}

fn parse(words: &[&str]) -> super::Cmd {
    let argv = std::iter::once("podrelay").chain(words.iter().copied());
    let matches = super::Cli::command().try_get_matches_from(argv).expect("the words parse");
    super::Cli::from_arg_matches(&matches).expect("the words parse").command
}

/// The unit runs `serve` with the same flags, and gives each secret file
/// as a credential: no path of a secret is in `ExecStart`, and the words of
/// `ExecStart` parse to the same flags.
#[test]
fn print_unit_keeps_each_secret_file_out_of_exec_start() {
    let words = [
        "print-unit",
        "--name",
        "mw-1.ts.example",
        "--name",
        "mw-1.iroh.example",
        "--cert",
        "/etc/podrelay/chain.pem",
        "--key",
        "/etc/podrelay/key.pem",
        "--iroh-secret",
        "/etc/podrelay/iroh-secrets",
        "--derp-keys-url",
        "https://ts.example/v1/middleware/derp-keys",
        "--derp-keys-token",
        "/etc/podrelay/derp-bearer",
        "--http",
        "off",
    ];
    let super::Cmd::PrintUnit { program, flags } = parse(&words) else { panic!("not print-unit") };
    let text = super::print_unit(program, &flags).expect("a unit");
    let exec = text.lines().find_map(|l| l.strip_prefix("ExecStart=")).expect("ExecStart");
    for secret in ["key.pem", "iroh-secrets", "derp-bearer"] {
        assert!(!exec.contains(secret), "{exec}");
        assert!(text.contains(&format!(":/etc/podrelay/{secret}\n")), "{secret}: {text}");
    }
    let again: Vec<&str> = exec.split(' ').skip(1).collect();
    let super::Cmd::Serve { flags: back } = parse(&again) else { panic!("not serve: {exec}") };
    assert_eq!(back.words(), flags.words());
    assert!(text.contains("Environment=\"PODRELAY_IROH_SECRET_FILE=/run/credentials/podrelay.service/iroh-secret\"\n"));
}

/// The unit keeps each limit of a session that its owner set: a middleware
/// with a cap has it after each start.
#[test]
fn print_unit_keeps_each_limit_of_a_session() {
    let limits = "--max-session-mib 64 --reverse-queue-mib 16 --session-hours 24 --idle 60 --keepalive 20 --connect 5";
    let line = format!("print-unit --name mw-1.ssh.example --acme {limits}");
    let words: Vec<&str> = line.split(' ').collect();
    let super::Cmd::PrintUnit { program, flags } = parse(&words) else { panic!("not print-unit") };
    let text = super::print_unit(program, &flags).expect("a unit");
    let exec = text.lines().find_map(|l| l.strip_prefix("ExecStart=")).expect("ExecStart");
    assert!(exec.contains(limits), "{exec}");
    let again: Vec<&str> = exec.split(' ').skip(1).collect();
    let super::Cmd::Serve { flags: back } = parse(&again) else { panic!("not serve: {exec}") };
    assert_eq!(back.limits.given(), flags.limits.given());
}

#[test]
fn a_file_of_secrets_holds_one_on_each_line_the_current_first() {
    let a = "a".repeat(32);
    let b = "b".repeat(40);
    assert_eq!(super::args::parse_secrets(&format!("{a}\n\n  {b}  \n")).unwrap().len(), 2);
    assert!(super::args::parse_secrets("\n \n").unwrap_err().contains("no secret"));
    assert!(super::args::parse_secrets(&format!("{a}\nshort\n")).unwrap_err().starts_with("line 2: "));
}

/// The binary has the allocator that ships: the allocator says it, not a feature.
#[test]
fn the_binary_runs_on_the_allocator_that_ships() {
    assert_eq!(pod_alloc::secure_level(), pod_alloc::SHIPS);
}

#[path = "../../../../pod-manual/tests/common/start.rs"]
mod start;

#[test]
fn a_small_command_builds_only_its_arguments() {
    start::assert_one_command::<super::Cli>(&["podrelay", "docs", "sample"]);
}
