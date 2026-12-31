use super::*;
use crate::testing::{Dir, soon, until};

/// `script` as an argument of `sh`: the command itself has no shell.
fn sh(dir: &Dir, script: &str) -> Command {
    let args = vec!["-c".into(), script.into(), "$HOME; echo x".into()];
    let (headers, variables) = (vec!["Cookie"], vec!["EXTRA".to_string()]);
    let limit = Duration::from_secs(20);
    Command { program: "/bin/sh".into(), args, dir: dir.0.clone(), headers, variables, limit, proof: None }
}

fn variables(name: &str) -> Option<std::ffi::OsString> {
    match name {
        "PATH" => std::env::var_os("PATH"),
        name => Some(format!("of-{name}").into()),
    }
}

async fn out(dir: &Dir, script: &str) -> Result<String, Error> {
    let out = soon("the command", run(&sh(dir, script), For::Refused, &variables)).await?;
    Ok(String::from_utf8(out.to_vec()).unwrap())
}

/// The words go as they are. The variables are the usual ones, those that the
/// config names, and the word for the run.
#[tokio::test]
async fn a_run_has_its_words_and_a_short_list_of_variables() {
    let dir = Dir::new("command-env");
    let got = out(&dir, r#"echo "$0"; echo "$HOME $EXTRA $POD_DIAL_FOR [$HTTPS_PROXY]"; pwd"#).await.unwrap();
    let here = std::fs::canonicalize(&dir.0).unwrap();
    assert_eq!(got, format!("$HOME; echo x\nof-HOME of-EXTRA refused []\n{}\n", here.display()));
}

/// The last line of the error output is the reason. 75 is a failure for now.
#[tokio::test]
async fn a_command_that_fails_says_why_and_whether_to_come_again() {
    let dir = Dir::new("command-fails");
    let e = out(&dir, "echo first >&2; printf 'the account\\t\\033[1mended\\n\\n' >&2; exit 1").await.unwrap_err();
    assert_eq!((e.word(), e.exit_code(), e.said()), ("credentials", 77, Some("the account ended")));
    assert_eq!(e.to_string(), "the command sh: the account ended");
    let e = out(&dir, "head -c 9000 /dev/zero | tr '\\0' x >&2; exit 1").await.unwrap_err();
    assert!(e.said().is_some_and(|said| said.len() <= 300) && e.to_string().len() <= 300, "{e}");
    let e = out(&dir, "echo made-up; exit 75").await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("credentials", 75));
    assert!(!e.to_string().contains("made-up"), "the output can have a secret: {e}");
    let none = Command { program: "/nonexistent/program".into(), ..sh(&dir, "") };
    assert_eq!(run(&none, For::Dial, &variables).await.unwrap_err().exit_code(), 78);
}

#[tokio::test]
async fn an_output_has_64_kib_at_most() {
    let dir = Dir::new("command-long");
    assert_eq!(out(&dir, "head -c 65536 /dev/zero").await.unwrap().len(), MOST);
    let e = out(&dir, "head -c 3000000 /dev/zero").await.unwrap_err();
    assert_eq!((e.exit_code(), e.to_string().contains("64 KiB")), (78, true), "{e}");
}

/// A program that the command left behind holds the output open, and lives on.
#[tokio::test]
async fn a_program_left_behind_does_not_hold_the_run() {
    let dir = Dir::new("command-left");
    let got = out(&dir, "sleep 30 & echo $!").await.unwrap();
    let left: i32 = got.trim().parse().unwrap();
    // SAFETY: signals to the program of this test.
    assert_eq!(unsafe { libc::kill(left, 0) }, 0, "the run ended what the command left behind");
    unsafe { libc::kill(left, libc::SIGKILL) };
}

/// A dial that is given up leaves no program behind.
#[tokio::test]
async fn a_run_that_is_given_up_ends_with_its_children() {
    let dir = Dir::new("command-dropped");
    let command = sh(&dir, "sleep 30 & echo $! > child; wait");
    let written = || std::fs::read_to_string(dir.0.join("child")).ok()?.trim().parse::<i32>().ok();
    tokio::select! {
        ended = run(&command, For::Dial, &variables) => panic!("the run ended: {ended:?}"),
        () = until("the child", || written().is_some()) => {}
    }
    let child = written().unwrap();
    let state = || std::fs::read_to_string(format!("/proc/{child}/stat")).unwrap_or_default();
    // A container can have nobody who reaps it.
    // SAFETY: no signal, only the question whether the process is there.
    until("the end of the child", || unsafe { libc::kill(child, 0) } != 0 || state().contains(") Z ")).await;
}

/// A program that writes without an end is stopped at the bound, not at the limit.
#[tokio::test]
async fn an_output_with_no_end_ends_the_run() {
    let dir = Dir::new("command-endless");
    for (n, to) in ["", ">&2"].into_iter().enumerate() {
        let start = std::time::Instant::now();
        let e = out(
            &dir,
            &format!("echo $$ > pid{n}; while :; do echo 0123456789012345678901234567890123456789; done {to}"),
        )
        .await
        .unwrap_err();
        assert_eq!((e.word(), e.exit_code()), ("config", 78), "{e}");
        assert!(start.elapsed() < Duration::from_secs(15), "{:?}", start.elapsed());
        let pid: i32 = std::fs::read_to_string(dir.0.join(format!("pid{n}"))).unwrap().trim().parse().unwrap();
        let state = || std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        // SAFETY: no signal, only the question whether the process is there.
        until("the end of the program", || unsafe { libc::kill(pid, 0) } != 0 || state().contains(") Z ")).await;
    }
}

/// The program is looked at before each run: it can be another one than before.
#[tokio::test]
async fn a_program_that_each_user_can_change_does_not_run() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = Dir::new("command-open");
    // A link, and no program that the test writes: a fork of another test can
    // hold a written file open, and such a file does not run.
    let place = dir.0.join("bin");
    std::fs::create_dir(&place).unwrap();
    std::os::unix::fs::symlink("/bin/sh", place.join("credentials")).unwrap();
    let mode = |mode| std::fs::set_permissions(&place, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(0o755);
    let command = Command { program: place.join("credentials"), ..sh(&dir, "echo ran >> runs") };
    run(&command, For::Dial, &variables).await.unwrap();
    mode(0o757);
    let e = run(&command, For::Dial, &variables).await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("config", 78), "{e}");
    assert_eq!(std::fs::read_to_string(dir.0.join("runs")).unwrap(), "ran\n");
}
