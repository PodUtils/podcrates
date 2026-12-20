//! Drain and overflow reporting when a WARP session closes with active flows
//! or hits a relay limit.

use std::sync::Arc;
use std::time::Duration;

use pod_core::Event;

use super::Closable;

/// True when `reason` names a relay byte cap or WebSocket close 1009.
pub(super) fn is_relay_limit(reason: &str) -> bool {
    reason.contains("1009") || reason.contains("session byte cap") || reason.contains("byte limit of the relay")
}

/// Emit a structured `warp.live.overflow` warning when a session closes with
/// active flows cut or at a relay byte limit.
pub(super) fn emit_overflow(events: &pod_core::Report, draining: bool, reason: &str, cut: usize) {
    if cut == 0 && !is_relay_limit(reason) {
        return;
    }
    let which = if draining { "draining WARP session" } else { "WARP session" };
    let text = if cut > 0 {
        let flows = if cut == 1 { "flow was" } else { "flows were" };
        if is_relay_limit(reason) {
            format!(
                "the {which} ended at the relay limit ({reason}); {cut} open {flows} cut                  (use an uncapped own relay or a non-relay path for large transfers)"
            )
        } else {
            format!("the {which} closed ({reason}); {cut} open {flows} cut")
        }
    } else {
        format!("the {which} ended at the relay limit ({reason})")
    };
    events.event(Event::warn("warp.live.overflow", text));
}

/// Watch a replaced session during its drain window: if it closes early (such
/// as hitting a relay byte cap) or still has open flows when the drain ends,
/// emit a `warp.live.overflow` warning.
pub(super) async fn drain_old<T: Closable>(
    old: Arc<T>,
    reason: &'static str,
    events: pod_core::Report,
    drain: Duration,
    check: Duration,
) {
    let deadline = tokio::time::Instant::now() + drain;
    loop {
        if old.is_closed() {
            let why = old.reason();
            let why = why.as_deref().unwrap_or("unknown");
            emit_overflow(&events, true, why, old.cut_flows());
            return;
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            let why = format!("{reason}: the drain ended");
            old.close(&why);
            let cut = old.cut_flows();
            if cut > 0 {
                emit_overflow(&events, true, &why, cut);
            }
            return;
        }
        let step = check.min(deadline - now);
        tokio::time::sleep(step).await;
    }
}
