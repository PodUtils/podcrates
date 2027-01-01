//! The checks of pod-manual over the manual of `podlab`: the text rules,
//! the parser, the generated files, the variables and the exit codes.

use std::path::{Path, PathBuf};

use pod_manual::check::{assert_none, exit_codes, generated, help, model, texts, variables};
use pod_manual::{Manual, llms, roff, scan};

fn manual() -> Manual {
    super::cli::manual("podlab")
}

fn dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The generated files of the repository, each with its text now.
fn generated_files() -> Vec<(PathBuf, String)> {
    let m = manual().for_repository();
    vec![
        (dir().join("man/podlab.1"), roff::render(&m)),
        (dir().join("man/podlab.bash"), pod_manual::completion::bash(&m)),
        (dir().join("man/llms.txt"), llms::index(&m, &pod_lab::manual::docs(), pod_lab::manual::DOCS_BASE)),
    ]
}

const WRITE: &str = "run cargo test -p pod-lab --features cli -- --ignored write_the_generated_files";

#[test]
fn each_text_of_the_manual_keeps_the_rules() {
    let m = manual();
    assert_none(texts(&m));
    assert_none(model(&m));
    assert!(m.commands.len() >= 5, "{} commands", m.commands.len());
}

/// The model and the parser of clap agree. The binary answers `-h` and
/// `--help` of each command itself, from the model.
#[test]
fn the_manual_agrees_with_the_parser() {
    let settings = pod_lab::Settings::default();
    assert_none(pod_manual::clap::all_flags_agree_with(&manual(), super::cli::command(), |path, parser| {
        if path.is_empty() {
            for flag in settings.child_flags() {
                parser
                    .flags
                    .push(pod_manual::check::ParserFlag { spellings: vec![flag.to_owned()], takes_value: true });
            }
        }
    }));
}

#[test]
fn the_parser_enforces_the_rules() {
    use pod_manual::clap::{RuleInputs, rule_contracts};
    let ip = std::net::Ipv6Addr::LOCALHOST.to_string();
    let networks = [("--network", "example:80"), ("--network-literal", ip.as_str())];
    assert_none(rule_contracts(&manual(), super::cli::command(), |c| match c.name().as_str() {
        "check" => RuleInputs { args: &["sample"], values: &networks, ..RuleInputs::default() },
        "run" => {
            RuleInputs { args: &["sample", "--", "sample"], values: &[("--serve", "12345")], ..RuleInputs::default() }
        }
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
        scan::exit_constants(include_str!("../../codes.rs"), "EXIT_").into_iter().map(|(_, n)| n).collect();
    assert!(given.len() >= 7, "{given:?}");
    assert_none(exit_codes(&manual(), &given));
}

/// The help of each command, as the binary answers `-h`.
#[test]
fn the_help_of_each_command_comes_from_the_model() {
    let m = manual();
    assert_none(help(&m));
    let root = m.root().expect("the root");
    assert!(root.groups.len() >= 3 && root.lead.len() >= 3, "{root:?}");
}

/// The rules of the manual are the rules of the parser: podlab's parser has
/// one conflict, the three `requires` of the targets of `check` and the
/// `requires` of `--serve-ca` (its required arguments, the argument after
/// `--` and the port of `--allow-connect` are no needs), and a `requires`
/// added to it is in the manual.
#[test]
fn the_rules_of_the_manual_are_the_rules_of_the_parser() {
    use pod_manual::Rule;
    let rules = |m: &pod_manual::Manual| -> Vec<(String, Rule)> {
        m.commands.iter().flat_map(|c| c.rules.iter().map(|r| (c.name(), r.clone()))).collect()
    };
    let conflict = Rule::Excludes { flags: vec!["--json".into(), "--roff".into()] };
    let needs = |flag: &str| {
        (
            "check".to_string(),
            Rule::Needs { flag: flag.into(), value: None, needs: vec!["--network".into()], one: false },
        )
    };
    assert_eq!(
        rules(&manual()),
        [
            needs("--network-other"),
            needs("--network-literal"),
            needs("--network-closed"),
            (
                "run".to_string(),
                Rule::Needs { flag: "--serve-ca".into(), value: None, needs: vec!["--serve".into()], one: false }
            ),
            ("man".to_string(), conflict.clone())
        ]
    );
    let mut cmd = super::cli::command();
    cmd.build();
    // Keep the indices of the built arguments.
    let cmd = cmd.mut_subcommands(|c| {
        c.mut_args(|a| match a.get_id().as_str() {
            "allow_connect" => a.requires("partial"),
            "section" => a.requires("no_pager"),
            _ => a,
        })
    });
    let needs =
        |flag: &str, need: &str| Rule::Needs { flag: flag.into(), value: None, needs: vec![need.into()], one: false };
    let check = |flag: &str| ("check".to_string(), needs(flag, "--network"));
    let want = [
        check("--network-other"),
        check("--network-literal"),
        check("--network-closed"),
        ("run".to_string(), needs("--allow-connect", "--partial")),
        ("run".to_string(), needs("--serve-ca", "--serve")),
        ("man".to_string(), conflict),
        ("man".to_string(), needs("SECTION", "--no-pager")),
    ];
    assert_eq!(rules(&pod_lab::manual::manual(cmd)), want);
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
    start::assert_one_command::<super::cli::Cli>(&["podlab", "check", "sample"]);
}
