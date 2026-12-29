use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{BoxFuture, Event, Events};
use pod_session::{Settings, keep::Keeper};
use tokio::io::DuplexStream;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use crate::Facts;

/// Each door receives the same application, keeper and admission settings.
pub struct Shared {
    pub keeper: Arc<Keeper<DuplexStream>>,
    pub open: Arc<dyn Fn() -> BoxFuture<'static, Result<DuplexStream, String>> + Send + Sync>,
    pub settings: Settings,
    pub budget: usize,
}

/// A registered door serves until its future ends. Dropping that future
/// must stop the listener. Dropping an unfinished listen cancels registration.
pub type Serving<'a> = BoxFuture<'a, ()>;

pub trait Door: Send + Sync {
    fn facts(&self) -> &Facts;
    /// Return the service future only after registration succeeds.
    fn listen(&self, shared: Arc<Shared>) -> BoxFuture<'_, Result<Serving<'_>, String>>;
}

type Providers = BTreeMap<String, usize>;

struct Census {
    standing: watch::Sender<Providers>,
    events: Arc<dyn Events>,
}

impl Census {
    fn few(&self, n: usize) {
        if n < 3 {
            self.events.event(Event::warn("way.few", format!("{n} providers have a ready door.")));
        }
    }
    fn change(&self, provider: &str, up: bool) {
        let mut changed = None;
        self.standing.send_if_modified(|counts| {
            let before = counts.len();
            if up {
                *counts.entry(provider.to_owned()).or_default() += 1;
            } else if let Some(count) = counts.get_mut(provider) {
                *count -= 1;
                if *count == 0 {
                    counts.remove(provider);
                }
            }
            changed = (before != counts.len()).then_some(counts.len());
            changed.is_some()
        });
        if let Some(n) = changed {
            self.few(n);
        }
    }
}

/// A cancelled worker also withdraws its door from the count.
struct Standing<'a>(&'a Census, &'a str);

impl Drop for Standing<'_> {
    fn drop(&mut self) {
        self.0.change(self.1, false);
    }
}

/// Independent door workers and the number of providers they can reach.
pub struct Stand {
    workers: JoinSet<()>,
    providers: watch::Receiver<Providers>,
}

impl Stand {
    /// Start one independent worker per door. A stalled registration gets
    /// another try. A live service has no time limit.
    pub fn start(doors: Vec<Arc<dyn Door>>, shared: Shared, events: Arc<dyn Events>) -> Self {
        let (standing, providers) = watch::channel(Providers::new());
        let census = Arc::new(Census { standing, events });
        census.few(0);
        let shared = Arc::new(shared);
        let mut workers = JoinSet::new();
        for door in doors {
            let (shared, census) = (shared.clone(), census.clone());
            workers.spawn(async move {
                let provider = &door.facts().provider;
                loop {
                    if let Ok(Ok(serve)) = timeout(Duration::from_secs(24), door.listen(shared.clone())).await {
                        census.change(provider, true);
                        let _standing = Standing(&census, provider);
                        serve.await;
                    }
                    sleep(Duration::from_secs(2)).await;
                }
            });
        }
        Self { workers, providers }
    }

    pub fn providers(&self) -> usize {
        self.providers.borrow().len()
    }

    /// Wait for any provider. Return false if there are no workers.
    pub async fn ready(&self) -> bool {
        self.providers.clone().wait_for(|counts| !counts.is_empty()).await.is_ok()
    }

    /// Cancel the workers and wait for their listeners to drop.
    pub async fn stop(mut self) {
        self.workers.shutdown().await;
    }
}
