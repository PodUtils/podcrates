//! The row `netns wire`: the wire of a network namespace in a new user
//! namespace. The child makes the namespaces as `pod-hold` does, then tries
//! the wire as `WireChoice::Auto` does ([`crate::wire::try_wire`]).

use super::*;
use crate::verdict::items;
use crate::wire::{Attempt, try_wire};

/// The row of an attempt: `ok` with `wire tun`, or `wire veth` and the
/// errno of the TUN; `denied` with `wire none`, both errnos, and the errno
/// of the veth pair.
pub fn wire_outcome(a: &Attempt) -> Outcome {
    let name = |e: Option<Errno>| e.map_or_else(|| "none".to_string(), |e| e.name());
    match (a.wire, a.veth) {
        (Some(kind), _) => {
            let mut rows = vec![("wire", kind.word())];
            let tun = name(a.tun);
            if a.tun.is_some() {
                rows.push(("tun", &tun));
            }
            Outcome::ok_with(items(&rows))
        }
        (None, veth) => {
            let (tun, veth_word) = (name(a.tun), name(veth));
            let reason = items(&[("wire", "none"), ("tun", &tun), ("veth", &veth_word)]);
            Outcome { reason, ..Outcome::denied(veth.or(a.tun).unwrap_or(Errno(0))) }
        }
    }
}

pub(super) fn p_netns_wire() -> Outcome {
    if let Err(skip) = one_thread() {
        return skip;
    }
    if let Err((step, e)) = crate::userns::enter(&crate::userns::Maps::of_caller()) {
        return Outcome::skip(Some(e), format!("{} failed with {}; the wire was not tried", step.name(), e.name()));
    }
    if let Err(e) = sys::unshare(sys::CLONE_NEWNET) {
        let what = "unshare(CLONE_NEWNET) in the user namespace";
        return Outcome::skip(Some(e), format!("{what} failed with {}; the wire was not tried", e.name()));
    }
    wire_outcome(&try_wire())
}
