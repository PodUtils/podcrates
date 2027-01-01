//! Maintain the node's pair at each relay independently.
use std::sync::Arc;
use std::time::Duration;

use pod_core::Event;
use pod_ws::Trust;
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::Context;
use crate::pair::{self, OperatorPart, PairContext, PairError};
use crate::relay::Relay;
use crate::reverse::{self, Exit, Handler, Layered, NodeConfig, Wire};

/// The node uses the same trust and targets at each relay.
#[derive(Clone)]
pub struct Node {
    pub ctx: Context,
    pub trust: Trust,
    pub timeout: Duration,
}

impl Node {
    /// Make and renew one pair at each relay until stopped. Send each new
    /// part over the caller's private channel to its operators. Its index
    /// is the place to update with `Several::replace`. When a road ends for
    /// good, the others still serve. An empty list returns at once.
    pub async fn serve<H: Handler>(
        self,
        relays: Vec<Relay>,
        handler: Layered<H>,
        publish: impl Fn(usize, OperatorPart) + Send + Sync + 'static,
        stop: watch::Receiver<bool>,
    ) -> Vec<(usize, Exit)> {
        let publish = Arc::new(publish);
        let handler = Arc::new(handler);
        let mut nodes = JoinSet::new();
        for (at, relay) in relays.into_iter().enumerate() {
            let (node, handler, publish) = (self.clone(), handler.clone(), publish.clone());
            let stopped = stop.clone();
            nodes.spawn(async move {
                let exit = node.serve_one(relay, handler, |part| publish(at, part), stopped).await;
                (at, exit)
            });
        }
        let mut exits = Vec::new();
        while let Some(exit) = nodes.join_next().await {
            exits.push(exit.expect("node task panicked"));
        }
        exits
    }

    async fn serve_one<H: Handler>(
        &self,
        relay: Relay,
        handler: Arc<Layered<H>>,
        publish: impl Fn(OperatorPart),
        mut stop: watch::Receiver<bool>,
    ) -> Exit {
        let at = PairContext { ctx: &self.ctx, relay: &relay, trust: &self.trust, timeout: self.timeout };
        let mut attempt = 0u32;
        loop {
            let mut wait = Duration::ZERO;
            let made = tokio::select! {
                biased;
                _ = stop.wait_for(|stop| *stop) => return Exit::Stopped,
                made = pair::create(&at) => made,
            };
            match made {
                Ok(mut pair) => {
                    if pair.once {
                        return Exit::Unusable("The relay gave this node a pair for one connection.".into());
                    }
                    pair.layered = Some(true);
                    publish(OperatorPart::of(&pair));
                    let scoped = Arc::new(handler.beside_for(&pair));
                    let state = Arc::new(reverse::NodeState::new(self.ctx.events.clone()));
                    let mut config = NodeConfig {
                        pair,
                        label: None,
                        trust: &self.trust,
                        ctx: &self.ctx,
                        timeout: self.timeout,
                        settings: reverse::Settings { node: state, ..Default::default() },
                        repair: None,
                        wire: Wire::Tls,
                        say: None,
                    };
                    let stopped = async {
                        let _ = stop.wait_for(|stop| *stop).await;
                    };
                    let exit = Box::pin(reverse::run(&mut config, scoped, stopped)).await;
                    if !matches!(exit, Exit::Forbidden(_) | Exit::PairExpired) {
                        return exit;
                    }
                }

                Err(error) => {
                    if let PairError::RateLimited { retry_after: Some(value), .. } = &error {
                        wait = value
                            .parse()
                            .map(Duration::from_secs)
                            .unwrap_or_default()
                            .min(crate::gate::RETRY_AFTER_MOST);
                    }
                    let reason =
                        format!("{} could not issue a pair ({error}), so the node will try again.", relay.name());
                    self.ctx.events.event(Event::warn("reverse.pair", reason));
                }
            }
            attempt = attempt.saturating_add(1);
            tokio::select! {
                _ = stop.wait_for(|stop| *stop) => return Exit::Stopped,
                () = tokio::time::sleep(wait.max(crate::open::backoff(attempt))) => {}
            }
        }
    }
}
