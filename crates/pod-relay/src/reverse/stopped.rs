//! The end of a node whose pair the owner stopped, as the relay says it: with
//! the Close of the node's socket, or with a `403` in words of its own to a
//! node that was away at the stop.

use pod_relay_core::contract::ssh::reverse::PAIR_STOPPED;

use super::node::{Exit, NodeConfig};
use crate::pair;

/// The renewal of a node's pair ended: the relay said that its owner stopped it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stopped;

/// Whether `body`, of a `403` to a node's token, says that the owner stopped the
/// pair. Each other `403` can pass, or has another cause: a pair that expired, a
/// relay with another table of pairs, or a page on the way.
pub fn is_stopped(body: &str) -> bool {
    body.trim_end() == PAIR_STOPPED
}

/// End the node: its stored pair goes. A pair stored under the label since is
/// the next one, and stays (podssh T-395).
pub(super) fn exit(config: &NodeConfig<'_>) -> Exit {
    let cache = &config.ctx.cache;
    if let Some(label) = &config.label
        && matches!(pair::load(cache, label), Ok(Some(kept)) if kept.name == config.pair.name)
    {
        let _ = pair::remove(cache, label);
    }
    Exit::PairStopped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exact_words_alone_are_a_stop() {
        assert!(is_stopped("reverse: pair stopped\n") && is_stopped("reverse: pair stopped"));
        for other in
            ["reverse: forbidden\n", "", "pair stopped", "reverse: pair stopped by nobody", "<p>reverse: pair stopped"]
        {
            assert!(!is_stopped(other), "{other:?}");
        }
    }
}
