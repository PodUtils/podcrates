//! A DERP server as a road of a client ([`DerpRoad`]) and as a door of a node
//! ([`DerpDoor`]): the feature `derp`. pod-derp finds the node and sends again
//! what a server drops; here is what [`crate::Ways`] and [`crate::Stand`] ask.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, Class, Event, Failure, Stage};
use pod_derp::far::tries::Tries;
use pod_derp::far::{MOVED, Node, Roam, connect_to};
use pod_derp::link::{LINGER, Link};
use pod_derp::{Conn, Dialer, Server};
use pod_session::Settings;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{Instant, timeout};

use crate::health::lock;
use crate::tail::Tails;
use crate::{Cause, Door, Facts, Miss, Road, Seen, Serving, Shared};

/// The cost of DERP: more than that of a relay, which is faster.
pub const COST: u32 = 20;
/// The bound of a connection to one server: the home and one other server fit
/// in the time that a door has to register.
const DIAL: Duration = Duration::from_secs(10);

/// The facts of the road and of the door at the home `server`. The provider is
/// Tailscale for a server of its fleets, else the host. The server reads what
/// the layer carries, so the road takes only a session that is sealed above it.
pub fn facts(server: &Server) -> Facts {
    let provider = if server.fleet_name().is_some() { "tailscale".into() } else { server.host.clone() };
    Facts {
        id: "derp".into(),
        kind: "derp".into(),
        provider,
        cost: COST,
        rescue_only: false,
        sealed_only: true,
        data_limit: None,
        session_bytes: None,
        greeting_limit: None,
        public: true,
    }
}

/// What a connection to a server that failed is of.
fn cause_of(why: &Failure) -> Cause {
    let refused = why.stage == Stage::Proxy && matches!(why.class, Class::Refused | Class::Protocol);
    if pod_tls::clock_hint(&why.chain()).is_some() {
        Cause::Clock
    } else if refused || pod_derp::servers::at_proxy(why) {
        Cause::Proxy
    } else {
        Cause::Away
    }
}

/// The links of a client to the node of a ticket.
pub struct DerpRoad {
    facts: Facts,
    dialer: Dialer,
    tails: Tails,
}

impl DerpRoad {
    /// `dialer` with no bound of its own: the race bounds each link.
    pub fn new(facts: Facts, dialer: Dialer) -> DerpRoad {
        DerpRoad { facts, dialer, tails: Tails::default() }
    }
}

/// The end of a dropped link: the far end has each byte once it ends its side.
fn last(mut link: Link, _spoke: bool) -> BoxFuture<'static, ()> {
    Box::pin(async move {
        let ended = async {
            let _ = link.shutdown().await;
            let mut late = vec![0; 16 * 1024];
            while matches!(link.read(&mut late).await, Ok(n) if n > 0) {}
        };
        let _ = timeout(LINGER, ended).await;
    })
}

impl Road for DerpRoad {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    /// Each failure can pass: a server says nothing of a node that it does
    /// not hold, and a node that moves comes back.
    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            match self.dialer.link().await {
                Ok(link) => Ok(Box::new(self.tails.link(link, last)) as BoxedIo),
                Err(why) => {
                    // A server that answers says nothing of a node that it has not.
                    let answers = why.class == Class::NotFound || self.dialer.server().await.is_some();
                    let cause = if answers { Cause::Offline } else { cause_of(&why) };
                    Err(Miss::Again(cause, why.chain()))
                }
            }
        })
    }

    fn settle(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.tails.settle())
    }
}

/// A node at its home server, or at another server of its list while the home
/// is away. Each new connection tries the home first.
pub struct DerpDoor {
    facts: Facts,
    node: Node,
    roam: Roam,
    place: Mutex<Place>,
}

struct Place {
    tries: Tries,
    /// The server that the node was at last.
    at: Server,
    /// The next server of the list to try.
    next: usize,
}

/// The connection of a service, which ends with it.
struct Closing(Conn);

impl Drop for Closing {
    fn drop(&mut self) {
        self.0.close();
    }
}

impl DerpDoor {
    /// `node` with its home, and where it goes when the home is away: after
    /// [`pod_derp::far::MOVE_AFTER`] failed connections in a row.
    pub fn new(facts: Facts, node: Node, roam: Roam) -> DerpDoor {
        let place = Place { tries: Tries::default(), at: node.server.clone(), next: 0 };
        DerpDoor { facts, node, roam, place: Mutex::new(place) }
    }

    async fn dial(&self, server: &Server) -> Result<Conn, Failure> {
        let late = || {
            let text = format!("{server}: no connection in {} s", DIAL.as_secs());
            Err(Failure::new(Stage::Relay, Class::Timeout, text))
        };
        let conn = timeout(DIAL, connect_to(&self.node, server)).await.unwrap_or_else(|_| late())?;
        let mut place = lock(&self.place);
        place.tries.online();
        let before = std::mem::replace(&mut place.at, server.clone());
        drop(place);
        if before != *server {
            let text = format!("the node is at the DERP server {server} now, and was at {before}");
            self.node.events.event(Event::warn(MOVED, text));
            (self.roam.moved)(server);
        }
        Ok(conn)
    }

    /// The home, then the others from the one after the last that was tried:
    /// one that hangs costs its turn alone.
    async fn connect(&self) -> Result<Conn, Failure> {
        let started = Instant::now();
        // Bounded by the caller too: a cut attempt counts as a failed one.
        let mut why = match self.dial(&self.node.server).await {
            Ok(conn) => return Ok(conn),
            Err(why) => why,
        };
        let away = {
            let mut place = lock(&self.place);
            place.tries.failed(started);
            place.tries.must_move()
        };
        let others: Vec<&Server> = self.roam.servers.iter().filter(|server| **server != self.node.server).collect();
        for _ in others.iter().filter(|_| away) {
            let server = {
                let mut place = lock(&self.place);
                place.next += 1;
                others[(place.next - 1) % others.len()]
            };
            match self.dial(server).await {
                Ok(conn) => return Ok(conn),
                Err(missed) => why = missed,
            }
        }
        Err(why)
    }
}

impl Door for DerpDoor {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    fn listen(&self, shared: Arc<Shared>, _: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>> {
        Box::pin(async move {
            let conn = Closing(self.connect().await.map_err(|why| Miss::Again(cause_of(&why), why.chain()))?);
            // One connection is one road for the pace of its links.
            let settings = Settings { road: shared.keeper.next_road(), ..shared.settings.off_the_pair() };
            let service = async move {
                while let Some(link) = conn.0.accept().await {
                    let (shared, by) = (shared.clone(), format!("DERP link of {}", link.peer().short()));
                    tokio::spawn(async move { shared.serve(link, by, settings).await });
                }
                lock(&self.place).tries.ended(conn.0.restarting(), Instant::now());
                Miss::Again(Cause::Away, conn.0.ended().await)
            };
            Ok(Box::pin(service) as Serving<'_>)
        })
    }
}
