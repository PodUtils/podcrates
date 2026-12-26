//! The user's own relay (PodUtils/podssh#381, ask 2) and the default
//! deployment: a host of a list that the user named, or of the default
//! deployment (`ajam-relay`). A cap of a session that it publishes above
//! [`session_byte_cap`](super::session_byte_cap) gives a larger budget, and
//! [`UNLIMITED`] (or a JS safe-integer max [`JS_MAX_SAFE_INTEGER`]) gives none.
//! Non-explicit third-party relays keep the compiled-in rule: a larger cap
//! never raises the budget.

use crate::context::Context;
use crate::pool::Limits;
use crate::settings::Reads;

use super::Relay;

/// No cap of a session, as the client holds it: the largest whole number,
/// which some relays publish. A client of an older build reads it as a cap above its own
/// and keeps its own budget.
pub const UNLIMITED: u64 = u64::MAX;

/// JavaScript's `Number.MAX_SAFE_INTEGER` (`2^53 - 1`, ~8 PiB), the
/// contract's no cap: a relay that publishes this cap or a higher one is
/// treated as [`UNLIMITED`].
pub const JS_MAX_SAFE_INTEGER: u64 = pod_relay_core::contract::ssh::NO_BYTE_CAP;

/// Whether `cap` represents an uncapped session (`>= JS_MAX_SAFE_INTEGER`,
/// including [`UNLIMITED`]).
pub fn is_unlimited(cap: u64) -> bool {
    cap >= JS_MAX_SAFE_INTEGER
}

/// Whether `host` is of the default deployment (the service `ajam-relay` of
/// `pod-services`): one of its endpoints, or a host of its pool's parent
/// domain ([`crate::pool::same_deployment`]).
pub fn default_deployment(host: &str) -> bool {
    let named = super::deployment().endpoints().iter().any(|e| e.host().eq_ignore_ascii_case(host));
    named || crate::pool::same_deployment(super::default_relay_host(), host)
}

/// The cap of a session that `host` `published`, when the relay's published
/// cap is trusted to lift the client's budget: a host of a list that the user
/// named (`explicit`) OR a host of the default deployment (`ajam-relay`).
/// Caps at or above [`JS_MAX_SAFE_INTEGER`] normalize to [`UNLIMITED`].
/// `None` for non-explicit third-party relays, and where nothing was published.
pub fn own_cap(explicit: bool, host: &str, published: Option<u64>) -> Option<u64> {
    published
        .filter(|_| explicit || default_deployment(host))
        .map(|cap| if is_unlimited(cap) { UNLIMITED } else { cap })
}

/// The byte budget at a trusted relay ([`Limits::own`]) whose cap is above
/// [`session_byte_cap`](super::session_byte_cap): `cap.saturating_sub(margin).min(cap / 20 * 19)`
/// (overflow-free, 95% for large caps), and no budget under [`UNLIMITED`] or
/// `>= JS_MAX_SAFE_INTEGER`. `None` for each other relay and cap: the
/// compiled-in rule applies.
pub(super) fn budget(limits: &Limits) -> Option<u64> {
    let cap = limits.max_session_bytes.filter(|cap| limits.own && *cap > super::session_byte_cap())?;
    Some(if is_unlimited(cap) { UNLIMITED } else { super::under_high_cap(cap) })
}

/// At a session that `relay` opened, from a list that the user named when
/// `explicit`: where `relay` is trusted ([`own_cap`]) and its offer, kept
/// within a day (`forward_layer::kept`), or cached pool limits published a cap
/// of a session, the limits of the run take that cap with [`Limits::own`], and
/// the budgets of the run go by it. For non-primary hosts of the default
/// deployment (e.g. `mw-*` or regional workers) with no standalone offer or
/// pool file, falls back to the default deployment primary's cached limits and
/// then `ctx.in_use().max_session_bytes`. Else the run keeps the limits of the
/// open, not its own. No read of the offer here: that is a second connection
/// beside the session's. Gives the cap that the run took.
pub fn adopt(ctx: &Context, explicit: bool, relay: &Relay) -> Option<u64> {
    adopt_said(ctx, explicit, relay, None)
}

/// [`adopt`] at a session whose relay `said` its cap in the answer to the
/// upgrade (`RelaySession::session_bytes`): that number goes before each kept
/// one. A relay that is not trusted can lower the budget of the run with it, and
/// never raise it. `Settings::session_budget` stays a limit under it.
pub fn adopt_said(ctx: &Context, explicit: bool, relay: &Relay, said: Option<u64>) -> Option<u64> {
    let limits = ctx.in_use();
    let published = said
        .or_else(|| crate::forward_layer::kept::kept_now(&ctx.cache, relay).and_then(|o| o.max_session_bytes))
        .or_else(|| crate::pool::cached_limits(&ctx.cache, &relay.host).max_session_bytes)
        .or_else(|| {
            default_deployment(&relay.host).then(|| {
                crate::pool::cached_limits(&ctx.cache, super::default_relay_host())
                    .max_session_bytes
                    .or(limits.max_session_bytes)
            })?
        });
    let cap = own_cap(explicit, &relay.host, published);
    ctx.set_in_use(Limits {
        max_session_bytes: cap.or(said).or(limits.max_session_bytes),
        own: cap.is_some(),
        ..limits
    });
    cap
}

/// The cap of a session of the reverse road that `relay` published, in its
/// offer, kept within a day (`forward_layer::kept`), or in the limits of its
/// cached pool; `None` where neither holds the member
/// `max_reverse_session_bytes`. The cap of a forward session says nothing of
/// the reverse road, so it is not taken in its place. No read of the document
/// here: `forward_layer::offer::ask` and `kept::keep_now` read and keep it.
pub fn reverse_cap(ctx: &Context, relay: &Relay) -> Option<u64> {
    crate::forward_layer::kept::kept_now(&ctx.cache, relay)
        .and_then(|offer| offer.max_reverse_session_bytes)
        .or_else(|| crate::pool::cached_limits(&ctx.cache, &relay.host).max_reverse_session_bytes)
}

/// The bytes that can wait at `relay` for one receiver of the reverse road, as
/// it published them (`limits.reverse_queue_bytes`), from the same two places
/// as [`reverse_cap`]; `None` where neither holds the member.
pub fn reverse_queue(ctx: &Context, relay: &Relay) -> Option<u64> {
    crate::forward_layer::kept::kept_now(&ctx.cache, relay)
        .and_then(|offer| offer.reverse_queue_bytes)
        .or_else(|| crate::pool::cached_limits(&ctx.cache, &relay.host).reverse_queue_bytes)
}

/// The window of each end of the layer on a link of the reverse road, at a
/// relay that published `queue` ([`reverse_queue`]) and whose cap of a session
/// is `cap` ([`reverse_cap`]): three quarters of the queue, from
/// `pod_session::replay::pair_window`, and an eighth of a cap at most, as on
/// the forward road (`forward_layer::offer::window_under`). With nothing
/// published it is 768 KiB. An operator gives it to
/// `pod_session::Settings::with_pair_window`, a node to
/// `reverse::Layered::within`.
pub fn reverse_window(queue: Option<u64>, cap: Option<u64>) -> usize {
    let window = pod_session::replay::pair_window(queue);
    match cap.filter(|cap| *cap > 0 && !is_unlimited(*cap)) {
        Some(cap) => window.min(crate::forward_layer::offer::window_under(cap)),
        None => window,
    }
}

/// The bytes of one link, both ways, at which the layer moves a session of
/// the reverse road to a new link (`pod_session::Settings::move_bytes`), at a
/// relay whose cap of a session the caller knows: published by the relay
/// ([`reverse_cap`]), or given by the user. It is the move of the forward road under the same cap
/// at a trusted relay (`Offer::fit_at`): 0, no move for bytes, where the
/// relay has no cap ([`is_unlimited`]). `None`, and a cap of 0, are a relay
/// whose cap nobody knows: `pod_session::resume::MOVE_BYTES`, which is safe
/// under the cap of 64 MiB that a relay can have.
///
/// Give the settings the window of [`reverse_window`] under the same cap: the
/// window of the pair's road alone can be more than the quarter that this move
/// leaves.
pub fn reverse_move_bytes(cap: Option<u64>) -> u64 {
    let max_session_bytes = cap.filter(|cap| *cap > 0);
    let offer = crate::forward_layer::Offer { max_session_bytes, ..Default::default() };
    offer.fit_at(pod_session::Settings::default(), true).move_bytes
}

/// Fetch `/relays.json` in the background once a day for an explicit relay or
/// any host of the default deployment (including `mw-*`) so its published
/// `limits.max_session_bytes` and Split-HTTP advertisement are kept for
/// [`adopt`]. Silent on failure: never blocks or fails the session. Under
/// [`Reads::Always`] alone.
pub(crate) fn spawn_offer_refresh(ctx: Context, relay: Relay, trust: pod_ws::Trust) {
    if crate::forward_layer::kept::kept_now(&ctx.cache, &relay).is_some() {
        return;
    }
    spawn_offer_refresh_now(ctx, relay, trust);
}

/// Evict any cached offer and cached pool session byte cap for `relay`, clear
/// the in-use adopted cap on `ctx`, and trigger a background `/relays.json`
/// refresh (when `!plain_loopback`, under [`Reads::Always`]). Called on WS `1009` or Split-HTTP
/// cap-hit close so a server cap rollback (e.g. `1 GiB -> 64 MiB`) self-heals
/// immediately.
pub(crate) fn evict_and_refresh_cap(ctx: Context, relay: Relay, trust: pod_ws::Trust, plain_loopback: bool) {
    crate::forward_layer::kept::forget(&ctx.cache, &relay);
    crate::pool::forget_session_cap(&ctx.cache, &relay.host);
    if default_deployment(&relay.host) {
        crate::pool::forget_session_cap(&ctx.cache, super::default_relay_host());
    }
    let limits = ctx.in_use();
    ctx.set_in_use(Limits { max_session_bytes: None, own: false, ..limits });
    if !plain_loopback {
        spawn_offer_refresh_now(ctx, relay, trust);
    }
}

/// Decide whether to spawn a background `/relays.json` offer refresh during a
/// forward connect: on a minted token (when pool refresh isn't already due) or
/// on a cached token for any default-deployment host over TLS. `true` asks the
/// caller for the refresh of the pool, the one read of [`Reads::AfterMint`].
pub(crate) fn maybe_refresh_offer(
    ctx: &Context,
    relay: &Relay,
    primary: &str,
    trust: &pod_ws::Trust,
    explicit: bool,
    origin: crate::token::Origin,
    tls: bool,
) -> bool {
    let minted = origin == crate::token::Origin::Minted;
    match ctx.settings.reads {
        Reads::Always => {}
        Reads::AfterMint => return minted && !explicit,
        Reads::Never => return false,
    }
    if minted {
        if !explicit && crate::pool::needs_refresh(&ctx.cache, primary, crate::pool::now_ms()) {
            return true;
        }
        if explicit || default_deployment(&relay.host) {
            spawn_offer_refresh(ctx.clone(), relay.clone(), trust.clone());
        }
    } else if origin == crate::token::Origin::Cache && tls && default_deployment(&relay.host) {
        spawn_offer_refresh(ctx.clone(), relay.clone(), trust.clone());
    }
    false
}

fn spawn_offer_refresh_now(ctx: Context, relay: Relay, trust: pod_ws::Trust) {
    if ctx.settings.offline || ctx.settings.reads != Reads::Always {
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
