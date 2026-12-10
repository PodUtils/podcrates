use super::*;
use crate::select::Selection;
use crate::sys;
use crate::verdict::{Outcome, items};

fn findings(rows: &[(&'static str, Outcome)]) -> Findings {
    Findings { rows: rows.to_vec(), ..Findings::empty() }
}

fn range(uid: &str) -> Outcome {
    Outcome::ok_with(items(&[("uid", uid), ("subuid", "100000:65536"), ("subgid", "100000:65536"), ("usable", "1")]))
}

fn no_range(uid: &str) -> Outcome {
    Outcome::ok_with(items(&[("uid", uid), ("subuid", "no line"), ("subgid", "no line"), ("usable", "0")]))
}

fn tool(state: &str) -> Outcome {
    Outcome::ok_with(items(&[("state", state)]))
}

/// Google Colab: root, AppArmor refuses each fresh proc with `EACCES`, the
/// bind works, a range of root exists, and there is no tun, but a veth pair
/// works in a new network namespace.
fn colab() -> Findings {
    findings(&[
        ("unshare(CLONE_NEWUSER)", Outcome::ok()),
        (USERNS_LEG, Outcome::ok()),
        (PROC_USER_PID, Outcome::denied(sys::EACCES)),
        (PROC_USER_NS, Outcome::denied(sys::EACCES)),
        (PROC_BIND, Outcome::ok()),
        ("subid(caller)", range("0")),
        ("subid(root)", range("0")),
        ("open(/dev/net/tun, O_RDWR)", Outcome::denied(sys::ENOENT)),
        (NETNS_WIRE, Outcome::ok_with(items(&[("wire", "veth"), ("tun", "ENOENT")]))),
    ])
}

/// The test machine: root in an unprivileged container. A fresh proc works
/// only with a PID namespace, the bind works, no range, no tun.
fn test_machine() -> Findings {
    findings(&[
        ("unshare(CLONE_NEWUSER)", Outcome::ok()),
        (USERNS_LEG, Outcome::ok()),
        (PROC_USER_PID, Outcome::ok()),
        (PROC_USER_NS, Outcome::denied(sys::EPERM)),
        (PROC_BIND, Outcome::ok()),
        ("subid(caller)", no_range("0")),
        ("subid(root)", no_range("0")),
        ("open(/dev/net/tun, O_RDWR)", Outcome::denied(sys::ENOENT)),
    ])
}

/// An ordinary host as uid 1000, with a range, both map tools and a tun.
fn full_host() -> Findings {
    findings(&[
        ("unshare(CLONE_NEWUSER)", Outcome::ok()),
        (USERNS_LEG, Outcome::ok()),
        (PROC_USER_PID, Outcome::ok()),
        (PROC_USER_NS, Outcome::ok()),
        (PROC_BIND, Outcome::ok()),
        ("subid(caller)", range("1000")),
        ("newuidmap", tool("present+setuid")),
        ("newgidmap", tool("present+setuid")),
        ("open(/dev/net/tun, O_RDWR)", Outcome::ok()),
        (NETNS_WIRE, Outcome::ok_with(items(&[("wire", "tun")]))),
    ])
}

fn ns(f: &Findings) -> Isolation {
    f.isolation(Rung::Namespace)
}

#[test]
fn a_host_that_refuses_each_fresh_proc_gives_a_bound_proc_and_no_pid_namespace() {
    let want = Isolation { user: User::Range, pid: false, proc: ProcForm::Bound, net: Net::Private };
    assert_eq!(ns(&colab()), want);
}

#[test]
fn a_fresh_proc_that_works_only_in_a_pid_namespace_gives_a_pid_namespace() {
    let want = Isolation { user: User::Identity, pid: true, proc: ProcForm::Fresh, net: Net::Shared };
    assert_eq!(ns(&test_machine()), want);
}

#[test]
fn a_full_host_isolates_user_pid_proc_and_net() {
    let want = Isolation { user: User::Range, pid: true, proc: ProcForm::Fresh, net: Net::Private };
    assert_eq!(ns(&full_host()), want);
}

#[test]
fn a_veth_wire_without_a_tun_gives_a_private_network() {
    assert_eq!(ns(&colab()).net, Net::Private);
}

#[test]
fn no_wire_gives_the_network_of_the_host_even_where_the_tun_opens() {
    let mut f = full_host();
    f.rows.retain(|(n, _)| *n != NETNS_WIRE);
    let none = items(&[("wire", "none"), ("tun", "EPERM"), ("veth", "EPERM")]);
    f.rows.push((NETNS_WIRE, Outcome { reason: none, ..Outcome::denied(sys::EPERM) }));
    assert_eq!(ns(&f).net, Net::Shared);
}

#[test]
fn a_run_with_no_wire_row_reads_the_tun_row() {
    let mut f = full_host();
    f.rows.retain(|(n, _)| *n != NETNS_WIRE);
    assert_eq!(ns(&f).net, Net::Private);
    f.rows.retain(|(n, _)| *n != "open(/dev/net/tun, O_RDWR)");
    assert_eq!(ns(&f).net, Net::Shared);
}

#[test]
fn a_fresh_proc_with_no_pid_namespace_is_fresh_with_pid_false() {
    let mut f = full_host();
    f.rows.retain(|(n, _)| *n != PROC_USER_PID);
    f.rows.push((PROC_USER_PID, Outcome::denied(sys::EPERM)));
    let i = ns(&f);
    assert_eq!((i.pid, i.proc), (false, ProcForm::Fresh));
}

#[test]
fn no_proc_row_that_works_gives_no_proc() {
    let f = findings(&[(PROC_BIND, Outcome::denied(sys::EACCES)), (PROC_USER_NS, Outcome::denied(sys::EACCES))]);
    assert_eq!(ns(&f), Isolation::NONE);
}

#[test]
fn a_range_needs_root_or_both_map_tools() {
    let mut f = full_host();
    f.rows.retain(|(n, _)| *n != "newgidmap");
    f.rows.push(("newgidmap", tool("missing")));
    assert_eq!(ns(&f).user, User::Identity);
    // Root writes its own range with no tool.
    let mut root = full_host();
    root.rows.retain(|(n, _)| *n != "subid(caller)");
    root.rows.push(("subid(caller)", range("0")));
    root.rows.retain(|(n, _)| *n != "newgidmap");
    assert_eq!(ns(&root).user, User::Range);
}

#[test]
fn no_user_namespace_gives_no_user_isolation_whatever_the_range() {
    let mut f = full_host();
    f.rows.retain(|(n, _)| *n != USERNS_LEG && *n != "unshare(CLONE_NEWUSER)");
    assert_eq!(ns(&f).user, User::None);
}

#[test]
fn the_rungs_below_the_namespace_isolate_nothing() {
    let f = full_host();
    for rung in [Rung::Supervise, Rung::Chroot, Rung::Userland, Rung::Interpose, Rung::Unsupported] {
        assert_eq!(f.isolation(rung), Isolation::NONE, "{}", rung.word());
    }
}

#[test]
fn a_guest_rung_isolates_the_four() {
    use crate::ladder::Rung as L;
    let f = Findings::empty();
    for rung in [L::MachineKvm, L::MachinePvm, L::Tcg, L::Incus, L::Runsc, L::Gvx, L::Uml] {
        assert_eq!(of_ladder_rung(&f, rung), Isolation::GUEST, "{}", rung.word());
    }
    assert_eq!(of_ladder_rung(&f, L::OverlayChroot), Isolation::NONE);
}

#[test]
fn the_selection_carries_the_answer_of_its_rung() {
    let mut rows = full_host().rows;
    rows.push(("mount(tmpfs,/mnt)", Outcome::ok()));
    rows.push(("unshare(CLONE_NEWNS)", Outcome::ok()));
    let f = findings(&rows);
    let s = Selection::choose(&f);
    assert_eq!(s.rung, Rung::Namespace);
    assert_eq!(s.isolation, f.isolation(Rung::Namespace));
    let s = Selection::choose(&Findings::empty());
    assert_eq!((s.rung, s.isolation), (Rung::Unsupported, Isolation::NONE));
}
