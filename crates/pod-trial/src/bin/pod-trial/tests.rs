//! The checks of pod-manual over the manual of `pod-trial`: the text
//! rules, the parser, the generated files, the variables and the exit
//! codes; and the read of a manifest.

use std::path::{Path, PathBuf};

use clap::CommandFactory as _;

use pod_manual::check::{assert_none, exit_codes, generated, help, model, texts, variables};
use pod_manual::{Manual, llms, roff, scan};

fn manual() -> Manual {
    super::manual("pod-trial")
}

fn dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The generated files of the repository, each with its text now.
fn generated_files() -> Vec<(PathBuf, String)> {
    let m = manual().for_repository();
    vec![
        (dir().join("man/pod-trial.1"), roff::render(&m)),
        (dir().join("man/pod-trial.bash"), pod_manual::completion::bash(&m)),
        (dir().join("man/llms.txt"), llms::index(&m, &pod_trial::cli::docs(), pod_trial::cli::DOCS_BASE)),
    ]
}

const WRITE: &str = "run cargo test -p pod-trial --features cli -- --ignored write_the_generated_files";

#[test]
fn each_text_of_the_manual_keeps_the_rules() {
    let m = manual();
    assert_none(texts(&m));
    assert_none(model(&m));
    assert_eq!(m.commands.len(), 4, "{:?}", m.commands.iter().map(|c| c.name()).collect::<Vec<_>>());
}

/// The model and the parser of clap agree. The binary answers `-h` and
/// `--help` of each command itself, from the model.
#[test]
fn the_manual_agrees_with_the_parser() {
    let m = manual();
    assert_none(pod_manual::clap::all_flags_agree(&m, super::Cli::command()));
    assert_none(pod_manual::clap::rule_contracts(&m, super::Cli::command(), |_| Default::default()));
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

/// Each exit code that the code gives has a fact, and each fact of one code
/// is a code that it gives.
#[test]
fn each_exit_code_has_a_fact() {
    let given: Vec<i32> =
        scan::exit_constants(include_str!("../../cli.rs"), "EXIT_").into_iter().map(|(_, n)| n).collect();
    assert_eq!(given, [0, 64, 66, 69, 73, 77, 78]);
    assert_none(exit_codes(&manual(), &given));
}

/// The parser takes each example of the manual.
#[test]
fn the_parser_takes_each_example() {
    assert_none(pod_manual::clap::examples_parse(&manual(), super::Cli::command()));
}

/// The help of each command, as the binary answers `-h`.
#[test]
fn the_help_of_each_command_comes_from_the_model() {
    let m = manual();
    assert_none(help(&m));
    let root = m.root().expect("the root");
    assert!(root.groups.len() >= 3 && root.lead.len() >= 3, "{root:?}");
}

/// The rules of the manual are the rules of the parser: the parser of
/// pod-trial has one conflict (`--json` and `--roff` of `man`), and a
/// `requires` added to the parser is in the manual.
#[test]
fn the_rules_of_the_manual_are_the_rules_of_the_parser() {
    use pod_manual::Rule;
    let rules = |m: &Manual| -> Vec<(String, Rule)> {
        m.commands.iter().flat_map(|c| c.rules.iter().map(|r| (c.name(), r.clone()))).collect()
    };
    let conflict = ("man".to_string(), Rule::Excludes { flags: vec!["--json".into(), "--roff".into()] });
    assert_eq!(rules(&manual()), std::slice::from_ref(&conflict));
    let mut cmd = super::Cli::command();
    cmd.build();
    let cmd =
        cmd.mut_subcommand("man", |c| c.mut_args(|a| if a.get_id() == "section" { a.requires("no_pager") } else { a }));
    let needs = Rule::Needs { flag: "SECTION".into(), value: None, needs: vec!["--no-pager".into()], one: false };
    assert_eq!(rules(&pod_trial::cli::manual(cmd)), [conflict, ("man".to_string(), needs)]);
}

/// A FIFO with no writer at the path of a manifest is refused at once, not
/// waited on.
#[cfg(unix)]
#[test]
fn a_fifo_at_the_manifest_s_path_is_refused_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("manifest.json");
    pod_testkit::fifo::make(&fifo);
    let at = fifo.clone();
    let err = pod_testkit::fifo::within(&fifo, move || super::read_manifest(&at).map(drop)).unwrap_err();
    assert_eq!(err.class(), pod_core::Class::Config);
    assert!(err.why().contains("not a regular file"), "{}", err.why());
}

#[path = "../../../../pod-manual/tests/common/start.rs"]
mod start;

#[test]
fn a_small_command_builds_only_its_arguments() {
    start::assert_one_command::<super::Cli>(&["pod-trial", "check", "missing", "out"]);
}
