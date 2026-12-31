use std::time::Duration;

use super::*;
use crate::Config;
use crate::testing::{Dir, soon, until};

/// The runs of a command that writes a line into `runs` at its start, waits for
/// the file `go`, and then does what `script` says.
fn runs(dir: &Dir, script: &str) -> Arc<Runs> {
    let script = format!("echo $POD_DIAL_FOR >> runs; while [ ! -e go ]; do sleep 0.01; done; {script}");
    let script = serde_json::to_string(&script).unwrap();
    let json = format!(
        r#"{{"url": "wss://h/ws", "command": {{"run": ["/bin/sh", "-c", {script}], "headers": ["X-Token"]}}}}"#
    );
    Config::parse(json.as_bytes(), &dir.0).unwrap().runs.unwrap()
}

const GIVES: &str = r#"echo '{"headers": {"X-Token": "made-up"}}'"#;

fn started(dir: &Dir) -> Vec<String> {
    let text = std::fs::read_to_string(dir.0.join("runs")).unwrap_or_default();
    text.lines().map(str::to_string).collect()
}

fn variables() -> Arc<Variables> {
    Arc::new(|name: &str| std::env::var_os(name))
}

fn call(runs: &Arc<Runs>, why: For) -> tokio::task::JoinHandle<Output> {
    let runs = runs.clone();
    tokio::spawn(async move { runs.run(why, &variables()).await })
}

/// Many callers at one moment get the result of one run, also when the caller
/// that started it goes.
#[tokio::test]
async fn callers_at_one_moment_share_one_run() {
    let dir = Dir::new("runs-shared");
    let runs = runs(&dir, GIVES);
    let first = call(&runs, For::Dial);
    until("the start", || started(&dir).len() == 1).await;
    let others: Vec<_> = (0..20).map(|_| call(&runs, For::Dial)).chain([call(&runs, For::Proof)]).collect();
    tokio::time::sleep(Duration::from_millis(100)).await;
    first.abort();
    let _ = first.await;
    dir.file("go", "");
    for other in others {
        let headers = soon("the result", other).await.unwrap().unwrap();
        assert_eq!(
            headers.iter().map(|(name, value)| (*name, value.as_str())).collect::<Vec<_>>(),
            [("X-Token", "made-up")]
        );
    }
    assert_eq!(started(&dir), ["dial"]);
    // Nobody keeps the headers: the next caller has a new run.
    soon("a new run", call(&runs, For::Dial)).await.unwrap().unwrap();
    assert_eq!(started(&dir).len(), 2);
}

/// A run for another end does not serve, and the next one waits for its end.
#[tokio::test]
async fn two_runs_are_never_at_one_moment() {
    let dir = Dir::new("runs-turn");
    let runs = runs(&dir, &format!("mkdir now || echo two >> runs; sleep 0.1; rmdir now; {GIVES}"));
    let proof = call(&runs, For::Proof);
    until("the start", || started(&dir).len() == 1).await;
    let dial = call(&runs, For::Dial);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let refused = call(&runs, For::Refused);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(started(&dir), ["proof"], "the others wait");
    dir.file("go", "");
    for (run, headers) in [(proof, 0), (dial, 1), (refused, 1)] {
        assert_eq!(soon("the result", run).await.unwrap().unwrap().len(), headers);
    }
    let mut each = started(&dir);
    each.sort();
    // The dial can take the headers of the run after the refusal.
    assert!(each == ["dial", "proof", "refused"] || each == ["proof", "refused"], "{each:?}");
}

/// The last caller goes: its run ends, and the next caller does not wait for it.
#[tokio::test]
async fn a_run_that_nobody_waits_for_ends() {
    let dir = Dir::new("runs-dropped");
    let runs = runs(&dir, GIVES);
    let first = call(&runs, For::Dial);
    until("the start", || started(&dir).len() == 1).await;
    first.abort();
    let _ = first.await;
    let next = call(&runs, For::Dial);
    until("the next run", || started(&dir).len() == 2).await;
    dir.file("go", "");
    soon("the result", next).await.unwrap().unwrap();
}

/// After "signed out", nothing runs until the caller says that something
/// changed. Another failure does not stop the next run.
#[tokio::test]
async fn nothing_runs_after_signed_out_until_something_changed() {
    let dir = Dir::new("runs-out");
    dir.file("go", "");
    dir.file("ends", "echo; echo 'Signed out:\u{1b}[31m sign in again' >&2; exit 77");
    let runs = runs(&dir, ". ./ends");
    for why in [For::Dial, For::Refused, For::Proof] {
        let e = runs.run(why, &variables()).await.unwrap_err();
        assert!(e.signed_out() && !e.again() && e.other_way(), "{e:?}");
        assert_eq!((e.word(), e.exit_code(), e.said()), ("signed_out", 77, Some("Signed out: sign in again")));
    }
    assert_eq!(started(&dir).len(), 1, "the command was asked again");
    runs.account.changed();
    dir.file("ends", "exit 1");
    for _ in 0..2 {
        let e = runs.run(For::Dial, &variables()).await.unwrap_err();
        assert_eq!((e.word(), e.exit_code(), e.said()), ("credentials", 77, None));
    }
    assert_eq!(started(&dir).len(), 3);
}

/// The limit is the one of the config.
#[tokio::test]
async fn a_run_past_its_limit_is_a_failure_for_now() {
    let dir = Dir::new("runs-limit");
    let json =
        r#"{"url": "wss://h/ws", "command": {"run": ["/bin/sleep", "30"], "headers": ["X"], "limit_seconds": 1}}"#;
    let runs = Config::parse(json.as_bytes(), &dir.0).unwrap().runs.unwrap();
    let e = soon("the limit", runs.run(For::Dial, &variables())).await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("credentials", 75), "{e}");
    assert!(e.to_string().contains("within 1 s"), "{e}");
}

/// The user signs in while a run says "signed out": the next run goes, and it is
/// not the one from before the change.
#[tokio::test]
async fn a_change_during_a_run_is_not_undone_by_its_end() {
    let dir = Dir::new("runs-changed");
    dir.file("ends", "exit 77");
    let runs = runs(&dir, ". ./ends");
    let before = call(&runs, For::Dial);
    until("the start", || started(&dir).len() == 1).await;
    runs.account.changed();
    let after = call(&runs, For::Dial);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(started(&dir).len(), 1, "two runs at one moment");
    dir.file("go", "");
    assert!(soon("the old run", before).await.unwrap().unwrap_err().signed_out());
    let _ = soon("the new run", after).await.unwrap();
    assert_eq!(started(&dir).len(), 2, "the run from before the change served a caller after it");
    // The second run was after the change, so its word holds.
    assert!(runs.account.signed_out().is_some());

    let dir = Dir::new("runs-changed-alone");
    dir.file("ends", "exit 77");
    let runs = self::runs(&dir, ". ./ends");
    let before = call(&runs, For::Dial);
    until("the start", || started(&dir).len() == 1).await;
    runs.account.changed();
    dir.file("go", "");
    assert!(soon("the old run", before).await.unwrap().unwrap_err().signed_out());
    assert!(runs.account.signed_out().is_none(), "a user who signed in is signed out");
}

/// A success of the command is the proof for each target of the config, until it
/// is old or something changed.
#[tokio::test]
async fn a_young_success_is_the_proof_of_each_target() {
    let dir = Dir::new("runs-proof");
    dir.file("go", "");
    let runs = runs(&dir, GIVES);
    let fresh = Duration::from_secs(60);
    runs.run(For::Dial, &variables()).await.unwrap();
    for _ in 0..5 {
        runs.prove(fresh, &variables()).await.unwrap();
    }
    assert_eq!(started(&dir), ["dial"]);
    runs.prove(Duration::ZERO, &variables()).await.unwrap();
    runs.account.changed();
    runs.prove(fresh, &variables()).await.unwrap();
    assert_eq!(started(&dir), ["dial", "proof", "proof"]);
}
