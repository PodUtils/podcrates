use crate::support;
use pod_core::BoxFuture;
use pod_ways::{Cause, Door, Facts, Miss, Seen, Serving, Shared};
use std::sync::Arc;
use tokio::sync::Notify;
/// A door with a pair that its owner stops at `stop`.
pub struct Stops {
    facts: Facts,
    pub stop: Notify,
}

impl Stops {
    pub fn new(id: &str) -> Arc<Self> {
        Arc::new(Self { facts: support::facts(id, 0, false), stop: Notify::new() })
    }
}

impl Door for Stops {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn listen(&self, _shared: Arc<Shared>, _seen: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>> {
        let service = async {
            self.stop.notified().await;
            Miss::Over(Cause::Stopped, "The owner stopped the pair.".into())
        };
        Box::pin(async { Ok(Box::pin(service) as Serving<'_>) })
    }
}
