//! Build a clap parser from a program's command and option tables.

use ::clap::builder::{ArgPredicate, PossibleValuesParser};
use ::clap::{Arg, ArgAction, ArgGroup, Command};

use crate::{Command as ModelCommand, Flag, Manual, Rule};

fn value(mut arg: Arg, values: &[String], default: &Option<String>, env: &Option<String>) -> Arg {
    if !values.is_empty() {
        arg = arg.value_parser(PossibleValuesParser::new(values.to_vec()));
    }
    if let Some(env) = env {
        arg = arg.env(env);
    }
    if let Some(default) = default {
        arg = arg.default_value(default);
    }
    arg
}

fn option(f: &Flag) -> Arg {
    let mut arg = Arg::new(f.spelling()).short(f.short).help(&f.help).required(f.required);
    if let Some(long) = &f.long {
        arg = arg.long(long);
    }
    if let Some(name) = &f.value {
        arg = value(arg.value_name(name), &f.values, &f.default, &f.env);
        if f.repeatable {
            arg = arg.action(ArgAction::Append);
        }
        arg
    } else {
        value(arg.action(if f.repeatable { ArgAction::Count } else { ArgAction::SetTrue }), &[], &f.default, &f.env)
    }
}

fn rules(mut cmd: Command, model: &ModelCommand) -> Command {
    let id = |name: &String| model.flag(name).map_or_else(|| name.clone(), Flag::spelling);
    for (i, rule) in model.rules.iter().enumerate() {
        let group = format!("pod-manual:rule:{i}");
        match rule {
            Rule::Excludes { flags } | Rule::OneOf { flags, .. } => {
                let required = matches!(rule, Rule::OneOf { required: true, .. });
                cmd = cmd.group(ArgGroup::new(group).args(flags.iter().map(id)).required(required));
            }
            Rule::Needs { flag, value, needs, one } => {
                let mut ids: Vec<_> = needs.iter().map(id).collect();
                if *one {
                    cmd = cmd.group(ArgGroup::new(group.clone()).args(ids).multiple(true));
                    ids = vec![group];
                }
                let when = value.clone().map_or(ArgPredicate::IsPresent, ArgPredicate::from);
                cmd = cmd.mut_arg(id(flag), |arg| arg.requires_ifs(ids.into_iter().map(|id| (when.clone(), id))));
            }
        }
    }
    cmd
}

fn command(manual: &Manual, model: &ModelCommand) -> Command {
    let name = model.path.last().unwrap_or(&manual.name);
    let mut cmd = Command::new(name)
        .about(&model.about)
        .visible_aliases(&model.aliases)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .args(model.flags.iter().map(option));
    for (i, a) in model.args.iter().enumerate() {
        let mut arg = Arg::new(&a.name).index(i + 1).help(&a.help).required(a.required);
        if a.many {
            arg = arg.num_args(1..);
        }
        cmd = cmd.arg(value(arg, &a.values, &a.default, &a.env));
    }
    rules(cmd, model).subcommands(manual.children(&model.path).into_iter().map(|child| command(manual, child)))
}

/// Build a parser for a model with a root. Argument IDs are positional
/// names and the preferred spelling of each flag. Values are strings.
/// The caller handles actions such as help, version and refusal. It can
/// add typed value parsers and grammar that the model does not express.
pub fn from_model(manual: &Manual) -> Result<Command, String> {
    let root = manual.root().ok_or_else(|| format!("{} has no root command", manual.name))?;
    Ok(command(manual, root))
}
