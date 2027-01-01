//! Contract tests that pass generated arguments to the program's parser.

use std::collections::{BTreeMap, BTreeSet};

use crate::check::{Finding, finding};
use crate::{Command, Manual, Rule};

/// Inputs for a command with rules. `args` supplies required arguments
/// outside the rules. `values` gives samples for names with a typed parser.
/// Each context adds a set of rule members to the generated cases. Use it
/// when a second rule would otherwise mask the result of the first.
#[derive(Default)]
pub struct RuleInputs<'a> {
    pub args: &'a [&'a str],
    pub values: &'a [(&'a str, &'a str)],
    pub contexts: &'a [&'a [&'a str]],
}

type Given = BTreeMap<String, String>;

fn key(c: &Command, name: &str) -> String {
    c.flag(name).map_or_else(|| name.to_owned(), crate::Flag::spelling)
}

fn holds(c: &Command, rule: &Rule, given: &Given) -> bool {
    let count = |names: &[String]| names.iter().filter(|s| given.contains_key(&key(c, s))).count();
    match rule {
        Rule::Excludes { flags } => count(flags) <= 1,
        Rule::OneOf { flags, required } => count(flags) == 1 || (!required && count(flags) == 0),
        Rule::Needs { flag, needs, one, value } => {
            let active = given.get(&key(c, flag)).is_some_and(|v| value.as_ref().is_none_or(|when| v == when));
            !active || if *one { count(needs) > 0 } else { count(needs) == needs.len() }
        }
    }
}

// Empty, single and paired members exercise groups. A full set with
// one member removed exercises each member of a multiple requirement.
fn subsets<'a>(names: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut out = vec![Vec::new(), names.to_vec()];
    for (i, name) in names.iter().enumerate() {
        out.push(vec![*name]);
        out.push(names.iter().copied().filter(|n| n != name).collect());
        for other in &names[i + 1..] {
            out.push(vec![*name, *other]);
        }
    }
    out
}

fn cases(c: &Command, inputs: &RuleInputs<'_>) -> BTreeSet<Given> {
    let values = |name: &str| {
        c.flag(name)
            .map(|f| f.values.as_slice())
            .or_else(|| c.arg(name).map(|a| a.values.as_slice()))
            .unwrap_or_default()
    };
    let sample = |name: &str| {
        inputs
            .values
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| *v)
            .or_else(|| values(name).first().map(String::as_str))
            .unwrap_or("1")
            .to_string()
    };
    let mut cases = BTreeSet::new();
    for rule in &c.rules {
        for names in subsets(&rule.names()) {
            for context in std::iter::once(&[][..]).chain(inputs.contexts.iter().copied()) {
                let mut given: Given = context.iter().chain(&names).map(|n| (key(c, n), sample(n))).collect();
                cases.insert(given.clone());
                if let Rule::Needs { flag, value: Some(value), .. } = rule
                    && given.contains_key(&key(c, flag))
                {
                    // The parser must also accept the values that do not need the other argument.
                    for v in std::iter::once(value).chain(values(flag)) {
                        given.insert(key(c, flag), v.clone());
                        cases.insert(given.clone());
                    }
                }
            }
        }
    }
    cases
}

/// Check acceptance and refusal for the rules of each command. The caller
/// supplies valid sample values. The check only parses arguments.
pub fn rule_contracts<'a>(
    manual: &Manual,
    mut parser: ::clap::Command,
    inputs: impl Fn(&Command) -> RuleInputs<'a>,
) -> Vec<Finding> {
    // An environment value must not satisfy a requirement in an argv trial.
    fn without_env(cmd: ::clap::Command) -> ::clap::Command {
        cmd.mut_args(|arg| arg.env(None)).mut_subcommands(without_env)
    }
    parser.build();
    let mut parser = without_env(parser);
    let mut findings = Vec::new();
    for c in manual.commands.iter().filter(|c| !c.rules.is_empty()) {
        let inputs = inputs(c);
        let mut positive = false;
        for given in cases(c, &inputs) {
            let mut argv = vec![manual.name.clone()];
            argv.extend(c.path.iter().cloned());
            for (name, value) in &given {
                if let Some(flag) = c.flag(name) {
                    argv.push(name.clone());
                    if flag.value.is_some() {
                        argv.push(value.clone());
                    }
                }
            }
            argv.extend(inputs.args.iter().map(|a| a.to_string()));
            argv.extend(c.args.iter().filter_map(|a| given.get(&a.name).cloned()));
            let want = c.rules.iter().all(|rule| holds(c, rule, &given));
            positive |= want;
            let parsed = parser.try_get_matches_from_mut(&argv);
            if want != parsed.is_ok() {
                let why = parsed.err().map_or_else(|| "the parser accepts it".into(), |e| e.to_string());
                findings.push(finding(argv.join(" "), why));
            }
        }
        if !positive {
            findings.push(finding(c.name(), "the rule inputs give no accepted case"));
        }
    }
    findings
}
