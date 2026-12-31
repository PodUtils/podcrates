//! Parse the same tables that the writers use.
#![cfg(feature = "parser")]

use pod_manual::{Arg, Command, Flag, Manual, Rule};

#[test]
fn the_model_drives_values_aliases_and_rules() {
    let child = Command {
        path: vec!["send".into()],
        aliases: vec!["put".into()],
        args: vec![Arg { name: "FILE".into(), required: true, many: true, ..Arg::default() }],
        flags: vec![
            Flag {
                short: Some('m'),
                value: Some("MODE".into()),
                values: vec!["one".into(), "two".into()],
                default: Some("one".into()),
                ..Flag::long("mode", "")
            },
            Flag { value: Some("VALUE".into()), repeatable: true, ..Flag::long("tag", "") },
            Flag::long("left", ""),
            Flag::long("right", ""),
        ],
        rules: vec![
            Rule::Needs {
                flag: "-m".into(),
                value: Some("two".into()),
                one: true,
                needs: vec!["--left".into(), "--right".into()],
            },
            Rule::Excludes { flags: vec!["--left".into(), "--right".into()] },
        ],
        ..Command::default()
    };
    let manual = Manual { name: "sample".into(), commands: vec![Command::default(), child], ..Manual::default() };
    let cmd = pod_manual::clap::from_model(&manual).unwrap();
    let parse = |words: &str| cmd.clone().try_get_matches_from(words.split_whitespace());
    let m = parse("sample put -m two --right --tag a --tag b -- f g").unwrap();
    let sub = m.subcommand_matches("send").unwrap();
    assert_eq!(sub.get_many::<String>("--tag").unwrap().collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(sub.get_many::<String>("FILE").unwrap().collect::<Vec<_>>(), ["f", "g"]);
    assert!(parse("sample send f").is_ok());
    for words in ["send", "send -m two f", "send -m bad f", "send --left --right f", "send --missing f"] {
        assert!(parse(&format!("sample {words}")).is_err(), "{words}");
    }
}

#[test]
fn contracts_detect_a_rule_on_only_one_side() {
    let cmd = clap::Command::new("sample")
        .arg(clap::Arg::new("a").long("a").action(clap::ArgAction::SetTrue))
        .arg(clap::Arg::new("b").long("b").action(clap::ArgAction::SetTrue));
    let strict = cmd.clone().mut_arg("a", |a| a.conflicts_with("b"));
    let m = pod_manual::clap::read(strict.clone());
    let probe = |c| pod_manual::clap::rule_contracts(&m, c, |_| Default::default());
    assert!(probe(strict).is_empty());
    assert_eq!(probe(cmd)[0].at, "sample --a --b");
}

#[test]
fn a_conditional_need_also_tests_another_allowed_value() {
    let cmd = clap::Command::new("sample")
        .arg(clap::Arg::new("mode").long("mode").value_parser(["strict", "loose"]).requires("key"))
        .arg(clap::Arg::new("key").long("key").action(clap::ArgAction::SetTrue));
    let mut m = pod_manual::clap::read(cmd.clone());
    m.commands[0].rules = vec![pod_manual::Rule::Needs {
        flag: "--mode".into(),
        value: Some("strict".into()),
        needs: vec!["--key".into()],
        one: false,
    }];
    let findings = pod_manual::clap::rule_contracts(&m, cmd, |_| Default::default());
    assert!(findings.iter().any(|f| f.at == "sample --mode loose"), "{findings:?}");
}
