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
