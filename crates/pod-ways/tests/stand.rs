mod support;

use pod_core::{BoxFuture, Event};
use pod_session::{Settings, keep::Keeper};
use pod_ways::{Door, Facts, Serving, Shared, Stand};
use std::future::pending;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::{Notify, mpsc};
use tokio::time::{advance, timeout};

struct Gate {
    facts: Facts,
    allow: Notify,
    end: Notify,
    listens: AtomicUsize,
    refuse: AtomicBool,
    keeper: Arc<Keeper<tokio::io::DuplexStream>>,
}

impl Door for Gate {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn listen(&self, shared: Arc<Shared>) -> BoxFuture<'_, Result<Serving<'_>, String>> {
        Box::pin(async move {
            assert!(Arc::ptr_eq(&shared.keeper, &self.keeper));
            self.listens.fetch_add(1, Ordering::SeqCst);
            if self.refuse.swap(false, Ordering::SeqCst) {
                return Err("Registration failed.".into());
            }
            self.allow.notified().await;
            Ok(Box::pin(self.end.notified()) as Serving<'_>)
        })
    }
}
#[tokio::test(start_paused = true)]
async fn one_ready_retries_and_provider_counts_follow_live_doors() {
    let settings = Settings::default();
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    let shared = Shared { keeper: keeper.clone(), settings, budget: 0, open: Arc::new(|| Box::pin(pending())) };
    let gate = |id, provider: &str| {
        let mut facts = support::facts(id, 0, false);
        facts.provider = provider.into();
        Arc::new(Gate {
            facts,
            keeper: keeper.clone(),
            allow: Notify::new(),
            end: Notify::new(),
            listens: AtomicUsize::new(0),
            refuse: AtomicBool::new(false),
        })
    };
    let a = gate("one", "A");
    let b = gate("two", "A");
    let c = gate("three", "B");
    let d = gate("four", "C");
    c.refuse.store(true, Ordering::SeqCst);
    let (tx, mut events) = mpsc::unbounded_channel();
    let stand = Stand::start(
        vec![a.clone(), b.clone(), c.clone(), d.clone()],
        shared,
        Arc::new(move |e: Event| {
            let _ = tx.send(e);
        }),
    );
    a.allow.notify_one();
    assert!(timeout(Duration::from_secs(1), stand.ready()).await.unwrap());
    assert_eq!(stand.providers(), 1);
    advance(Duration::from_secs(24)).await;
    tokio::task::yield_now().await;
    advance(Duration::from_secs(2)).await;
    tokio::task::yield_now().await;
    assert_eq!(a.listens.load(Ordering::SeqCst), 1);
    assert_eq!(d.listens.load(Ordering::SeqCst), 2);
    for door in [&b, &c, &d] {
        door.allow.notify_one();
    }
    tokio::task::yield_now().await;
    assert_eq!(stand.providers(), 3);
    a.end.notify_one();
    tokio::task::yield_now().await;
    assert_eq!(stand.providers(), 3);
    b.end.notify_one();
    tokio::task::yield_now().await;
    assert_eq!(stand.providers(), 2);
    a.allow.notify_one();
    advance(Duration::from_secs(2)).await;
    tokio::task::yield_now().await;
    assert_eq!(stand.providers(), 3);
    let mut counts = Vec::new();
    while let Ok(e) = events.try_recv() {
        assert_eq!(e.kind, "way.few");
        counts.push(e.text.split_whitespace().next().unwrap().to_owned());
    }
    assert_eq!(counts, ["0", "1", "2", "2"]);
    timeout(Duration::from_secs(1), stand.stop()).await.unwrap();
}
