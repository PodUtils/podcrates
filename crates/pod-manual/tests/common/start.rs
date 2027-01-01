use std::ffi::OsString;

use clap::{Command, CommandFactory, FromArgMatches};

/// Use a top-level command with arguments. Its siblings must stay deferred.
pub fn assert_one_command<T: CommandFactory + FromArgMatches>(argv: &[&str]) {
    let mut cmd = T::command();
    pod_manual::clap::parse::<T>(&mut cmd, argv.iter().map(OsString::from)).expect("valid test arguments");
    let built: Vec<_> =
        cmd.get_subcommands().filter(|sub| sub.get_arguments().next().is_some()).map(Command::get_name).collect();
    assert_eq!(built, [argv[1]]);
}
