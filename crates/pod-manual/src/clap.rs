//! The reader of a clap command tree (feature `clap`): one way to fill the
//! model, for a program whose parser is clap. [`read`] gives the commands,
//! their arguments, flags and rules; the program adds its facts, topics and
//! examples. [`parser`] gives the rows of the same tree for
//! `check::flags`, so that a test proves the model and the parser agree;
//! [`flags_agree`] and [`examples_parse`] are those tests.

#[cfg(feature = "parser")]
mod build;
mod contracts;
mod needs;
mod start;
#[cfg(feature = "parser")]
pub use build::from_model;
pub use contracts::{RuleInputs, rule_contracts};
pub use start::parse;

use crate::check::{Finding, ParserCommand, ParserFlag};
use crate::model::{Arg, Command, Flag, Manual, Rule};

fn text(s: Option<&::clap::builder::StyledStr>) -> String {
    s.map(|s| s.to_string()).unwrap_or_default()
}

fn value_name(arg: &::clap::Arg) -> String {
    arg.get_value_names()
        .and_then(|v| v.first())
        .map(|s| s.to_string())
        .unwrap_or_else(|| arg.get_id().as_str().to_ascii_uppercase())
}

fn takes_value(arg: &::clap::Arg) -> bool {
    arg.get_action().takes_values()
}

fn many(arg: &::clap::Arg) -> bool {
    matches!(arg.get_action(), ::clap::ArgAction::Append | ::clap::ArgAction::Count)
        || arg.get_num_args().is_some_and(|n| n.max_values() > 1)
}

fn defaults(arg: &::clap::Arg) -> Option<String> {
    let values: Vec<String> = arg.get_default_values().iter().map(|v| v.to_string_lossy().into_owned()).collect();
    (!values.is_empty() && takes_value(arg)).then(|| values.join(","))
}

fn values(arg: &::clap::Arg) -> Vec<String> {
    arg.get_possible_values().iter().filter(|v| !v.is_hide_set()).map(|v| v.get_name().to_string()).collect()
}

/// The variable that gives the value of `arg` (clap's `env`). The manual
/// names it also when clap hides it from its own help.
fn env(arg: &::clap::Arg) -> Option<String> {
    arg.get_env().map(|e| e.to_string_lossy().into_owned())
}

fn help(arg: &::clap::Arg) -> String {
    let long = text(arg.get_long_help());
    if long.is_empty() { text(arg.get_help()) } else { long }
}

/// The spelling of an argument in a rule: `--long`, `-x`, or the value
/// name of a positional.
fn spelling(arg: &::clap::Arg) -> String {
    match (arg.get_long(), arg.get_short()) {
        (Some(l), _) => format!("--{l}"),
        (None, Some(s)) => format!("-{s}"),
        (None, None) => value_name(arg),
    }
}

/// The rules between the arguments of `cmd`: its groups of one argument
/// (`OneOf`), its conflicts (`Excludes`) and the needs that the parse of
/// each argument alone shows (`Needs`, clap's `requires`). A positional argument is
/// named by its value name, as [`Command::arg`](crate::Command::arg)
/// finds it. A rule that names a hidden argument is left out: the model
/// has no hidden argument, and a rule must name what the model holds.
fn rules(cmd: &::clap::Command, probe: &mut needs::Probe, path: &[String]) -> Vec<Rule> {
    let mut out: Vec<Rule> = Vec::new();
    let shown = |a: &&::clap::Arg| !a.is_hide_set();
    let by_id = |id: &::clap::Id| cmd.get_arguments().find(|a| a.get_id() == id);
    for g in cmd.get_groups().filter(|g| !(*g).clone().is_multiple()) {
        let args: Vec<&::clap::Arg> = g.get_args().filter_map(by_id).collect();
        if args.len() > 1 && args.iter().all(&shown) {
            out.push(Rule::OneOf { flags: args.into_iter().map(spelling).collect(), required: g.is_required_set() });
        }
    }
    for a in cmd.get_arguments().filter(shown) {
        for b in cmd.get_arg_conflicts_with(a).into_iter().filter(shown) {
            let mut pair = vec![spelling(a), spelling(b)];
            pair.sort();
            let rule = Rule::Excludes { flags: pair };
            if !out.contains(&rule) {
                out.push(rule);
            }
        }
    }
    out.extend(needs::rules(probe, path));
    out
}

fn walk(cmd: &::clap::Command, path: Vec<String>, probe: &mut needs::Probe, out: &mut Vec<Command>) {
    let args = cmd.get_positionals().filter(|a| !a.is_hide_set());
    let args = args.map(|a| Arg {
        name: value_name(a),
        help: help(a),
        required: a.is_required_set(),
        many: many(a),
        default: defaults(a),
        values: values(a),
        env: env(a),
    });
    let flags = cmd.get_arguments().filter(|a| !a.is_positional() && !a.is_hide_set());
    let flags = flags.map(|a| Flag {
        short: a.get_short(),
        long: a.get_long().map(str::to_string),
        value: takes_value(a).then(|| value_name(a)),
        help: help(a),
        default: defaults(a),
        values: values(a),
        env: env(a),
        required: a.is_required_set(),
        repeatable: many(a),
        ..Flag::default()
    });
    let about = text(cmd.get_about());
    let long = text(cmd.get_long_about());
    let mut notes: Vec<String> = long.split("\n\n").map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    // clap's `about` is the first paragraph of the long text, with no stop.
    if notes.first().is_some_and(|n| n.trim_end_matches('.') == about.trim_end_matches('.')) {
        notes.remove(0);
    }
    out.push(Command {
        path: path.clone(),
        aliases: cmd.get_visible_aliases().map(str::to_string).collect(),
        about,
        notes,
        args: args.collect(),
        flags: flags.collect(),
        rules: rules(cmd, probe, &path),
        ..Command::default()
    });
    for sub in cmd.get_subcommands().filter(|c| !c.is_hide_set() && c.get_name() != "help") {
        let mut p = path.clone();
        p.push(sub.get_name().to_string());
        walk(sub, p, probe, out);
    }
}

/// The model of the command tree `cmd`: the name, the version, the about
/// line and each command. The program adds the rest. The parses of a copy
/// of `cmd` give the rules of `requires` (clap has no getter of them).
pub fn read(mut cmd: ::clap::Command) -> Manual {
    // The probe must see each deferred argument before it clears required flags.
    cmd.build();
    let mut probe = needs::Probe::new(&cmd);
    let mut commands = Vec::new();
    walk(&cmd, Vec::new(), &mut probe, &mut commands);
    Manual {
        name: cmd.get_name().to_string(),
        version: cmd.get_version().unwrap_or_default().to_string(),
        about: text(cmd.get_about()),
        commands,
        ..Manual::default()
    }
}

/// The findings of `check::flags` between `manual` and the parser `cmd`.
/// The binary answers `-h` and `--help` of each command itself, from the
/// model, so each command of the parser takes them.
pub fn flags_agree(manual: &Manual, cmd: ::clap::Command) -> Vec<Finding> {
    agree(manual, cmd, false, |_, _| {})
}

/// Check every spelling, including hidden flags and aliases. Use this
/// check for programs that document the whole parser.
pub fn all_flags_agree(manual: &Manual, cmd: ::clap::Command) -> Vec<Finding> {
    all_flags_agree_with(manual, cmd, |_, _| {})
}

/// Include options that the program handles before clap. The callback
/// adds those parser rows at the command path where they are accepted.
pub fn all_flags_agree_with(
    manual: &Manual,
    mut cmd: ::clap::Command,
    add: impl Fn(&[String], &mut ParserCommand),
) -> Vec<Finding> {
    cmd.build();
    let mut findings = Vec::new();
    for command in manual.commands.iter().filter(|c| !c.path.is_empty()) {
        let parser = command.path.iter().try_fold(&cmd, |parent, name| parent.find_subcommand(name));
        if let Some(parser) = parser {
            let mut accepted: Vec<_> = parser.get_all_aliases().collect();
            let mut documented: Vec<_> = command.aliases.iter().map(String::as_str).collect();
            accepted.sort_unstable();
            documented.sort_unstable();
            if accepted != documented {
                findings.push(crate::check::finding(
                    command.name(),
                    format!("the parser has aliases {accepted:?}, the manual has {documented:?}"),
                ));
            }
        }
    }
    findings.extend(agree(manual, cmd, true, add));
    findings
}

fn agree(
    manual: &Manual,
    cmd: ::clap::Command,
    all: bool,
    add: impl Fn(&[String], &mut ParserCommand),
) -> Vec<Finding> {
    let parser = parser_rows(cmd, all);
    crate::check::flags(manual, |path: &[String]| {
        let mut c = parser(path)?;
        c.flags.push(ParserFlag { spellings: vec!["-h".into(), "--help".into()], takes_value: false });
        add(path, &mut c);
        Some(c)
    })
}

/// The findings of `check::examples`: each example of `manual` that the
/// parser `cmd` refuses.
pub fn examples_parse(manual: &Manual, cmd: ::clap::Command) -> Vec<Finding> {
    crate::check::examples(manual, |args: &[String]| {
        let argv = std::iter::once(manual.name.clone()).chain(args.iter().cloned());
        cmd.clone().try_get_matches_from(argv).map(drop).map_err(|e| e.to_string())
    })
}

/// The rows of the parser of `cmd`, for `check::flags`.
pub fn parser(cmd: ::clap::Command) -> impl Fn(&[String]) -> Option<ParserCommand> {
    parser_rows(cmd, false)
}

fn parser_rows(mut cmd: ::clap::Command, all: bool) -> impl Fn(&[String]) -> Option<ParserCommand> {
    cmd.build();
    let mut rows: Vec<(Vec<String>, ParserCommand)> = Vec::new();
    fn rows_of(all: bool, cmd: &::clap::Command, path: Vec<String>, out: &mut Vec<(Vec<String>, ParserCommand)>) {
        let flags = cmd.get_arguments().filter(|a| !a.is_positional() && (all || !a.is_hide_set())).map(|a| {
            let mut spellings: Vec<String> = a.get_short().map(|s| format!("-{s}")).into_iter().collect();
            spellings.extend(a.get_long().map(|l| format!("--{l}")));
            if all {
                spellings.extend(a.get_all_short_aliases().into_iter().flatten().map(|s| format!("-{s}")));
                spellings.extend(a.get_all_aliases().into_iter().flatten().map(|s| format!("--{s}")));
            }
            ParserFlag { spellings, takes_value: takes_value(a) }
        });
        let subs: Vec<&::clap::Command> =
            cmd.get_subcommands().filter(|c| all || (!c.is_hide_set() && c.get_name() != "help")).collect();
        let subcommands = subs.iter().map(|c| c.get_name().to_string()).collect();
        out.push((path.clone(), ParserCommand { flags: flags.collect(), subcommands }));
        for sub in subs {
            let mut p = path.clone();
            p.push(sub.get_name().to_string());
            rows_of(all, sub, p, out);
        }
    }
    rows_of(all, &cmd, Vec::new(), &mut rows);
    move |path: &[String]| rows.iter().find(|(p, _)| p == path).map(|(_, c)| c.clone())
}
