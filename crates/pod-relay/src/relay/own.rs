//! The user's own relay (PodUtils/podssh#381, ask 2): a host of a list that
//! the user named, not of the default deployment. A cap of a session that
//! it publishes above the default deployment's cap gives a larger budget,
//! and [`UNLIMITED`] gives none. Each other relay keeps the rule of the
//! default deployment: a larger cap never raises the budget.

use crate::context::Context;
use crate::pool::Limits;

use super::Relay;

/// The `max_session_bytes` of a relay with no cap of a session: the largest
/// whole number. A client of an older build reads it as a cap above its own
/// and keeps its own budget.
pub const UNLIMITED: u64 = u64::MAX;

/// Whether `host` is of the default deployment (the service `ajam-relay` of
/// `pod-services`): one of its endpoints, or a host of its pool's parent
/// domain ([`crate::pool::same_deployment`]). Its limits stay the client's
/// own.
pub fn default_deployment(host: &str) -> bool {
    let named = super::deployment().endpoints().iter().any(|e| e.host().eq_ignore_ascii_case(host));
    named || crate::pool::same_deployment(super::default_relay_host(), host)
}

/// The cap of a session that `host` `published`, where the relay is the
/// user's own: a host of a list that the user named (`explicit`) that is
/// not of the default deployment. `None` for each other relay, and where
/// nothing was published.
pub fn own_cap(explicit: bool, host: &str, published: Option<u64>) -> Option<u64> {
    published.filter(|_| explicit && !default_deployment(host))
}

/// The byte budget at the user's own relay ([`Limits::own`]) whose cap is
/// above the default deployment's cap: the same margin under the cap, or
/// three quarters of it where that is more, and no budget under
/// [`UNLIMITED`]. `None` for each other relay and cap: the rule of the
/// default deployment applies.
pub(super) fn budget(limits: &Limits) -> Option<u64> {
    let cap = limits.max_session_bytes.filter(|cap| limits.own && *cap > super::session_byte_cap())?;
    Some(if cap == UNLIMITED { UNLIMITED } else { super::under_cap(cap) })
}

/// At a session that `relay` opened, from a list that the user named when
/// `explicit`: where `relay` is the user's own ([`own_cap`]) and its offer,
/// kept within a day (`forward_layer::kept`), published a cap of a session,
/// the limits of the run take that cap with [`Limits::own`], and the budgets
/// of the run go by it. Else the run keeps the limits of the open, not its
/// own. No read of the offer here: that is a second connection beside the
/// session's. Gives the cap that the run took.
pub fn adopt(ctx: &Context, explicit: bool, relay: &Relay) -> Option<u64> {
    let published = crate::forward_layer::kept::kept_now(&ctx.cache, relay)
        .and_then(|o| o.max_session_bytes)
        .or_else(|| crate::pool::cached_limits(&ctx.cache, &relay.host).max_session_bytes);
    let cap = own_cap(explicit, &relay.host, published);
    let limits = ctx.in_use();
    ctx.set_in_use(Limits { max_session_bytes: cap.or(limits.max_session_bytes), own: cap.is_some(), ..limits });
    cap
}

/// Fetch `/relays.json` in the background once a day for an explicit
/// non-default relay so its published `limits.max_session_bytes` is kept for
/// [`adopt`]. Silent on failure: never blocks or fails the session.
pub(crate) fn spawn_offer_refresh(ctx: Context, relay: Relay, trust: pod_ws::Trust) {
    if crate::forward_layer::kept::kept_now(&ctx.cache, &relay).is_some() {
        return;
    }
    tokio::spawn(async move {
        if let Ok(offer) = crate::forward_layer::offer::ask(&ctx, &relay, &trust, crate::open::CONNECT_TIMEOUT).await {
            crate::forward_layer::kept::keep_now(&ctx.cache, &relay, &offer);
        }
    });
}

#[cfg(test)]
#[path = "own_tests.rs"]
mod tests;
