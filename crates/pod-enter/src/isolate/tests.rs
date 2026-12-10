use super::*;
use crate::ns_join::Join;

fn plan(net: Net, ipc: bool, seccomp: bool) -> Plan {
    Plan { net, ipc, seccomp: seccomp.then(pod_confine::Deny::isolation), ..crate::ns_volume::tests::plan(Vec::new()) }
}

fn join(net: bool, ipc: bool) -> Join {
    Join { pidfd: -1, overlay: false, user: false, pid: false, net, ipc, owner: None, mnt: None }
}

/// The outcome names each part with the words of the report of podvm:
/// `none` is docker's word for `lo` alone.
#[test]
fn the_outcome_names_each_part() {
    let o = isolation_of(&plan(Net::Loopback, true, true));
    assert_eq!(o.to_string(), "net none, ipc private, seccomp on");
    assert_eq!(isolation_of(&plan(Net::Host, false, false)).to_string(), "net host, ipc host, seccomp off");
    let joined = Isolation { net: NetOutcome::Joined, ipc: IpcOutcome::Joined, seccomp: true };
    assert_eq!(joined.to_string(), "net joined, ipc joined, seccomp on");
}

/// The chroot rung and the entry with no chroot have no network and no IPC
/// namespace of their own: a plan with one is refused before the fork,
/// and a plan with neither passes with the host's.
#[test]
fn an_entry_with_no_namespace_refuses_a_net_or_an_ipc_namespace() {
    for (net, ipc, what) in [(Net::Loopback, false, "network"), (Net::Host, true, "IPC")] {
        let e = prepare(&plan(net, ipc, false), None, Some("the chroot rung")).err().expect("refused");
        let text = e.to_string();
        assert!(text.contains(&format!("the {what} namespace of the plan needs the namespace rung")), "{text}");
        assert!(text.contains("the chroot rung has none of its own"), "{text}");
    }
    let p = prepare(&plan(Net::Host, false, true), None, Some("the chroot rung")).expect("no namespace asked");
    assert_eq!(p.outcome.to_string(), "net host, ipc host, seccomp on");
    assert!(!p.net && !p.ipc && p.filter.is_some());
    assert!(refuse_fallback(&plan(Net::Loopback, true, false), "the rung refused").is_err());
    assert!(refuse_fallback(&plan(Net::Host, false, true), "the rung refused").is_ok());
}

/// A join enters the network and the IPC namespaces of the run where they
/// are not the caller's. A plan that asks for one, into a run that shares
/// the caller's, is refused: the payload would run in it.
#[test]
fn a_join_enters_the_namespaces_of_the_run_or_refuses() {
    let p = plan(Net::Loopback, true, true);
    let j = join(true, true);
    let got = prepare(&p, Some(&NsEntry::Join(j, None)), Some("a join")).expect("a run with both");
    assert_eq!(got.outcome.to_string(), "net joined, ipc joined, seccomp on");
    // The child of a join makes no namespace: `setns` enters the run's.
    assert!(!got.net && !got.ipc);
    for (j, what) in [(join(false, true), "network"), (join(true, false), "IPC")] {
        let e = prepare(&p, Some(&NsEntry::Join(j, None)), Some("a join")).err().expect("refused");
        assert!(e.to_string().contains(&format!("the run shares the {what} namespace of the caller")), "{e}");
    }
    let host = prepare(&plan(Net::Host, false, false), Some(&NsEntry::Join(join(false, false), None)), Some("a"));
    assert_eq!(host.expect("no namespace asked").outcome.to_string(), "net host, ipc host, seccomp off");
}

/// The join adds the network and the IPC namespaces of the run to its one
/// call, under a step of its own.
#[test]
fn the_join_flags_carry_the_net_and_the_ipc_namespaces() {
    let j = join(true, true);
    assert_eq!(j.flags() & (sys::CLONE_NEWNET | sys::CLONE_NEWIPC), sys::CLONE_NEWNET | sys::CLONE_NEWIPC);
    assert_eq!(j.step(), crate::ns_join::NS_JOIN_NET_STEP);
    assert_eq!(join(false, false).flags() & (sys::CLONE_NEWNET | sys::CLONE_NEWIPC), 0);
    assert_eq!(join(false, false).step(), crate::NS_JOIN_STEP);
    assert!(crate::ns_setup_step(crate::ns_join::NS_JOIN_NET_STEP).is_some_and(|s| s.contains("network or IPC")));
}

/// The steps of the rung have names for the line of a refusal, and bytes
/// of their own.
#[test]
fn each_step_has_a_name_and_a_byte_of_its_own() {
    assert_eq!(crate::ns_setup_step(NS_NET_STEP), Some("unshare(CLONE_NEWNET)"));
    assert_eq!(crate::ns_setup_step(NS_IPC_STEP), Some("unshare(CLONE_NEWIPC)"));
    assert!(crate::ns_setup_step(NS_LO_STEP).is_some_and(|s| s.contains("lo")));
    // The filter is no setup step: its refusal stops the payload.
    assert_eq!(crate::ns_setup_step(SECCOMP_STEP), None);
    for b in [NS_NET_STEP, NS_LO_STEP, NS_IPC_STEP, SECCOMP_STEP] {
        assert_eq!(crate::ns_setup_step(b).is_some(), step_name(b).is_some(), "the byte {b} is another step's");
    }
}

/// A refused filter names its call and its errno; `EACCES` says why.
#[test]
fn a_refused_filter_names_its_call() {
    let e = failure(SECCOMP_STEP, sys::EACCES, 0).expect("the filter").to_string();
    assert!(e.contains("seccomp(SECCOMP_SET_MODE_FILTER): EACCES (13)"), "{e}");
    assert!(e.contains("no CAP_SYS_ADMIN"), "{e}");
    let e = failure(SECCOMP_STEP, sys::EPERM, 1).expect("no_new_privs").to_string();
    assert!(e.contains("prctl(PR_SET_NO_NEW_PRIVS): EPERM (1)"), "{e}");
    assert!(failure(NS_NET_STEP, sys::EPERM, 0).is_none());
    let text = crate::status::step_failure(&plan(Net::Host, false, true), SECCOMP_STEP, sys::EINVAL, 0).to_string();
    assert!(text.contains("the seccomp filter of the plan"), "{text}");
}

/// A deny list that `pod-confine` refuses is refused before the fork.
#[test]
fn a_bad_deny_list_is_refused_before_the_fork() {
    let mut p = plan(Net::Host, false, false);
    p.seccomp = Some(vec![pod_confine::Deny::call("getpid", sys::SYS_GETPID, 0)]);
    let e = prepare(&p, None, Some("the chroot rung")).err().expect("refused").to_string();
    assert!(e.contains("the deny rule of getpid has the errno 0"), "{e}");
}

/// A refused join of a run with a network or an IPC namespace of its own
/// does not fall back to the caller's: the fallback cannot enter the run's.
/// A plan that asks for the namespace itself gets a new one there.
#[test]
fn a_refused_join_of_an_isolated_run_does_not_fall_back_to_the_host() {
    let cause = "setns(pidfd) (EPERM (1))";
    let host = plan(Net::Host, false, false);
    let e = refuse_join_fallback(&host, true, false, cause).expect_err("refused").to_string();
    assert!(e.contains("network namespace of the caller") && e.contains(cause), "{e}");
    let e = refuse_join_fallback(&host, false, true, cause).expect_err("refused").to_string();
    assert!(e.contains("IPC namespace of the caller"), "{e}");
    assert!(refuse_join_fallback(&plan(Net::Loopback, true, false), true, true, cause).is_ok());
    assert!(refuse_join_fallback(&host, false, false, cause).is_ok());
}
