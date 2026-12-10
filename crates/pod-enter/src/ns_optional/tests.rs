use super::*;

/// The devpts of the payload for each owner of the mount namespace and each
/// source of the plan (PodUtils/podvm#736): `New` mounts a new instance
/// where a user namespace owns the mounts (the rung's or the caller's), and
/// binds the caller's devpts elsewhere; `Caller` binds the caller's devpts
/// on each rung. A caller in its own user namespace with `Caller` keeps the
/// pty that it opened before the entry.
#[test]
fn the_devpts_of_the_payload_follows_the_plan_and_the_user_namespace() {
    // (the source, the rung's user namespace, the caller's, a new instance)
    let table = [
        (PtsSource::New, true, false, true),
        (PtsSource::New, false, true, true),
        (PtsSource::New, true, true, true),
        (PtsSource::New, false, false, false),
        (PtsSource::Caller, true, false, false),
        (PtsSource::Caller, false, true, false),
        (PtsSource::Caller, true, true, false),
        (PtsSource::Caller, false, false, false),
    ];
    for (pts, rung, caller, want) in table {
        assert_eq!(devpts_instance(pts, rung, caller), want, "{pts:?}, the rung's {rung}, the caller's {caller}");
    }
    assert_eq!(PtsSource::default(), PtsSource::New, "the default keeps the new instance");
}

/// The refusal of a fresh proc calls for the bind at `EPERM` and at
/// `EACCES` (an AppArmor profile that denies a proc mount), for a rung in a
/// user namespace and for a caller with `CAP_SYS_ADMIN`; another errno
/// writes the line. A caller with neither gets no bind.
#[test]
fn a_refused_fresh_proc_calls_for_the_bind_at_eperm_and_eacces() {
    // (the errno, a user namespace, a root caller, the bind)
    let table = [
        (sys::EPERM, true, false, true),
        (sys::EACCES, true, false, true),
        (sys::ENOENT, true, false, false),
        (sys::EPERM, false, true, true),
        (sys::EACCES, false, true, true),
        (sys::ENOENT, false, true, false),
        (sys::EPERM, false, false, false),
        (sys::EACCES, false, false, false),
        (sys::ENOENT, false, false, false),
    ];
    for (e, user, root, want) in table {
        assert_eq!(calls_for_bind(e, user, root), want, "errno {}, user {user}, root {root}", e.0);
    }
}

/// A PID namespace of the entry never binds the host's `/proc`, whatever
/// the errno, the user namespace or the caller; with none it gives the
/// result of `calls_for_bind`.
#[test]
fn a_pid_namespace_never_binds_the_host_proc() {
    for e in [sys::EPERM, sys::EACCES, sys::ENOENT] {
        for user in [true, false] {
            for root in [true, false] {
                assert!(!binds_host_proc(e, user, root, true), "errno {}, user {user}, root {root}", e.0);
                assert_eq!(binds_host_proc(e, user, root, false), calls_for_bind(e, user, root));
            }
        }
    }
}

/// The crate exports the rule: the path of a consumer gives the same
/// answer as the module.
#[test]
fn binds_host_proc_is_public() {
    assert!(crate::binds_host_proc(sys::EPERM, true, false, false));
    assert!(!crate::binds_host_proc(sys::EPERM, true, false, true));
}
