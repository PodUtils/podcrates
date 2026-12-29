//! The command of the config on Windows, with programs of the system that are
//! always there.

use super::*;
use crate::testing::{Dir, soon};

fn command(dir: &Dir, program: &str, args: &[&str]) -> Command {
    let program = std::path::Path::new(&std::env::var_os("SYSTEMROOT").unwrap()).join("System32").join(program);
    let args = args.iter().map(ToString::to_string).collect();
    let (headers, variables) = (vec!["Cookie"], vec!["EXTRA".to_string()]);
    let limit = Duration::from_secs(2);
    Command { program, args, dir: dir.0.clone(), headers, variables, limit, proof: None }
}

fn variables(name: &str) -> Option<std::ffi::OsString> {
    match name {
        "SYSTEMROOT" => std::env::var_os("SYSTEMROOT"),
        name => Some(format!("of-{name}").into()),
    }
}

#[tokio::test]
async fn a_run_has_its_variables_and_its_codes() {
    let dir = Dir::new("command-windows");
    let run = async |line: &str| {
        let command = command(&dir, "cmd.exe", &["/d", "/c", line]);
        soon("the command", run(&command, For::Refused, &variables)).await
    };
    let out = run("echo %EXTRA% %POD_DIAL_FOR% %HTTPS_PROXY%").await.unwrap();
    assert_eq!(std::str::from_utf8(&out).unwrap().trim(), "of-EXTRA refused %HTTPS_PROXY%");
    let e = run("echo signed out 1>&2& exit 77").await.unwrap_err();
    assert_eq!((e.word(), e.exit_code(), e.said()), ("signed_out", 77, Some("signed out")));
    let e = run("exit 75").await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("credentials", 75));
}

#[tokio::test]
async fn a_run_past_its_limit_ends() {
    let dir = Dir::new("command-windows-limit");
    let start = std::time::Instant::now();
    let ping = command(&dir, "PING.EXE", &["-n", "30", "127.0.0.1"]);
    let e = soon("the limit", run(&ping, For::Dial, &variables)).await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("credentials", 75), "{e}");
    assert!(start.elapsed() < Duration::from_secs(15), "{:?}", start.elapsed());
}
