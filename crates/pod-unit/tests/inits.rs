//! The forms of OpenRC, runit and s6: the golden texts, the parse of each
//! script by `sh -n`, and each script run by `sh` with fake programs of the
//! manager on PATH (`supervise-daemon`, `chpst`, `s6-setuidgid`, `sv`,
//! `sleep`), never the init system of the host.
//!
//! The sources of the formats: `openrc-run(8)` and
//! `supervise-daemon-guide.md` of OpenRC (the variables, and the `eval` of
//! `sh/supervise-daemon.sh`); `runsv(8)`, `sv(8)` and `chpst(8)` of runit;
//! `servicedir.html` and `s6-rc-compile.html` of s6 and s6-rc.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{golden, node, podrunner, tool};
use pod_core::Class;
use pod_unit::{Unit, UnitFile, openrc, runit, s6};

/// The node of a relay as a service of the system that runs as `podnet`.
fn daemon() -> Unit {
    let mut unit = node().system(Some("podnet"));
    unit.state_dir = None;
    unit
}

/// The files of a service directory as one text, for a golden file.
fn joined(files: &[UnitFile]) -> String {
    files.iter().map(|f| format!("==> {} ({:o}) <==\n{}", f.name, f.mode, f.text)).collect()
}

fn file<'a>(files: &'a [UnitFile], name: &str) -> &'a str {
    &files.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no {name}")).text
}

#[test]
fn a_service_of_openrc_is_its_golden_text() {
    let text = openrc::render(&node().system(Some("podnet"))).expect("a script");
    golden("podnet-relay-node.openrc", &text);
}

#[test]
fn a_service_directory_of_runit_is_its_golden_text() {
    golden("podnet-relay-node.runit", &joined(&runit::files(&daemon()).expect("files")));
}

#[test]
fn a_service_directory_of_s6_is_its_golden_text() {
    golden("podnet-relay-node.s6", &joined(&s6::files(&daemon()).expect("files")));
}

/// Each form refuses what it cannot hold, and drops nothing: a user unit,
/// no named account, a file of variables; runit and s6 a state directory;
/// OpenRC a restart after a failure alone and a word that `eval` changes.
#[test]
fn each_form_refuses_what_it_cannot_hold() {
    let class = |r: Result<String, pod_core::Failure>| r.expect_err("a refusal").class;
    let both = |unit: &Unit| {
        let a = runit::files(unit).map(|f| joined(&f));
        let b = s6::files(unit).map(|f| joined(&f));
        (class(openrc::render(unit)), class(a), class(b))
    };
    assert_eq!(both(&podrunner()), (Class::Usage, Class::Usage, Class::Usage));
    assert_eq!(both(&node()), (Class::Unsupported, Class::Unsupported, Class::Unsupported));
    let mut env_file = daemon();
    env_file.env_file = Some("/etc/podnet/env".into());
    assert_eq!(both(&env_file), (Class::Unsupported, Class::Unsupported, Class::Unsupported));
    let state = node().system(Some("podnet"));
    assert!(runit::files(&state).is_err() && s6::files(&state).is_err());
    let mut failure_only = daemon();
    failure_only.restart.always = false;
    assert_eq!(class(openrc::render(&failure_only)), Class::Unsupported);
    for bad in ["a  b", "*", "x?", "[a]"] {
        let unit = daemon().arg(bad);
        assert_eq!(class(openrc::render(&unit)), Class::Unsupported, "{bad:?}");
    }
    let mut spaced = daemon();
    spaced.program = "/opt/pod net/podnet".into();
    assert_eq!(class(openrc::render(&spaced)), Class::Unsupported);
}

/// A directory with the fake programs `names`, each of which writes its
/// name and each argument on a line of `log` and ends with 0.
fn fakes(dir: &Path, names: &[&str]) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).expect("a directory");
    let log = dir.join("log");
    for name in names {
        let text = format!(
            "#!/bin/sh\nprintf '%s\\n' {name} \"$@\" >>'{}'\nenv | grep '^PODNET_\\|^RUST_LOG\\|^TUNNEL\\|^GITHUB' | sort \
             >>'{}'\nexit 0\n",
            log.display(),
            log.display()
        );
        let path = bin.join(name);
        std::fs::write(&path, text).expect("a fake");
        set_mode(&path, 0o755);
    }
    bin
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("a mode");
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) {}

/// Run `script` with `sh` and `args`, the fakes first on PATH; the lines of
/// the log of the fakes and the exit code.
fn run(dir: &Path, bin: &Path, script: &str, args: &[&str]) -> (Vec<String>, Option<i32>) {
    let path = dir.join("script");
    std::fs::write(&path, script).expect("a script");
    let _ = std::fs::remove_file(dir.join("log"));
    let search = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let out =
        Command::new("sh").arg(&path).args(args).current_dir(dir).env_clear().env("PATH", search).output().expect("sh");
    let log = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
    (log.lines().map(str::to_string).collect(), out.status.code())
}

/// What the program of [`daemon`] must get: each word as it is.
fn want_words(unit: &Unit) -> Vec<String> {
    std::iter::once(unit.program.display().to_string()).chain(unit.args.iter().cloned()).collect()
}

#[test]
fn sh_parses_each_script() {
    let Some(sh) = tool("sh") else { return };
    let dir = tempfile::tempdir().expect("a directory");
    let mut scripts = vec![openrc::render(&node().system(Some("podnet"))).expect("a script")];
    for files in [runit::files(&daemon()).expect("files"), s6::files(&daemon()).expect("files")] {
        scripts.extend(files.into_iter().filter(|f| f.mode == 0o755).map(|f| f.text));
    }
    for script in scripts {
        let path = dir.path().join("script");
        std::fs::write(&path, &script).expect("a write");
        let out = Command::new(sh).arg("-n").arg(&path).output().expect("sh -n");
        assert!(out.status.success(), "{}: {script}", String::from_utf8_lossy(&out.stderr));
    }
}

/// The script of OpenRC as `openrc-run` reads it: sourced, then the line of
/// `eval` of `sh/supervise-daemon.sh` with the keys of the start. The fake
/// `supervise-daemon` gets each word of the program as it is, through both
/// passes of the shell.
#[test]
fn the_words_of_openrc_pass_eval_as_they_are() {
    let Some(_) = tool("sh") else { return };
    let dir = tempfile::tempdir().expect("a directory");
    let bin = fakes(dir.path(), &["supervise-daemon"]);
    let mut unit = daemon().arg("it's \"quoted\" $HOME `x` \\");
    unit.dir = Some("/var/lib/podnet".into());
    let script = openrc::render(&unit).expect("a script");
    let start = format!(
        "{script}\neval supervise-daemon x --start ${{directory:+--chdir}} $directory ${{command_user+--user}} \
         $command_user ${{supervise_daemon_args}} $command -- $command_args\n"
    );
    let (log, code) = run(dir.path(), &bin, &start, &[]);
    assert_eq!(code, Some(0), "{log:?}");
    let mut want: Vec<String> =
        ["supervise-daemon", "x", "--start", "--chdir", "/var/lib/podnet", "--user", "podnet"].map(String::from).into();
    for (key, value) in [
        ("RUST_LOG", "info"),
        ("PODNET_NOTE", "100% $HOME"),
        ("GITHUB_TOKEN", "PODCRED_GITHUB_TOKEN_0001"),
        ("TUNNEL_TOKEN_FILE", "/etc/podnet/tunnel.token"),
    ] {
        want.extend(["--env".to_string(), format!("{key}={value}")]);
    }
    want.push(unit.program.display().to_string());
    want.push("--".to_string());
    want.extend(unit.args.iter().cloned());
    assert_eq!(log, want);
}

/// `run` of runit and of s6 changes to the account and runs the program
/// with each word and each variable as it is.
#[test]
fn run_gives_the_program_its_words_and_variables() {
    let Some(_) = tool("sh") else { return };
    let dir = tempfile::tempdir().expect("a directory");
    let bin = fakes(dir.path(), &["chpst", "s6-setuidgid"]);
    let unit = daemon().arg("it's $HOME");
    let vars = [
        "GITHUB_TOKEN=PODCRED_GITHUB_TOKEN_0001",
        "PODNET_NOTE=100% $HOME",
        "RUST_LOG=info",
        "TUNNEL_TOKEN_FILE=/etc/podnet/tunnel.token",
    ];
    for (files, setuid) in [
        (runit::files(&unit).expect("files"), vec!["chpst", "-u", "podnet"]),
        (s6::files(&unit).expect("files"), vec!["s6-setuidgid", "podnet"]),
    ] {
        let (log, code) = run(dir.path(), &bin, file(&files, "run"), &[]);
        assert_eq!(code, Some(0), "{log:?}");
        let mut want: Vec<String> = setuid.iter().map(|w| w.to_string()).collect();
        want.extend(want_words(&unit));
        want.extend(vars.map(String::from));
        assert_eq!(log, want);
    }
}

/// `finish` keeps the service down after 64 and 78 (`sv down .` of runit;
/// 125 for s6), and after 0 when the unit restarts after a failure alone;
/// else it waits for the delay.
#[test]
fn finish_stops_a_loop_after_64_and_78_and_waits_else() {
    let Some(_) = tool("sh") else { return };
    let dir = tempfile::tempdir().expect("a directory");
    let bin = fakes(dir.path(), &["sv", "sleep"]);
    let mut once = daemon();
    once.restart.always = false;
    for unit in [daemon(), once] {
        let runit_finish = file(&runit::files(&unit).expect("files"), "finish").to_string();
        let s6_finish = file(&s6::files(&unit).expect("files"), "finish").to_string();
        for code in ["0", "1", "64", "78", "-1", "256"] {
            let down = code == "64" || code == "78" || (code == "0" && !unit.restart.always);
            let (log, end) = run(dir.path(), &bin, &runit_finish, &[code, "0"]);
            let want: Vec<String> =
                if down { vec!["sv", "down", "."] } else { vec!["sleep", "5"] }.into_iter().map(String::from).collect();
            assert_eq!((log, end), (want.clone(), Some(0)), "runit, {code}");
            let (log, end) = run(dir.path(), &bin, &s6_finish, &[code, "0", "x", "1"]);
            let want = if down { (vec![], Some(125)) } else { (want, Some(0)) };
            assert_eq!((log, end), want, "s6, {code}");
        }
    }
}

/// s6 lets `finish` wait for the delay, and kills a stop after its time;
/// a unit with no limit of a stop has no `timeout-kill`.
#[test]
fn the_times_of_s6_are_in_milliseconds() {
    let files = s6::files(&daemon()).expect("files");
    assert_eq!(file(&files, "type"), "longrun\n");
    assert_eq!(file(&files, "timeout-finish"), "10000\n");
    assert_eq!(file(&files, "timeout-kill"), "90000\n");
    let mut endless = daemon();
    endless.stop.timeout_s = None;
    assert!(s6::files(&endless).expect("files").iter().all(|f| f.name != "timeout-kill"));
}
