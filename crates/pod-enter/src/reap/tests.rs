use std::process::{Command, Stdio};

use super::*;

/// A plan that keeps no PID namespace of its own and gets no relay makes
/// no setup, and says why the end reaches the child only; a PID namespace
/// is ended by its init.
#[test]
fn a_run_with_no_relay_has_no_setup() {
    let none = Pid::default();
    let s = Setup::of(&none);
    assert!(s.children().is_none());
    assert!(matches!(s.finish(&none, 1), Reap::ChildOnly(_)));
    let own = Pid { own: true, relay: true, ..Pid::default() };
    assert_eq!(Setup::of(&own).finish(&own, 1), Reap::PidNamespace);
}

/// A relay that reaps gets the path of its children file, and the failure
/// of the fork removes the leaf that the setup made.
#[test]
fn a_relay_that_reaps_gets_the_children_file() {
    let reaps = Pid { relay: true, reap: true, ..Pid::default() };
    let s = Setup::of(&reaps);
    assert!(s.children().is_some());
    let leaf = s.leaf.clone();
    s.discard();
    if let Ok(p) = leaf {
        assert!(!p.exists(), "the leaf {} stays", p.display());
    }
}

/// A child that no entry made: the end gives SIGKILL to it.
#[test]
fn the_end_of_a_child_with_no_relay_kills_it() {
    let mut p = Command::new("sleep").arg("30").spawn().unwrap();
    let child = Child::of(i64::from(p.id()));
    child.end().unwrap();
    assert_eq!(child.wait().unwrap(), 137);
    let _ = p.wait();
}

/// The listing of the children of a process and the kill of each one.
#[test]
fn the_end_kills_each_child_of_the_relay() {
    let mut sh = Command::new("sh").args(["-c", "sleep 31 & sleep 32 & wait"]).stdout(Stdio::null()).spawn().unwrap();
    let pid = i64::from(sh.id());
    for _ in 0..200 {
        if children_of(pid).is_some_and(|c| c.len() == 2) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let Some(kids) = children_of(pid).filter(|c| c.len() == 2) else {
        let _ = sh.kill();
        let _ = sh.wait();
        return pod_testkit::host::skip_line("the kernel has no children file for this process");
    };
    assert_eq!(kill_listed(&|| children_of(pid)), 2);
    kill_until_empty(&|| children_of(pid).map(|c| c.into_iter().filter(|k| kids.contains(k)).collect()));
    let _ = sh.kill();
    let _ = sh.wait();
}
