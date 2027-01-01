//! Parse a command line with deferred arguments.

use std::ffi::OsString;

use ::clap::{ArgMatches, Command, Error, FromArgMatches, error::ErrorKind};

/// Parse the original words, including the program name. Put
/// `#[command(defer = true)]` on a derived subcommand enum to build the
/// arguments only on the selected path. Give a fresh command for each call.
/// Keep the enum eager if a child defines an argument with the same ID as
/// a parent global argument. Clap must see the local ID before it copies
/// the global argument to the child.
///
/// Use the full tree for help, completion, hidden commands and errors.
/// Put the help of a command on its variant. A doc comment on a
/// flattened Args type can replace it when clap builds the arguments.
/// Value parsers must allow a second call on a refusal.
pub fn parse<T: FromArgMatches>(cmd: &mut Command, args: impl IntoIterator<Item = OsString>) -> Result<T, Error> {
    let argv: Vec<_> = args.into_iter().collect();
    match cmd.try_get_matches_from_mut(&argv) {
        Ok(m) if !full_path(cmd, &m) => {
            if let Ok(value) = T::from_arg_matches(&m) {
                return Ok(value);
            }
        }
        Err(e) if e.kind() == ErrorKind::DisplayVersion => return Err(e),
        _ => {}
    }
    cmd.build();
    T::from_arg_matches(&cmd.try_get_matches_from_mut(argv)?)
}

// Follow clap's choice so that global options and their values need no
// second parser. An external command has no entry in this tree.
fn full_path(cmd: &Command, matches: &ArgMatches) -> bool {
    let Some((name, rest)) = matches.subcommand() else { return false };
    matches!(name, "help" | "complete" | "completion" | "completions")
        || cmd.find_subcommand(name).is_none_or(|sub| sub.is_hide_set() || full_path(sub, rest))
}
