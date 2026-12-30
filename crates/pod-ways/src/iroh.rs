//! QUIC streams through a home relay or a direct path.

use std::sync::Arc;
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, Prefixed};
use pod_iroh::{BindError, Dialer, Failure, Options, PublicKey, Watcher};
use pod_session::Settings;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;

use crate::tail::Tails;
use crate::{Cause, Door, Facts, Miss, Road, Seen, Serving, Shared};

/// A direct path can carry the traffic after the relay introduces the peers.
pub const COST: u32 = 15;

/// Give relays of one party the same provider. QUIC seals the stream.
pub fn facts(provider: impl Into<String>) -> Facts {
    Facts {
        id: "iroh".into(),
        kind: "iroh".into(),
        provider: provider.into(),
        cost: COST,
        public: true,
        rescue_only: false,
        sealed_only: false,
        data_limit: None,
        session_bytes: None,
        greeting_limit: None,
    }
}

/// A new stream on the dialer's connection for each attempt.
pub struct IrohRoad {
    facts: Facts,
    dialer: Arc<Dialer>,
    tails: Tails,
}

impl IrohRoad {
    pub fn new(facts: Facts, dialer: Arc<Dialer>) -> Self {
        Self { facts, dialer, tails: Tails::default() }
    }
}

fn missed(error: Failure) -> Miss {
    match error {
        Failure::Refused => Miss::Over(Cause::Refused, error.to_string()),
        Failure::Failed(why) => Miss::Again(Cause::Away, why),
    }
}

impl Road for IrohRoad {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            // Ways owns the rest after a refusal. Ask the node again now.
            self.dialer.forget_refusal().await;
            let mut stream = self.dialer.link().await.map_err(missed)?;
            // A key refusal can arrive after the first stream opens.
            let first = match stream.read_u8().await {
                Ok(byte) => byte,
                Err(_) if self.dialer.refused().await => return Err(missed(Failure::Refused)),
                Err(e) => return Err(Miss::Again(Cause::Offline, e.to_string())),
            };
            let link = self.tails.link(stream, |mut stream, spoke| {
                Box::pin(async move {
                    if spoke {
                        let end = async {
                            let _ = stream.shutdown().await;
                            let _ = tokio::io::copy(&mut stream, &mut tokio::io::sink()).await;
                        };
                        let _ = tokio::time::timeout(Duration::from_secs(2), end).await;
                    }
                })
            });
            Ok(Box::new(Prefixed::new(vec![first], link)) as BoxedIo)
        })
    }

    fn settle(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.tails.settle())
    }
}

/// The node's endpoint. Each registration binds again with the same key.
pub struct IrohDoor {
    facts: Facts,
    options: Options,
    admit: Arc<dyn Fn(&PublicKey) -> bool + Send + Sync>,
    changes: Arc<pod_session::Door>,
    ticket: watch::Sender<Option<String>>,
}

impl IrohDoor {
    /// Set the node key once so that a retry keeps the ticket valid. `admit` is
    /// asked for each connection, for each stream on it, and for each open
    /// connection when the caller calls `changed` of `changes`, the door that
    /// the nodes of the process share. A no closes the connection, not the
    /// session: that waits for a resume until its deadline, or goes on over
    /// another road with no limit. Only an end-to-end channel above the session
    /// (`pod_e2e::ends::Node` with the same door) ends it.
    pub fn new(
        facts: Facts,
        mut options: Options,
        admit: impl Fn(&PublicKey) -> bool + Send + Sync + 'static,
        changes: Arc<pod_session::Door>,
    ) -> Result<Self, String> {
        if options.secret.is_none() {
            return Err("Set the node key for the iroh door.".into());
        }
        options.accepts = true;
        Ok(Self { facts, options, admit: Arc::new(admit), changes, ticket: watch::channel(None).0 })
    }

    /// The current ticket when a home relay is connected.
    pub fn ticket(&self) -> watch::Receiver<Option<String>> {
        self.ticket.subscribe()
    }
}

struct Registered<'a>(&'a watch::Sender<Option<String>>);

impl Drop for Registered<'_> {
    fn drop(&mut self) {
        self.0.send_replace(None);
    }
}

impl Door for IrohDoor {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    fn listen(&self, shared: Arc<Shared>, seen: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>> {
        Box::pin(async move {
            let endpoint = pod_iroh::bind(&self.options).await.map_err(|e| match e {
                BindError::Proxy(_) => Miss::Again(Cause::Proxy, e.to_string()),
                BindError::Trust(_) => Miss::Over(Cause::Config, e.to_string()),
                BindError::Iroh(_) => Miss::Again(Cause::Away, e.to_string()),
            })?;
            // Binding alone does not make the node reachable.
            let mut homes = endpoint.home_relay_status();
            let ended = || Miss::Again(Cause::Away, "The iroh endpoint closed.".into());
            let mut status = homes.get();
            let ticket = loop {
                if let Some(home) = status.iter().find(|s| s.is_connected()) {
                    break pod_iroh::ticket::of(&endpoint, home.url());
                }
                status = homes.updated().await.map_err(|_| ended())?;
            };
            let guard = Registered(&self.ticket);
            self.ticket.send_replace(Some(ticket));
            let admit = self.admit.clone();
            let settings = Settings { road: shared.keeper.next_road(), ..shared.settings.off_the_pair() };
            let serve = pod_iroh::far::serve_links(
                endpoint.clone(),
                move |key| admit(key),
                self.changes.clone(),
                move |_, stream| {
                    let shared = shared.clone();
                    async move { shared.serve(stream, "iroh".into(), settings).await }
                },
            );
            let service = async move {
                let _guard = guard;
                tokio::pin!(serve);
                loop {
                    // Keep direct streams alive while iroh reconnects the relay.
                    let next = tokio::select! {
                        () = &mut serve => return ended(),
                        next = homes.updated() => next,
                    };
                    let Ok(status) = next else { return ended() };
                    if let Some(home) = status.iter().find(|s| s.is_connected()) {
                        self.ticket.send_replace(Some(pod_iroh::ticket::of(&endpoint, home.url())));
                        seen.up();
                    } else {
                        self.ticket.send_replace(None);
                        seen.down(Cause::Away, "The iroh relay is down.");
                    }
                }
            };
            Ok(Box::pin(service) as Serving<'_>)
        })
    }
}
