use super::*;
use pod_hostprobe::subid::Range;

fn plan(range: Option<Range>) -> Plan {
    Plan { userns_range: range, ..crate::tests::plain_plan() }
}

const RANGE: Range = Range { start: 1_000_000, count: 1_000_000_000 };

/// A caller that is uid 0 gets `0 START COUNT` for the uid and the gid,
/// and the parent writes them with `setgroups` allowed.
#[test]
fn a_caller_of_uid_0_gets_the_range_from_0() {
    let maps = rung_maps(&plan(Some(RANGE)), (0, 0), 0).unwrap().expect("the range applies");
    assert_eq!(maps.uid_line(), b"0 1000000 1000000000\n");
    assert_eq!(maps.gid_line(), b"0 1000000 1000000000\n");
    assert!(maps.needs_privilege(), "the parent writes it, and setgroups stays allow");
    assert!(maps.tools().is_none());
}

/// No range, or a caller that is not uid 0: the field has no effect.
#[test]
fn no_range_or_a_caller_that_is_not_uid_0_keeps_the_ids_of_the_caller() {
    assert!(rung_maps(&plan(None), (0, 0), 0).unwrap().is_none());
    assert!(rung_maps(&plan(Some(RANGE)), (0, 0), 1000).unwrap().is_none());
    assert!(applies(&plan(Some(RANGE)), 0) && !applies(&plan(Some(RANGE)), 1000) && !applies(&plan(None), 0));
}

/// A range with no id, or past the last id, and ids outside it, are
/// refused before the fork.
#[test]
fn a_range_or_ids_that_the_kernel_cannot_map_are_refused() {
    let refused = |range: Range, ids: (u32, u32)| {
        let e = rung_maps(&plan(Some(range)), ids, 0).err().expect("a refusal").to_string();
        assert!(e.contains("of the plan"), "{e}");
        e
    };
    refused(Range { start: 5, count: 0 }, (0, 0));
    refused(Range { start: u32::MAX, count: 1 }, (0, 0));
    assert!(refused(RANGE, (1_000_000_000, 0)).contains("not in it"));
    refused(RANGE, (0, 1_000_000_000));
    refused(RANGE, (0, 7));
    assert!(rung_maps(&plan(Some(Range { start: 5, count: 10 })), (9, 9), 0).unwrap().is_some());
}

/// The chroot rung has no user namespace: a plan with a range does not
/// fall back to it.
#[test]
fn the_fallback_to_chroot_is_refused_with_a_range() {
    assert!(refuse_fallback(&plan(None), "x").is_ok());
    let e = refuse_fallback(&plan(Some(RANGE)), "the namespace rung refused").unwrap_err().to_string();
    assert!(e.contains("1000000:1000000000") && e.contains("needs the namespace rung"), "{e}");
}
