use crate::support;
use pod_core::{BoxFuture, BoxedIo};
use pod_ways::{Cause, Door, Facts, Miss, Road, Seen, Serving, Shared};
use std::sync::{Arc, Mutex};
use tokio::io::{DuplexStream, copy_bidirectional, duplex};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

pub const PIPE: usize = 32 * 1024;

pub struct Carrier {
    facts: Facts,
    pub up: watch::Sender<bool>,
    incoming: Mutex<Option<mpsc::UnboundedSender<DuplexStream>>>,
}

impl Carrier {
    pub fn new(id: &str, cost: u32, rescue: bool) -> Arc<Self> {
        Arc::new(Self {
            facts: support::facts(id, cost, rescue),
            up: watch::channel(true).0,
            incoming: Mutex::default(),
        })
    }
    pub async fn cut(&self) {
        self.up.send_replace(false);
        assert!(matches!(self.link().await, Err(Miss::Again(..))));
    }
}

impl Road for Carrier {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            let (client, far) = duplex(PIPE);
            let incoming = self.incoming.lock().unwrap();
            if *self.up.borrow() && incoming.as_ref().is_some_and(|tx| tx.send(far).is_ok()) {
                Ok(Box::new(client) as BoxedIo)
            } else {
                Err(Miss::Again(Cause::Away, "The carrier is down.".into()))
            }
        })
    }
}

async fn serve(link: DuplexStream, shared: Arc<Shared>) {
    shared.serve(link, String::new(), shared.settings).await;
}
impl Door for Carrier {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn listen(&self, shared: Arc<Shared>, _seen: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>> {
        Box::pin(async move {
            let (tx, mut rx) = mpsc::unbounded_channel::<DuplexStream>();
            *self.incoming.lock().unwrap() = Some(tx);
            let service = async move {
                let mut jobs = JoinSet::new();
                loop {
                    tokio::select! {
                        incoming = rx.recv() => {
                            let Some(mut client) = incoming else {break};
                            let (mut bridge, far) = duplex(PIPE);
                            let mut up = self.up.subscribe();
                            jobs.spawn(async move {
                                tokio::select! {
                                    _ = copy_bidirectional(&mut client, &mut bridge) => {}
                                    _ = up.wait_for(|live| !*live) => {}
                                }
                            });
                            jobs.spawn(serve(far, shared.clone()));
                        }
                        Some(result) = jobs.join_next() => result.unwrap(),
                    }
                }
                Miss::Again(Cause::Away, "The carrier ended.".into())
            };
            Ok(Box::pin(service) as Serving<'_>)
        })
    }
}
